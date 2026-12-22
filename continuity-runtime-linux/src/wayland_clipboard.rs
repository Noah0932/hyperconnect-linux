//! Event-driven native Wayland clipboard backend using `ext-data-control-v1`
//! (preferred) or `wlr-data-control-unstable-v1` (fallback).
//!
//! Uses `wayland-client`'s pure-Rust socket backend (no `libwayland-client.so`
//! dependency) so release binaries stay portable across Linux distributions and
//! cross-compile cleanly to `aarch64-unknown-linux-gnu`.

use std::{
    io::{Read, Write},
    os::unix::io::{AsFd, AsRawFd, FromRawFd, OwnedFd},
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, event_created_child,
    protocol::{wl_registry, wl_seat},
};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::{self, ExtDataControlOfferV1},
    ext_data_control_source_v1::{self, ExtDataControlSourceV1},
};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_offer_v1::{self, ZwlrDataControlOfferV1},
    zwlr_data_control_source_v1::{self, ZwlrDataControlSourceV1},
};

const MAX_TEXT_BYTES: usize = 256 * 1024;
const MAX_URI_LIST_BYTES: usize = 256 * 1024;
const TEXT_READ_TIMEOUT: Duration = Duration::from_millis(1500);
const IMAGE_READ_TIMEOUT: Duration = Duration::from_millis(4000);
const SNAPSHOT_WAIT_TIMEOUT: Duration = Duration::from_millis(40);
const INITIAL_WAIT_TIMEOUT: Duration = Duration::from_millis(150);
const WRITE_ACK_TIMEOUT: Duration = Duration::from_secs(2);

const OFFERED_TEXT_MIMES: &[&str] = &[
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "STRING",
    "TEXT",
];

const PREFERRED_TEXT_MIMES: &[&str] = &[
    "text/plain;charset=utf-8",
    "text/plain;charset=UTF-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
    "TEXT",
];

#[derive(Clone)]
pub(crate) enum CachedContent {
    Files(Vec<PathBuf>),
    Text(String),
    Image { name: &'static str, bytes: Arc<[u8]> },
    Unsupported,
}

#[derive(Clone)]
pub(crate) struct CachedItem {
    pub digest: [u8; 32],
    pub content: CachedContent,
}

#[derive(Clone)]
pub(crate) enum SnapshotPoll {
    /// Background selection pipe read is still in flight (`completed_gen < latest_gen`),
    /// or the Wayland connection closed before resolving the current generation.
    Pending,
    /// Latest advertised Wayland selection has finished resolving (including `None`
    /// for an empty selection or unsupported/unreadable offer).
    Ready(Option<CachedItem>),
}

pub(crate) enum ConnectOutcome {
    Connected(WaylandClipboard),
    /// Connected to a Wayland compositor, but neither `ext_data_control_manager_v1`
    /// nor `zwlr_data_control_manager_v1` (or no `wl_seat`) was advertised.
    Unsupported,
    /// No Wayland environment variable is set or socket connection failed transiently.
    Unavailable,
}

struct SnapshotState {
    completed_gen: u64,
    item: Option<CachedItem>,
}

struct SharedState {
    snapshot: Mutex<SnapshotState>,
    condvar: Condvar,
    latest_gen: AtomicU64,
    alive: AtomicBool,
}

impl SharedState {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            snapshot: Mutex::new(SnapshotState {
                completed_gen: 0,
                item: None,
            }),
            condvar: Condvar::new(),
            latest_gen: AtomicU64::new(0),
            alive: AtomicBool::new(true),
        })
    }

    fn publish_if_current(&self, generation: u64, item: Option<CachedItem>) {
        if let Ok(mut snap) = self.snapshot.lock() {
            if generation >= snap.completed_gen
                && self.latest_gen.load(Ordering::Acquire) == generation
            {
                snap.item = item;
            }
            if generation > snap.completed_gen {
                snap.completed_gen = generation;
            }
            self.condvar.notify_all();
        }
    }

    fn publish_local_write(&self, item: CachedItem) {
        let generation = self.latest_gen.fetch_add(1, Ordering::AcqRel) + 1;
        if let Ok(mut snap) = self.snapshot.lock() {
            snap.item = Some(item);
            snap.completed_gen = snap.completed_gen.max(generation);
            self.condvar.notify_all();
        }
    }

    fn wait_until_settled(&self, timeout: Duration) -> SnapshotPoll {
        let deadline = Instant::now() + timeout;
        let Ok(mut snap) = self.snapshot.lock() else {
            return SnapshotPoll::Pending;
        };
        loop {
            let target = self.latest_gen.load(Ordering::Acquire);
            if snap.completed_gen >= target {
                return SnapshotPoll::Ready(snap.item.clone());
            }
            if !self.alive.load(Ordering::Acquire) {
                return SnapshotPoll::Pending;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return SnapshotPoll::Pending;
            }
            let Ok((guard, wait_res)) = self.condvar.wait_timeout(snap, remaining) else {
                return SnapshotPoll::Pending;
            };
            snap = guard;
            if wait_res.timed_out() {
                let target = self.latest_gen.load(Ordering::Acquire);
                if snap.completed_gen >= target {
                    return SnapshotPoll::Ready(snap.item.clone());
                }
                return SnapshotPoll::Pending;
            }
        }
    }
}

enum Command {
    SetText {
        text: String,
        ack_tx: mpsc::Sender<anyhow::Result<()>>,
    },
}

pub(crate) struct WaylandClipboard {
    shared: Arc<SharedState>,
    cmd_tx: mpsc::Sender<Command>,
    /// Closing this write end wakes the event-loop thread with POLLHUP for shutdown.
    wake_write_fd: OwnedFd,
}

impl WaylandClipboard {
    pub(crate) fn connect_env() -> ConnectOutcome {
        if std::env::var_os("WAYLAND_DISPLAY").is_none()
            && std::env::var_os("WAYLAND_SOCKET").is_none()
        {
            return ConnectOutcome::Unavailable;
        }
        let Ok(conn) = Connection::connect_to_env() else {
            return ConnectOutcome::Unavailable;
        };
        Self::from_connection(conn)
    }

    pub(crate) fn from_connection(conn: Connection) -> ConnectOutcome {
        let shared = SharedState::new();
        let (read_tx, read_rx) = mpsc::channel::<ReadTask>();

        let mut event_queue: EventQueue<AppState> = conn.new_event_queue();
        let qh = event_queue.handle();

        let mut state = AppState {
            conn: conn.clone(),
            shared: shared.clone(),
            read_tx,
            ext_manager_global: None,
            wlr_manager_global: None,
            seat_globals: Vec::new(),
            backend: None,
            alive: true,
        };

        let registry = conn.display().get_registry(&qh, ());
        if event_queue.roundtrip(&mut state).is_err() {
            return ConnectOutcome::Unavailable;
        }

        let Some(&(seat_name, seat_ver)) = state.seat_globals.first() else {
            return ConnectOutcome::Unsupported;
        };
        if state.ext_manager_global.is_none() && state.wlr_manager_global.is_none() {
            return ConnectOutcome::Unsupported;
        }

        let seat: wl_seat::WlSeat = registry.bind(seat_name, seat_ver.min(1), &qh, ());
        let backend = if let Some((mgr_name, mgr_ver)) = state.ext_manager_global {
            let manager: ExtDataControlManagerV1 =
                registry.bind(mgr_name, mgr_ver.min(1), &qh, ());
            let device = manager.get_data_device(&seat, &qh, ());
            BackendHandle::Ext { manager, device }
        } else if let Some((mgr_name, mgr_ver)) = state.wlr_manager_global {
            let manager: ZwlrDataControlManagerV1 =
                registry.bind(mgr_name, mgr_ver.min(1), &qh, ());
            let device = manager.get_data_device(&seat, &qh, ());
            BackendHandle::Wlr { manager, device }
        } else {
            return ConnectOutcome::Unsupported;
        };
        state.backend = Some(backend);

        let reader_shared = shared.clone();
        if std::thread::Builder::new()
            .name("wayland-clip-reader".into())
            .spawn(move || reader_loop(read_rx, reader_shared))
            .is_err()
        {
            return ConnectOutcome::Unavailable;
        }

        if event_queue.roundtrip(&mut state).is_err() || !state.alive {
            shared.alive.store(false, Ordering::Release);
            return ConnectOutcome::Unavailable;
        }

        let Ok((wake_read_fd, wake_write_fd)) = create_pipe(true) else {
            shared.alive.store(false, Ordering::Release);
            return ConnectOutcome::Unavailable;
        };

        let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();
        let loop_shared = shared.clone();
        if std::thread::Builder::new()
            .name("wayland-clip-eventloop".into())
            .spawn(move || event_loop(event_queue, state, cmd_rx, wake_read_fd, loop_shared))
            .is_err()
        {
            shared.alive.store(false, Ordering::Release);
            return ConnectOutcome::Unavailable;
        }

        let _ = shared.wait_until_settled(INITIAL_WAIT_TIMEOUT);

        ConnectOutcome::Connected(Self {
            shared,
            cmd_tx,
            wake_write_fd,
        })
    }

    pub(crate) fn is_alive(&self) -> bool {
        self.shared.alive.load(Ordering::Acquire)
    }

    pub(crate) fn poll_snapshot(&self) -> SnapshotPoll {
        self.shared.wait_until_settled(SNAPSHOT_WAIT_TIMEOUT)
    }

    #[cfg(test)]
    fn snapshot(&self) -> Option<CachedItem> {
        match self.poll_snapshot() {
            SnapshotPoll::Ready(item) => item,
            SnapshotPoll::Pending => None,
        }
    }

    pub(crate) fn write_text(&self, text: &str) -> anyhow::Result<()> {
        if !self.is_alive() {
            anyhow::bail!("Wayland clipboard connection is closed");
        }
        let (ack_tx, ack_rx) = mpsc::channel();
        self.cmd_tx
            .send(Command::SetText {
                text: text.to_owned(),
                ack_tx,
            })
            .map_err(|_| anyhow::anyhow!("Wayland clipboard event loop stopped"))?;
        let byte = [1u8; 1];
        let _ = unsafe {
            libc::write(
                self.wake_write_fd.as_raw_fd(),
                byte.as_ptr().cast(),
                byte.len(),
            )
        };
        match ack_rx.recv_timeout(WRITE_ACK_TIMEOUT) {
            Ok(res) => res,
            Err(_) => anyhow::bail!("Timed out setting Wayland clipboard text"),
        }
    }
}

enum BackendHandle {
    Ext {
        manager: ExtDataControlManagerV1,
        device: ExtDataControlDeviceV1,
    },
    Wlr {
        manager: ZwlrDataControlManagerV1,
        device: ZwlrDataControlDeviceV1,
    },
}

#[derive(Default)]
struct OfferData {
    mimes: Mutex<Vec<String>>,
}

impl OfferData {
    fn push_mime(&self, mime: String) {
        if let Ok(mut list) = self.mimes.lock() {
            list.push(mime);
        }
    }

    fn take_mimes(&self) -> Vec<String> {
        self.mimes
            .lock()
            .map(|mut list| std::mem::take(&mut *list))
            .unwrap_or_default()
    }
}

struct SourceData {
    bytes: Arc<[u8]>,
}

enum OfferProxy {
    Ext(ExtDataControlOfferV1),
    Wlr(ZwlrDataControlOfferV1),
}

impl OfferProxy {
    fn receive(&self, mime: String, fd: std::os::unix::io::BorrowedFd<'_>) {
        match self {
            OfferProxy::Ext(o) => o.receive(mime, fd),
            OfferProxy::Wlr(o) => o.receive(mime, fd),
        }
    }

    fn destroy(&self) {
        match self {
            OfferProxy::Ext(o) => o.destroy(),
            OfferProxy::Wlr(o) => o.destroy(),
        }
    }
}

struct ReadTask {
    generation: u64,
    conn: Connection,
    offer: OfferProxy,
    mimes: Vec<String>,
}

impl Drop for ReadTask {
    fn drop(&mut self) {
        self.offer.destroy();
        let _ = self.conn.flush();
    }
}

struct AppState {
    conn: Connection,
    shared: Arc<SharedState>,
    read_tx: mpsc::Sender<ReadTask>,
    ext_manager_global: Option<(u32, u32)>,
    wlr_manager_global: Option<(u32, u32)>,
    seat_globals: Vec<(u32, u32)>,
    backend: Option<BackendHandle>,
    alive: bool,
}

impl AppState {
    fn on_selection(&self, offer: Option<(OfferProxy, Vec<String>)>) {
        match offer {
            None => {
                let generation = self.shared.latest_gen.fetch_add(1, Ordering::AcqRel) + 1;
                self.shared.publish_if_current(generation, None);
            }
            Some((offer, mimes)) => {
                let generation = self.shared.latest_gen.fetch_add(1, Ordering::AcqRel) + 1;
                let task = ReadTask {
                    generation,
                    conn: self.conn.clone(),
                    offer,
                    mimes,
                };
                let _ = self.read_tx.send(task);
            }
        }
    }

    fn handle_set_text(&self, text: String, qh: &QueueHandle<Self>) -> anyhow::Result<()> {
        let Some(backend) = self.backend.as_ref() else {
            anyhow::bail!("Wayland data-control backend not initialized");
        };
        let bytes: Arc<[u8]> = Arc::from(text.as_bytes());
        match backend {
            BackendHandle::Ext { manager, device } => {
                let source = manager.create_data_source(qh, SourceData { bytes });
                for mime in OFFERED_TEXT_MIMES {
                    source.offer((*mime).to_owned());
                }
                device.set_selection(Some(&source));
            }
            BackendHandle::Wlr { manager, device } => {
                let source = manager.create_data_source(qh, SourceData { bytes });
                for mime in OFFERED_TEXT_MIMES {
                    source.offer((*mime).to_owned());
                }
                device.set_selection(Some(&source));
            }
        }
        self.conn.flush()?;
        let digest = crate::clipboard::hash_bytes(1, text.as_bytes());
        self.shared.publish_local_write(CachedItem {
            digest,
            content: CachedContent::Text(text),
        });
        Ok(())
    }
}

fn spawn_send_writer(mime_type: &str, fd: OwnedFd, bytes: Arc<[u8]>) {
    let supported = OFFERED_TEXT_MIMES.contains(&mime_type)
        || mime_type
            .to_ascii_lowercase()
            .starts_with("text/plain");
    if !supported {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("wayland-clip-send".into())
        .spawn(move || {
            let mut file = std::fs::File::from(fd);
            let _ = file.write_all(&bytes);
        });
}

impl Dispatch<wl_registry::WlRegistry, ()> for AppState {
    fn event(
        state: &mut Self,
        _proxy: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "ext_data_control_manager_v1" if state.ext_manager_global.is_none() => {
                    state.ext_manager_global = Some((name, version));
                }
                "zwlr_data_control_manager_v1" if state.wlr_manager_global.is_none() => {
                    state.wlr_manager_global = Some((name, version));
                }
                "wl_seat" => {
                    state.seat_globals.push((name, version));
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for AppState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_seat::WlSeat,
        _event: wl_seat::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtDataControlManagerV1, ()> for AppState {
    fn event(
        _state: &mut Self,
        _proxy: &ExtDataControlManagerV1,
        _event: <ExtDataControlManagerV1 as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtDataControlDeviceV1, ()> for AppState {
    fn event(
        state: &mut Self,
        _proxy: &ExtDataControlDeviceV1,
        event: ext_data_control_device_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_device_v1::Event::DataOffer { .. } => {}
            ext_data_control_device_v1::Event::Selection { id } => {
                let payload = id.map(|offer| {
                    let mimes = offer
                        .data::<OfferData>()
                        .map(OfferData::take_mimes)
                        .unwrap_or_default();
                    (OfferProxy::Ext(offer), mimes)
                });
                state.on_selection(payload);
            }
            ext_data_control_device_v1::Event::PrimarySelection { id } => {
                if let Some(offer) = id {
                    offer.destroy();
                }
            }
            ext_data_control_device_v1::Event::Finished => {
                state.alive = false;
            }
            _ => {}
        }
    }

    event_created_child!(AppState, ExtDataControlDeviceV1, [
        ext_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, OfferData::default()),
    ]);
}

impl Dispatch<ExtDataControlOfferV1, OfferData> for AppState {
    fn event(
        _state: &mut Self,
        _proxy: &ExtDataControlOfferV1,
        event: ext_data_control_offer_v1::Event,
        data: &OfferData,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let ext_data_control_offer_v1::Event::Offer { mime_type } = event {
            data.push_mime(mime_type);
        }
    }
}

impl Dispatch<ExtDataControlSourceV1, SourceData> for AppState {
    fn event(
        _state: &mut Self,
        proxy: &ExtDataControlSourceV1,
        event: ext_data_control_source_v1::Event,
        data: &SourceData,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_source_v1::Event::Send { mime_type, fd } => {
                spawn_send_writer(&mime_type, fd, data.bytes.clone());
            }
            ext_data_control_source_v1::Event::Cancelled => {
                proxy.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrDataControlManagerV1, ()> for AppState {
    fn event(
        _state: &mut Self,
        _proxy: &ZwlrDataControlManagerV1,
        _event: <ZwlrDataControlManagerV1 as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrDataControlDeviceV1, ()> for AppState {
    fn event(
        state: &mut Self,
        _proxy: &ZwlrDataControlDeviceV1,
        event: zwlr_data_control_device_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_data_control_device_v1::Event::DataOffer { .. } => {}
            zwlr_data_control_device_v1::Event::Selection { id } => {
                let payload = id.map(|offer| {
                    let mimes = offer
                        .data::<OfferData>()
                        .map(OfferData::take_mimes)
                        .unwrap_or_default();
                    (OfferProxy::Wlr(offer), mimes)
                });
                state.on_selection(payload);
            }
            zwlr_data_control_device_v1::Event::PrimarySelection { id } => {
                if let Some(offer) = id {
                    offer.destroy();
                }
            }
            zwlr_data_control_device_v1::Event::Finished => {
                state.alive = false;
            }
            _ => {}
        }
    }

    event_created_child!(AppState, ZwlrDataControlDeviceV1, [
        zwlr_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ZwlrDataControlOfferV1, OfferData::default()),
    ]);
}

impl Dispatch<ZwlrDataControlOfferV1, OfferData> for AppState {
    fn event(
        _state: &mut Self,
        _proxy: &ZwlrDataControlOfferV1,
        event: zwlr_data_control_offer_v1::Event,
        data: &OfferData,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let zwlr_data_control_offer_v1::Event::Offer { mime_type } = event {
            data.push_mime(mime_type);
        }
    }
}

impl Dispatch<ZwlrDataControlSourceV1, SourceData> for AppState {
    fn event(
        _state: &mut Self,
        proxy: &ZwlrDataControlSourceV1,
        event: zwlr_data_control_source_v1::Event,
        data: &SourceData,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_data_control_source_v1::Event::Send { mime_type, fd } => {
                spawn_send_writer(&mime_type, fd, data.bytes.clone());
            }
            zwlr_data_control_source_v1::Event::Cancelled => {
                proxy.destroy();
            }
            _ => {}
        }
    }
}

fn create_pipe(nonblock_both: bool) -> anyhow::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0i32; 2];
    let flags = if nonblock_both {
        libc::O_CLOEXEC | libc::O_NONBLOCK
    } else {
        libc::O_CLOEXEC
    };
    let rc = unsafe { libc::pipe2(fds.as_mut_ptr(), flags) };
    if rc != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

fn set_nonblock(fd: &OwnedFd) -> bool {
    let raw = fd.as_raw_fd();
    let flags = unsafe { libc::fcntl(raw, libc::F_GETFL) };
    if flags < 0 {
        return false;
    }
    unsafe { libc::fcntl(raw, libc::F_SETFL, flags | libc::O_NONBLOCK) >= 0 }
}

fn receive_mime(
    conn: &Connection,
    offer: &OfferProxy,
    mime: &str,
    max_bytes: usize,
    timeout: Duration,
) -> Option<Vec<u8>> {
    let (read_fd, write_fd) = create_pipe(false).ok()?;
    offer.receive(mime.to_owned(), write_fd.as_fd());
    drop(write_fd);
    if conn.flush().is_err() {
        return None;
    }
    if !set_nonblock(&read_fd) {
        return None;
    }

    let deadline = Instant::now() + timeout;
    let mut file = std::fs::File::from(read_fd);
    let mut out = Vec::new();
    let mut buf = [0u8; 16 * 1024];

    loop {
        match file.read(&mut buf) {
            Ok(0) => return Some(out),
            Ok(n) => {
                let remaining = max_bytes.saturating_sub(out.len());
                if remaining == 0 {
                    return Some(out);
                }
                let take = n.min(remaining);
                out.extend_from_slice(&buf[..take]);
                if out.len() >= max_bytes {
                    return Some(out);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                let rem = deadline.saturating_duration_since(Instant::now());
                if rem.is_zero() {
                    return None;
                }
                let wait_ms = rem.as_millis().clamp(1, i32::MAX as u128) as i32;
                let mut pfd = libc::pollfd {
                    fd: file.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                let rc = unsafe { libc::poll(&mut pfd, 1, wait_ms) };
                if rc < 0 {
                    let err = std::io::Error::last_os_error();
                    if err.kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    return None;
                }
                if rc == 0 {
                    return None;
                }
            }
            Err(_) => return None,
        }
    }
}

fn pick_text_mime(mimes: &[String]) -> Option<&str> {
    for &preferred in PREFERRED_TEXT_MIMES {
        if let Some(m) = mimes.iter().find(|s| s.as_str() == preferred) {
            return Some(m.as_str());
        }
    }
    mimes
        .iter()
        .find(|s| s.eq_ignore_ascii_case("text/plain;charset=utf-8"))
        .map(String::as_str)
}

fn pick_image_mime(mimes: &[String]) -> Option<(&str, &'static str)> {
    const MAP: &[(&str, &str)] = &[
        ("image/png", "Clipboard.png"),
        ("image/jpeg", "Clipboard.jpg"),
        ("image/jpg", "Clipboard.jpg"),
        ("image/gif", "Clipboard.gif"),
        ("image/bmp", "Clipboard.bmp"),
        ("image/x-bmp", "Clipboard.bmp"),
        ("image/x-ms-bmp", "Clipboard.bmp"),
        ("image/tiff", "Clipboard.tiff"),
    ];
    for &(mime, name) in MAP {
        if let Some(found) = mimes.iter().find(|s| s.eq_ignore_ascii_case(mime)) {
            return Some((found.as_str(), name));
        }
    }
    None
}

fn read_offer_item(task: &ReadTask) -> Option<CachedItem> {
    // Priority 1: Copied files (fall through to text when URI list contains no local files, e.g. URLs).
    let file_mime = if task.mimes.iter().any(|m| m == "x-special/gnome-copied-files") {
        Some("x-special/gnome-copied-files")
    } else if task.mimes.iter().any(|m| m == "text/uri-list") {
        Some("text/uri-list")
    } else {
        None
    };
    if let Some(mime) = file_mime {
        if let Some(raw) = receive_mime(
            &task.conn,
            &task.offer,
            mime,
            MAX_URI_LIST_BYTES,
            TEXT_READ_TIMEOUT,
        ) {
            if let Ok(text) = std::str::from_utf8(&raw) {
                let paths = crate::clipboard::parse_file_uri_list(text);
                if !paths.is_empty() {
                    let joined = paths
                        .iter()
                        .filter_map(|p| p.to_str())
                        .collect::<Vec<_>>()
                        .join("\n");
                    let digest = crate::clipboard::hash_bytes(3, joined.as_bytes());
                    return Some(CachedItem {
                        digest,
                        content: CachedContent::Files(paths),
                    });
                }
            }
        }
    }

    // Priority 2: UTF-8 text.
    if let Some(mime) = pick_text_mime(&task.mimes) {
        if let Some(raw) = receive_mime(
            &task.conn,
            &task.offer,
            mime,
            MAX_TEXT_BYTES + 1,
            TEXT_READ_TIMEOUT,
        ) {
            if !raw.is_empty() && raw.len() <= MAX_TEXT_BYTES {
                if let Ok(text) = String::from_utf8(raw) {
                    if !text.is_empty() {
                        let digest = crate::clipboard::hash_bytes(1, text.as_bytes());
                        return Some(CachedItem {
                            digest,
                            content: CachedContent::Text(text),
                        });
                    }
                }
            }
        }
    }

    // Priority 3: Encoded images.
    if let Some((mime, name)) = pick_image_mime(&task.mimes) {
        if let Some(bytes) = receive_mime(
            &task.conn,
            &task.offer,
            mime,
            crate::clipboard::MAX_IMAGE_BYTES + 1,
            IMAGE_READ_TIMEOUT,
        ) {
            if !bytes.is_empty() && bytes.len() <= crate::clipboard::MAX_IMAGE_BYTES {
                let digest = crate::clipboard::hash_bytes(2, &bytes);
                return Some(CachedItem {
                    digest,
                    content: CachedContent::Image {
                        name,
                        bytes: Arc::from(bytes),
                    },
                });
            } else if bytes.len() > crate::clipboard::MAX_IMAGE_BYTES {
                let digest = crate::clipboard::hash_bytes(4, &task.generation.to_le_bytes());
                return Some(CachedItem {
                    digest,
                    content: CachedContent::Unsupported,
                });
            }
        }
    }

    None
}

fn reader_loop(rx: mpsc::Receiver<ReadTask>, shared: Arc<SharedState>) {
    while let Ok(task) = rx.recv() {
        let generation = task.generation;
        if shared.latest_gen.load(Ordering::Acquire) > generation {
            // Stale offer; drop guard destroys the offer cleanly.
            continue;
        }
        let item = read_offer_item(&task);
        shared.publish_if_current(generation, item);
        // `task` drops here, destroying the Wayland offer and flushing.
    }
}

fn drain_wake_pipe(fd: &OwnedFd) -> bool {
    let mut buf = [0u8; 64];
    loop {
        let n = unsafe { libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
        if n > 0 {
            continue;
        }
        if n == 0 {
            return true; // Writer closed => shutdown.
        }
        let err = std::io::Error::last_os_error();
        if err.kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        return false;
    }
}

fn event_loop(
    mut event_queue: EventQueue<AppState>,
    mut state: AppState,
    cmd_rx: mpsc::Receiver<Command>,
    wake_read_fd: OwnedFd,
    shared: Arc<SharedState>,
) {
    let qh = event_queue.handle();

    let result = (|| -> bool {
        loop {
            while let Ok(cmd) = cmd_rx.try_recv() {
                match cmd {
                    Command::SetText { text, ack_tx } => {
                        let res = state.handle_set_text(text, &qh);
                        let _ = ack_tx.send(res);
                    }
                }
            }

            if !state.alive {
                return false;
            }

            if event_queue.flush().is_err() {
                return false;
            }

            loop {
                if event_queue.dispatch_pending(&mut state).is_err() {
                    return false;
                }
                if !state.alive {
                    return false;
                }
                if event_queue.flush().is_err() {
                    return false;
                }
                if let Some(guard) = event_queue.prepare_read() {
                    let wl_raw = guard.connection_fd().as_raw_fd();
                    let wake_raw = wake_read_fd.as_raw_fd();
                    let mut pfds = [
                        libc::pollfd {
                            fd: wl_raw,
                            events: libc::POLLIN,
                            revents: 0,
                        },
                        libc::pollfd {
                            fd: wake_raw,
                            events: libc::POLLIN,
                            revents: 0,
                        },
                    ];
                    let rc = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, -1) };
                    if rc < 0 {
                        drop(guard);
                        let err = std::io::Error::last_os_error();
                        if err.kind() == std::io::ErrorKind::Interrupted {
                            continue;
                        }
                        return false;
                    }
                    let wl_events = pfds[0].revents;
                    let wake_events = pfds[1].revents;
                    if wl_events & (libc::POLLIN | libc::POLLERR | libc::POLLHUP) != 0 {
                        match guard.read() {
                            Ok(_) => {}
                            Err(wayland_client::backend::WaylandError::Io(ref e))
                                if e.kind() == std::io::ErrorKind::WouldBlock => {}
                            Err(_) => return false,
                        }
                        if event_queue.dispatch_pending(&mut state).is_err() {
                            return false;
                        }
                    } else {
                        drop(guard);
                    }
                    if wake_events != 0 {
                        let eof = drain_wake_pipe(&wake_read_fd);
                        if eof || (wake_events & libc::POLLHUP != 0 && wake_events & libc::POLLIN == 0)
                        {
                            return true;
                        }
                    }
                    break;
                }
            }
        }
    })();

    let _ = result;
    shared.alive.store(false, Ordering::Release);
    if let Ok(snap) = shared.snapshot.lock() {
        drop(snap);
        shared.condvar.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;
    use wayland_client::backend::protocol::{Argument, Message};
    use wayland_client::backend::smallvec::smallvec;
    use wayland_backend::server::{
        Backend as ServerBackend, ClientData, ClientId, GlobalHandler, GlobalId, Handle,
        ObjectData as ServerObjectData, ObjectId as ServerObjectId,
    };

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Proto {
        Ext,
        Wlr,
        None,
    }

    #[derive(Clone)]
    enum InitialSelection {
        None,
        Null,
        SlowOffer {
            payloads: Vec<(String, Vec<u8>)>,
            delay: Duration,
        },
    }

    struct ServerState {
        proto: Proto,
        initial_selection: InitialSelection,
        device_id: Option<ServerObjectId>,
        client_id: Option<ClientId>,
        client_offered_mimes: Vec<String>,
        client_set_selection: bool,
        client_source_id: Option<ServerObjectId>,
        received_paste: Arc<Mutex<Option<String>>>,
    }

    struct DummyClientData;
    impl ClientData for DummyClientData {}

    struct SeatGlobal;
    impl GlobalHandler<ServerState> for SeatGlobal {
        fn bind(
            self: Arc<Self>,
            handle: &Handle,
            _data: &mut ServerState,
            client_id: ClientId,
            _global_id: GlobalId,
            object_id: ServerObjectId,
        ) -> Arc<dyn ServerObjectData<ServerState>> {
            let _ = handle;
            let _ = client_id;
            let _ = object_id;
            Arc::new(NoopObj)
        }
    }

    struct NoopObj;
    impl ServerObjectData<ServerState> for NoopObj {
        fn request(
            self: Arc<Self>,
            _handle: &Handle,
            _data: &mut ServerState,
            _client_id: ClientId,
            _msg: Message<ServerObjectId, OwnedFd>,
        ) -> Option<Arc<dyn ServerObjectData<ServerState>>> {
            None
        }
        fn destroyed(
            self: Arc<Self>,
            _handle: &Handle,
            _data: &mut ServerState,
            _client_id: ClientId,
            _object_id: ServerObjectId,
        ) {
        }
    }

    struct ManagerGlobal;
    impl GlobalHandler<ServerState> for ManagerGlobal {
        fn bind(
            self: Arc<Self>,
            _handle: &Handle,
            _data: &mut ServerState,
            _client_id: ClientId,
            _global_id: GlobalId,
            _object_id: ServerObjectId,
        ) -> Arc<dyn ServerObjectData<ServerState>> {
            Arc::new(ManagerObj)
        }
    }

    struct ManagerObj;
    impl ServerObjectData<ServerState> for ManagerObj {
        fn request(
            self: Arc<Self>,
            handle: &Handle,
            data: &mut ServerState,
            client_id: ClientId,
            msg: Message<ServerObjectId, OwnedFd>,
        ) -> Option<Arc<dyn ServerObjectData<ServerState>>> {
            match msg.opcode {
                // create_data_source
                0 => Some(Arc::new(SourceObj)),
                // get_data_device
                1 => {
                    data.client_id = Some(client_id.clone());
                    if let Some(Argument::NewId(dev_id)) = msg.args.first() {
                        data.device_id = Some(dev_id.clone());
                        match data.initial_selection.clone() {
                            InitialSelection::None => {}
                            InitialSelection::Null => {
                                handle
                                    .send_event(Message {
                                        sender_id: dev_id.clone(),
                                        opcode: 1, // selection(NULL)
                                        args: smallvec![Argument::Object(ServerObjectId::null())],
                                    })
                                    .unwrap();
                            }
                            InitialSelection::SlowOffer { payloads, delay } => {
                                let offer_iface = match data.proto {
                                    Proto::Ext => ExtDataControlOfferV1::interface(),
                                    Proto::Wlr => ZwlrDataControlOfferV1::interface(),
                                    Proto::None => unreachable!(),
                                };
                                let offer_obj = Arc::new(OfferObj {
                                    payloads: payloads.clone(),
                                    delay,
                                });
                                let oid = handle
                                    .create_object(client_id, offer_iface, 1, offer_obj)
                                    .unwrap();
                                handle
                                    .send_event(Message {
                                        sender_id: dev_id.clone(),
                                        opcode: 0, // data_offer
                                        args: smallvec![Argument::NewId(oid.clone())],
                                    })
                                    .unwrap();
                                for (mime, _) in &payloads {
                                    handle
                                        .send_event(Message {
                                            sender_id: oid.clone(),
                                            opcode: 0, // offer
                                            args: smallvec![Argument::Str(Some(Box::new(
                                                std::ffi::CString::new(mime.as_str()).unwrap()
                                            )))],
                                        })
                                        .unwrap();
                                }
                                handle
                                    .send_event(Message {
                                        sender_id: dev_id.clone(),
                                        opcode: 1, // selection
                                        args: smallvec![Argument::Object(oid)],
                                    })
                                    .unwrap();
                            }
                        }
                    }
                    Some(Arc::new(DeviceObj))
                }
                _ => None,
            }
        }
        fn destroyed(
            self: Arc<Self>,
            _handle: &Handle,
            _data: &mut ServerState,
            _client_id: ClientId,
            _object_id: ServerObjectId,
        ) {
        }
    }

    struct DeviceObj;
    impl ServerObjectData<ServerState> for DeviceObj {
        fn request(
            self: Arc<Self>,
            handle: &Handle,
            data: &mut ServerState,
            _client_id: ClientId,
            msg: Message<ServerObjectId, OwnedFd>,
        ) -> Option<Arc<dyn ServerObjectData<ServerState>>> {
            if msg.opcode == 0 {
                // set_selection
                data.client_set_selection = true;
                if let Some(Argument::Object(src_id)) = msg.args.first() {
                    data.client_source_id = Some(src_id.clone());
                    let (rfd, wfd) = create_pipe(false).unwrap();
                    let _ = handle.send_event(Message {
                        sender_id: src_id.clone(),
                        opcode: 0, // send
                        args: smallvec![
                            Argument::Str(Some(Box::new(
                                std::ffi::CString::new("text/plain;charset=utf-8").unwrap()
                            ))),
                            Argument::Fd(wfd.as_raw_fd()),
                        ],
                    });
                    drop(wfd);
                    let slot = data.received_paste.clone();
                    std::thread::spawn(move || {
                        let mut buf = String::new();
                        let mut f = std::fs::File::from(rfd);
                        let _ = f.read_to_string(&mut buf);
                        if let Ok(mut g) = slot.lock() {
                            *g = Some(buf);
                        }
                    });
                }
            }
            None
        }
        fn destroyed(
            self: Arc<Self>,
            _handle: &Handle,
            _data: &mut ServerState,
            _client_id: ClientId,
            _object_id: ServerObjectId,
        ) {
        }
    }

    struct SourceObj;
    impl ServerObjectData<ServerState> for SourceObj {
        fn request(
            self: Arc<Self>,
            _handle: &Handle,
            data: &mut ServerState,
            _client_id: ClientId,
            msg: Message<ServerObjectId, OwnedFd>,
        ) -> Option<Arc<dyn ServerObjectData<ServerState>>> {
            if msg.opcode == 0 {
                if let Some(Argument::Str(Some(s))) = msg.args.first() {
                    if let Ok(mime) = s.to_str() {
                        data.client_offered_mimes.push(mime.to_owned());
                    }
                }
            }
            None
        }
        fn destroyed(
            self: Arc<Self>,
            _handle: &Handle,
            _data: &mut ServerState,
            _client_id: ClientId,
            _object_id: ServerObjectId,
        ) {
        }
    }

    struct OfferObj {
        payloads: Vec<(String, Vec<u8>)>,
        delay: Duration,
    }
    impl ServerObjectData<ServerState> for OfferObj {
        fn request(
            self: Arc<Self>,
            _handle: &Handle,
            _data: &mut ServerState,
            _client_id: ClientId,
            msg: Message<ServerObjectId, OwnedFd>,
        ) -> Option<Arc<dyn ServerObjectData<ServerState>>> {
            if msg.opcode == 0 {
                // receive(mime_type, fd)
                if let (Some(Argument::Str(Some(mime))), Some(Argument::Fd(fd))) =
                    (msg.args.first(), msg.args.get(1))
                {
                    let mime_s = mime.to_str().unwrap_or("").to_owned();
                    let bytes = self
                        .payloads
                        .iter()
                        .find(|(m, _)| m == &mime_s)
                        .map(|(_, b)| b.clone())
                        .unwrap_or_default();
                    let delay = self.delay;
                    let mut file = std::fs::File::from(fd.try_clone().unwrap());
                    let _ = std::thread::spawn(move || {
                        if !delay.is_zero() {
                            std::thread::sleep(delay);
                        }
                        let _ = file.write_all(&bytes);
                    });
                }
            }
            None
        }
        fn destroyed(
            self: Arc<Self>,
            _handle: &Handle,
            _data: &mut ServerState,
            _client_id: ClientId,
            _object_id: ServerObjectId,
        ) {
        }
    }

    enum ServerCmd {
        PushOffer(Vec<(String, Vec<u8>)>),
        Inspect(mpsc::Sender<(bool, Vec<String>, Option<String>)>),
        Stop,
    }

    fn spawn_mock_server(proto: Proto) -> (Connection, mpsc::Sender<ServerCmd>, std::thread::JoinHandle<()>) {
        spawn_mock_server_with_init(proto, InitialSelection::None)
    }

    fn spawn_mock_server_with_init(
        proto: Proto,
        initial_selection: InitialSelection,
    ) -> (Connection, mpsc::Sender<ServerCmd>, std::thread::JoinHandle<()>) {
        let (client_stream, server_stream) = UnixStream::pair().unwrap();
        let conn = Connection::from_socket(client_stream).unwrap();
        let (cmd_tx, cmd_rx) = mpsc::channel::<ServerCmd>();

        let handle_thread = std::thread::spawn(move || {
            let mut backend: ServerBackend<ServerState> = ServerBackend::new().unwrap();
            let mut handle = backend.handle();
            handle.create_global(wl_seat::WlSeat::interface(), 1, Arc::new(SeatGlobal));
            match proto {
                Proto::Ext => {
                    handle.create_global(
                        ExtDataControlManagerV1::interface(),
                        1,
                        Arc::new(ManagerGlobal),
                    );
                }
                Proto::Wlr => {
                    handle.create_global(
                        ZwlrDataControlManagerV1::interface(),
                        1,
                        Arc::new(ManagerGlobal),
                    );
                }
                Proto::None => {}
            }
            let _ = handle.insert_client(server_stream, Arc::new(DummyClientData));

            let mut state = ServerState {
                proto,
                initial_selection,
                device_id: None,
                client_id: None,
                client_offered_mimes: Vec::new(),
                client_set_selection: false,
                client_source_id: None,
                received_paste: Arc::new(Mutex::new(None)),
            };

            loop {
                let _ = backend.dispatch_all_clients(&mut state);
                let _ = backend.flush(None);
                while let Ok(cmd) = cmd_rx.try_recv() {
                    match cmd {
                        ServerCmd::PushOffer(payloads) => {
                            if let (Some(cid), Some(dev_id)) =
                                (state.client_id.clone(), state.device_id.clone())
                            {
                                let offer_iface = match state.proto {
                                    Proto::Ext => ExtDataControlOfferV1::interface(),
                                    Proto::Wlr => ZwlrDataControlOfferV1::interface(),
                                    Proto::None => unreachable!(),
                                };
                                let offer_obj = Arc::new(OfferObj {
                                    payloads: payloads.clone(),
                                    delay: Duration::ZERO,
                                });
                                let oid = handle
                                    .create_object(cid, offer_iface, 1, offer_obj)
                                    .unwrap();
                                handle
                                    .send_event(Message {
                                        sender_id: dev_id.clone(),
                                        opcode: 0, // data_offer
                                        args: smallvec![Argument::NewId(oid.clone())],
                                    })
                                    .unwrap();
                                for (mime, _) in &payloads {
                                    handle
                                        .send_event(Message {
                                            sender_id: oid.clone(),
                                            opcode: 0, // offer
                                            args: smallvec![Argument::Str(Some(Box::new(
                                                std::ffi::CString::new(mime.as_str()).unwrap()
                                            )))],
                                        })
                                        .unwrap();
                                }
                                handle
                                    .send_event(Message {
                                        sender_id: dev_id,
                                        opcode: 1, // selection
                                        args: smallvec![Argument::Object(oid)],
                                    })
                                    .unwrap();
                                let _ = handle.flush(None);
                            }
                        }
                        ServerCmd::Inspect(tx) => {
                            let pasted = state.received_paste.lock().ok().and_then(|g| g.clone());
                            let _ = tx.send((
                                state.client_set_selection,
                                state.client_offered_mimes.clone(),
                                pasted,
                            ));
                        }
                        ServerCmd::Stop => return,
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });

        (conn, cmd_tx, handle_thread)
    }

    fn wait_for_snapshot(
        wl: &WaylandClipboard,
        pred: impl Fn(&CachedItem) -> bool,
    ) -> CachedItem {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if let Some(item) = wl.snapshot() {
                if pred(&item) {
                    return item;
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("Timed out waiting for expected Wayland clipboard snapshot");
    }

    #[test]
    fn ext_data_control_reads_text_files_url_fallback_and_images() {
        let (conn, srv, th) = spawn_mock_server(Proto::Ext);
        let wl = match WaylandClipboard::from_connection(conn) {
            ConnectOutcome::Connected(wl) => wl,
            _ => panic!("expected Connected for ext-data-control"),
        };

        // 1. Plain UTF-8 text
        srv.send(ServerCmd::PushOffer(vec![(
            "text/plain;charset=utf-8".into(),
            b"hello wayland".to_vec(),
        )]))
        .unwrap();
        let item = wait_for_snapshot(&wl, |i| {
            matches!(&i.content, CachedContent::Text(t) if t == "hello wayland")
        });
        assert_eq!(item.digest, crate::clipboard::hash_bytes(1, b"hello wayland"));

        // 2. Copied files offering both x-special/gnome-copied-files and text/plain
        let tmp = std::env::temp_dir().join(format!("hc-wl-file-test-{}.txt", std::process::id()));
        std::fs::write(&tmp, b"payload").unwrap();
        let gnome_body = format!("copy\nfile://{}\n", tmp.display());
        srv.send(ServerCmd::PushOffer(vec![
            ("x-special/gnome-copied-files".into(), gnome_body.into_bytes()),
            (
                "text/plain;charset=utf-8".into(),
                tmp.display().to_string().into_bytes(),
            ),
        ]))
        .unwrap();
        wait_for_snapshot(&wl, |i| {
            matches!(&i.content, CachedContent::Files(paths) if paths == &vec![tmp.clone()])
        });
        let _ = std::fs::remove_file(&tmp);

        // 3. Browser URL offering text/uri-list (no local file) + text/plain -> falls back to Text
        srv.send(ServerCmd::PushOffer(vec![
            ("text/uri-list".into(), b"https://example.com\r\n".to_vec()),
            ("text/plain;charset=utf-8".into(), b"https://example.com".to_vec()),
        ]))
        .unwrap();
        wait_for_snapshot(&wl, |i| {
            matches!(&i.content, CachedContent::Text(t) if t == "https://example.com")
        });

        // 4. Image PNG
        let png_bytes = vec![137u8, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 1];
        srv.send(ServerCmd::PushOffer(vec![("image/png".into(), png_bytes.clone())]))
            .unwrap();
        wait_for_snapshot(&wl, |i| {
            matches!(&i.content, CachedContent::Image { name: "Clipboard.png", bytes } if bytes.as_ref() == png_bytes.as_slice())
        });

        drop(wl);
        let _ = srv.send(ServerCmd::Stop);
        let _ = th.join();
    }

    #[test]
    fn wlr_data_control_fallback_and_write_serves_paste_requests() {
        let (conn, srv, th) = spawn_mock_server(Proto::Wlr);
        let wl = match WaylandClipboard::from_connection(conn) {
            ConnectOutcome::Connected(wl) => wl,
            _ => panic!("expected Connected for wlr-data-control"),
        };

        let sample = "来自小米手机";
        wl.write_text(sample).unwrap();

        let snap = wait_for_snapshot(&wl, |i| {
            matches!(&i.content, CachedContent::Text(t) if t == sample)
        });
        assert_eq!(snap.digest, crate::clipboard::hash_bytes(1, sample.as_bytes()));

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut ok = false;
        while Instant::now() < deadline {
            let (tx, rx) = mpsc::channel();
            srv.send(ServerCmd::Inspect(tx)).unwrap();
            let (set_sel, mimes, pasted) = rx.recv_timeout(Duration::from_secs(1)).unwrap();
            if set_sel
                && mimes.iter().any(|m| m == "text/plain;charset=utf-8")
                && pasted.as_deref() == Some(sample)
            {
                ok = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(ok, "mock server did not receive expected set_selection & paste payload");

        drop(wl);
        let _ = srv.send(ServerCmd::Stop);
        let _ = th.join();
    }

    #[test]
    fn unsupported_compositor_signals_clean_fallback() {
        let (conn, srv, th) = spawn_mock_server(Proto::None);
        assert!(matches!(
            WaylandClipboard::from_connection(conn),
            ConnectOutcome::Unsupported
        ));
        let _ = srv.send(ServerCmd::Stop);
        let _ = th.join();
    }

    #[test]
    fn slow_initial_owner_stays_pending_until_resolved() {
        let (conn, srv, th) = spawn_mock_server_with_init(
            Proto::Ext,
            InitialSelection::SlowOffer {
                payloads: vec![(
                    "text/plain;charset=utf-8".into(),
                    b"preexisting secret".to_vec(),
                )],
                delay: Duration::from_millis(320),
            },
        );
        let wl = match WaylandClipboard::from_connection(conn) {
            ConnectOutcome::Connected(wl) => wl,
            _ => panic!("expected Connected for ext-data-control"),
        };

        assert!(
            matches!(wl.poll_snapshot(), SnapshotPoll::Pending),
            "slow initial selection must remain Pending until reader completes"
        );

        let deadline = Instant::now() + Duration::from_secs(2);
        let resolved = loop {
            match wl.poll_snapshot() {
                SnapshotPoll::Ready(item) => break item,
                SnapshotPoll::Pending => {
                    assert!(
                        Instant::now() < deadline,
                        "timed out waiting for slow initial selection to resolve"
                    );
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        };
        let item = resolved.expect("expected preexisting selection item");
        assert!(matches!(&item.content, CachedContent::Text(t) if t == "preexisting secret"));

        drop(wl);
        let _ = srv.send(ServerCmd::Stop);
        let _ = th.join();
    }

    #[test]
    fn empty_initial_null_selection_resolves_immediately() {
        let (conn, srv, th) = spawn_mock_server_with_init(Proto::Ext, InitialSelection::Null);
        let wl = match WaylandClipboard::from_connection(conn) {
            ConnectOutcome::Connected(wl) => wl,
            _ => panic!("expected Connected for ext-data-control"),
        };

        assert!(
            matches!(wl.poll_snapshot(), SnapshotPoll::Ready(None)),
            "empty initial null selection must resolve immediately as Ready(None)"
        );

        srv.send(ServerCmd::PushOffer(vec![(
            "text/plain;charset=utf-8".into(),
            b"first real copy".to_vec(),
        )]))
        .unwrap();
        let item = wait_for_snapshot(&wl, |i| {
            matches!(&i.content, CachedContent::Text(t) if t == "first real copy")
        });
        assert_eq!(item.digest, crate::clipboard::hash_bytes(1, b"first real copy"));

        drop(wl);
        let _ = srv.send(ServerCmd::Stop);
        let _ = th.join();
    }
}
