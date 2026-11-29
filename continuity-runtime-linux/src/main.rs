//! Linux continuity-runtime JSON-RPC host for HyperConnect AI (小米互传).
use mi_continuity_linux::{
    account,
    handshake::{self, SessionConfig, SyncEvent},
    mdns::{DiscoveredEndpoint, MdnsBrowser},
    private,
    share_queue::{self, ProgressSink, TransferUpdate},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{IpAddr, SocketAddr},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone)]
struct DeviceEntry {
    id: String,
    name: String,
    device_type: String,
    addr: SocketAddr,
    online: bool,
    same_account: bool,
    can_share: bool,
    model_name: String,
}

#[derive(Clone)]
struct ActiveTransfer {
    operation_id: String,
    device_id: String,
    status: String,
    progress: u8,
    running: bool,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
struct CachedEndpoint {
    addr: SocketAddr,
    device_id_hex: String,
    device_type: u8,
    model: Option<String>,
}

fn endpoint_cache_path(data_dir: &Path) -> PathBuf {
    data_dir.join("last-endpoints.json")
}

fn load_cached_endpoints(data_dir: &Path) -> Vec<CachedEndpoint> {
    let Ok(raw) = std::fs::read_to_string(endpoint_cache_path(data_dir)) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_cached_endpoints(data_dir: &Path, items: &[CachedEndpoint]) {
    if let Ok(json) = serde_json::to_string_pretty(items) {
        let _ = std::fs::write(endpoint_cache_path(data_dir), json);
    }
}

fn fallback_endpoints_from_cache(
    cached: &[CachedEndpoint],
    peer_ips: &[IpAddr],
) -> Vec<DiscoveredEndpoint> {
    let mut out = Vec::new();
    let mut seen_addrs = Vec::new();
    let now = Instant::now();

    // Prioritize known live peer IPs (e.g. ADB / manual probe) paired with cached KCP ports.
    let mut ports = Vec::new();
    for c in cached {
        if !ports.contains(&c.addr.port()) {
            ports.push(c.addr.port());
        }
    }
    for &ip in peer_ips {
        for &port in &ports {
            let addr = SocketAddr::new(ip, port);
            if !seen_addrs.contains(&addr) {
                seen_addrs.push(addr);
                let tmpl = cached.iter().find(|c| c.addr.port() == port);
                out.push(DiscoveredEndpoint {
                    addr,
                    device_id_hex: tmpl
                        .map(|c| c.device_id_hex.clone())
                        .unwrap_or_else(|| format!("peer-{ip}")),
                    device_type: tmpl.map(|c| c.device_type).unwrap_or(1),
                    model: tmpl.and_then(|c| c.model.clone()),
                    last_seen: now,
                });
            }
        }
    }
    for c in cached {
        if !seen_addrs.contains(&c.addr) {
            seen_addrs.push(c.addr);
            out.push(DiscoveredEndpoint {
                addr: c.addr,
                device_id_hex: c.device_id_hex.clone(),
                device_type: c.device_type,
                model: c.model.clone(),
                last_seen: now,
            });
        }
    }
    out
}

struct RuntimeState {
    data_dir: PathBuf,
    download_dir: PathBuf,
    privacy_agreed: bool,
    logged_in: bool,
    user_id: Option<String>,
    c_user_id: Option<String>,
    pass_token: Option<String>,
    nick_name: Option<String>,
    session: Option<account::Session>,
    certs_ready: bool,
    certs_error: Option<String>,
    discovered: HashMap<SocketAddr, DiscoveredEndpoint>,
    cached_endpoints: Vec<CachedEndpoint>,
    manual_probe_ips: Vec<IpAddr>,
    adb_endpoints: mi_continuity_linux::mdns::AdbServiceEndpoints,
    devices: HashMap<SocketAddr, DeviceEntry>,
    selected_device_id: Option<String>,
    active_transfer: Option<ActiveTransfer>,
    mirror_children: Vec<(String, std::process::Child)>,
    force_mdns_refresh: bool,
    seq: u64,
}

impl RuntimeState {
    fn refresh_mirrors(&mut self) -> Option<String> {
        self.mirror_children
            .retain_mut(|(_, child)| matches!(child.try_wait(), Ok(None)));
        self.mirror_children.first().map(|(did, _)| did.clone())
    }

    fn device_list_json(&self) -> Vec<Value> {
        let mut list: Vec<&DeviceEntry> = self.devices.values().collect();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        let has_selected = self
            .selected_device_id
            .as_ref()
            .is_some_and(|sid| list.iter().any(|d| &d.id == sid));
        let scrcpy_ready = mi_continuity_linux::scrcpy::resolve_tools().is_some();
        list.into_iter()
            .enumerate()
            .map(|(idx, d)| {
                let selected = if has_selected {
                    self.selected_device_id.as_deref() == Some(d.id.as_str())
                } else {
                    idx == 0
                };
                let mirror_cap = d.online && d.same_account && scrcpy_ready && d.device_type == "phone";
                json!({
                    "id": d.id,
                    "name": d.name,
                    "type": d.device_type,
                    "online": d.online,
                    "selected": selected,
                    "sameAccount": d.same_account,
                    "history": true,
                    "interconnectEligible": d.same_account,
                    "connectionState": if d.online { "connected" } else { "offline" },
                    "modelCode": d.device_type,
                    "modelName": d.model_name,
                    "marketName": d.model_name,
                    "capabilities": {
                        "fileTransfer": d.can_share,
                        "sharedDesktop": mirror_cap,
                        "screenMirroring": mirror_cap,
                        "networkCollaboration": false,
                        "keyboardMouseShare": mirror_cap,
                        "hotspot": false,
                        "clipboard": d.online && d.same_account,
                        "recentApps": mirror_cap,
                        "distributedCamera": false,
                        "padExtension": false
                    }
                })
            })
            .collect()
    }
}

fn default_download_dir() -> PathBuf {
    let base = if let Some(xdg) = std::env::var_os("XDG_DOWNLOAD_DIR") {
        let p = PathBuf::from(xdg);
        if p.is_absolute() {
            Some(p)
        } else {
            None
        }
    } else {
        None
    };
    let base = base.unwrap_or_else(|| {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let user_dirs = home.join(".config/user-dirs.dirs");
        if let Ok(content) = std::fs::read_to_string(&user_dirs) {
            for line in content.lines() {
                if let Some(val) = line.trim().strip_prefix("XDG_DOWNLOAD_DIR=") {
                    let cleaned = val.trim_matches('"').replace("$HOME", &home.to_string_lossy());
                    let p = PathBuf::from(cleaned);
                    if p.is_absolute() {
                        return p;
                    }
                }
            }
        }
        home.join("Downloads")
    });
    if base.file_name().is_some_and(|n| n == "HyperConnect") {
        base
    } else {
        base.join("HyperConnect")
    }
}

fn data_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp"))
                .join(".local/share")
        });
    base.join("hyperconnect-continuity")
}

fn send_frame(tx: &mpsc::Sender<Vec<u8>>, val: &Value) {
    if let Ok(bytes) = serde_json::to_vec(val) {
        let len = (bytes.len() as u32).to_be_bytes();
        let mut frame = Vec::with_capacity(4 + bytes.len());
        frame.extend_from_slice(&len);
        frame.extend_from_slice(&bytes);
        let _ = tx.send(frame);
    }
}

fn emit_event(tx: &mpsc::Sender<Vec<u8>>, method: &str, params: Value) {
    send_frame(
        tx,
        &json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params
        }),
    );
}

fn emit_devices(state: &Arc<Mutex<RuntimeState>>, tx: &mpsc::Sender<Vec<u8>>) {
    let devices = {
        let guard = state.lock().unwrap();
        guard.device_list_json()
    };
    emit_event(
        tx,
        "interconnect.deviceListChanged",
        json!({ "devices": devices }),
    );
    emit_event(
        tx,
        "interconnect.fileTransferDeviceListChanged",
        json!({ "devices": devices }),
    );
}

fn enroll_account_background(state: Arc<Mutex<RuntimeState>>) {
    let (user_id, c_user_id, pass_token, dir) = {
        let guard = state.lock().unwrap();
        let Some(uid) = guard.user_id.clone() else {
            return;
        };
        let Some(pt) = guard.pass_token.clone() else {
            return;
        };
        (uid, guard.c_user_id.clone(), pt, guard.data_dir.clone())
    };
    std::thread::spawn(move || {
        let session_path = dir.join("session.json");
        let cached_ok = account::read_session(&session_path)
            .ok()
            .filter(|s| s.user_id == user_id);
        let session = if let Some(s) = cached_ok.filter(|_| {
            dir.join("lv2-cert.pem").exists() && dir.join("device-cert.pem").exists()
        }) {
            s
        } else {
            match account::login_with_passtoken(&user_id, c_user_id.as_deref(), &pass_token) {
                Ok(s) => {
                    if let Err(err) = account::account_certificate(&s, &dir.join("lv2-cert.pem")) {
                        eprintln!("[Continuity] lv2Cert enrollment failed: {err:#}");
                        if let Ok(mut g) = state.lock() {
                            g.certs_error = Some(format!("{err:#}"));
                        }
                        return;
                    }
                    if let Err(err) = account::device_certificate(&s, &dir) {
                        eprintln!("[Continuity] lyra/getCert enrollment failed: {err:#}");
                        if let Ok(mut g) = state.lock() {
                            g.certs_error = Some(format!("{err:#}"));
                        }
                        return;
                    }
                    if let Ok(bytes) = serde_json::to_vec(&s) {
                        let _ = private::save(&session_path, &bytes);
                    }
                    s
                }
                Err(err) => {
                    eprintln!("[Continuity] passToken -> miconnect login failed: {err:#}");
                    if let Ok(mut g) = state.lock() {
                        g.certs_error = Some(format!("{err:#}"));
                    }
                    return;
                }
            }
        };

        eprintln!(
            "[Continuity] Xiaomi miconnect certificates ready for user {}",
            session.user_id
        );
        if let Ok(mut g) = state.lock() {
            g.session = Some(session);
            g.certs_ready = true;
            g.certs_error = None;
        }
    });
}

fn device_type_str(t: u64) -> &'static str {
    match t {
        1 => "phone",
        2 | 3 => "pad",
        5 | 14 => "pc",
        _ => "phone",
    }
}

fn emit_transfer_update(
    state: &Arc<Mutex<RuntimeState>>,
    tx: &mpsc::Sender<Vec<u8>>,
    u: TransferUpdate,
) {
    if let Ok(mut g) = state.lock() {
        let terminal = matches!(
            u.status.as_str(),
            "completed" | "failed" | "cancelled" | "rejected"
        );
        if terminal {
            g.active_transfer = None;
        } else {
            g.active_transfer = Some(ActiveTransfer {
                operation_id: u.operation_id.clone(),
                device_id: u.device_id.clone(),
                status: u.status.clone(),
                progress: u.progress,
                running: true,
            });
        }
    }
    let mut payload = json!({
        "operationId": u.operation_id,
        "deviceId": u.device_id,
        "direction": u.direction,
        "status": u.status,
        "progress": u.progress,
        "currentSize": u.current_size,
        "totalSize": u.total_size,
        "fileCount": u.file_count,
    });
    if let Some(name) = u.file_name {
        payload["fileName"] = json!(name);
    }
    if let Some(sp) = u.save_path {
        payload["savePath"] = json!(sp);
    }
    if let Some(err) = u.error {
        payload["error"] = json!(err);
    }
    emit_event(tx, "interconnect.transferProgress", payload);
}

fn start_supervisor(state: Arc<Mutex<RuntimeState>>, tx: mpsc::Sender<Vec<u8>>, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut browser = match MdnsBrowser::new() {
            Ok(b) => Some(b),
            Err(err) => {
                eprintln!("[Continuity] Failed to bind mDNS socket: {err:#}");
                None
            }
        };
        struct SessionHandle {
            handle: std::thread::JoinHandle<()>,
            stop: Arc<AtomicBool>,
        }
        let mut sessions: HashMap<SocketAddr, SessionHandle> = HashMap::new();
        let mut last_adb_scan = Instant::now() - Duration::from_secs(30);
        let mut adb_peer_ips: Vec<IpAddr> = Vec::new();

        while !stop.load(Ordering::Relaxed) {
            let (ready, refresh, session_opt, data_dir, receive_dir, cached_snapshot, manual_ips) = {
                let mut g = state.lock().unwrap();
                let r = g.privacy_agreed && g.logged_in && g.certs_ready && g.session.is_some();
                let ref_now = g.force_mdns_refresh;
                g.force_mdns_refresh = false;
                (
                    r,
                    ref_now,
                    g.session.clone(),
                    g.data_dir.clone(),
                    g.download_dir.clone(),
                    g.cached_endpoints.clone(),
                    g.manual_probe_ips.clone(),
                )
            };

            if refresh || last_adb_scan.elapsed() >= Duration::from_secs(8) {
                adb_peer_ips = mi_continuity_linux::scrcpy::known_adb_peer_ips();
                last_adb_scan = Instant::now();
            }

            if let Some(b) = browser.as_mut() {
                let mut unicast_peers = manual_ips.clone();
                for ip in &adb_peer_ips {
                    if !unicast_peers.contains(ip) {
                        unicast_peers.push(*ip);
                    }
                }
                for ep in &cached_snapshot {
                    let ip = ep.addr.ip();
                    if !unicast_peers.contains(&ip) {
                        unicast_peers.push(ip);
                    }
                }
                let adb_eps = b.adb_endpoints();
                for sock in adb_eps.connect.iter().chain(adb_eps.pairing.iter()) {
                    if !unicast_peers.contains(&sock.ip()) {
                        unicast_peers.push(sock.ip());
                    }
                }
                b.set_unicast_peers(unicast_peers.clone());
                if refresh {
                    b.send_query();
                }
                let live_eps = b.poll();
                let adb_eps = b.adb_endpoints();
                let mut cache_to_save: Option<Vec<CachedEndpoint>> = None;
                let effective_eps = if !live_eps.is_empty() {
                    let new_cache: Vec<CachedEndpoint> = live_eps
                        .iter()
                        .map(|ep| CachedEndpoint {
                            addr: ep.addr,
                            device_id_hex: ep.device_id_hex.clone(),
                            device_type: ep.device_type,
                            model: ep.model.clone(),
                        })
                        .collect();
                    if new_cache != cached_snapshot {
                        cache_to_save = Some(new_cache);
                    }
                    live_eps
                } else {
                    fallback_endpoints_from_cache(&cached_snapshot, &unicast_peers)
                };

                let mut changed = false;
                {
                    let mut g = state.lock().unwrap();
                    if let Some(ref updated_cache) = cache_to_save {
                        g.cached_endpoints = updated_cache.clone();
                        save_cached_endpoints(&g.data_dir, updated_cache);
                    }
                    g.adb_endpoints = adb_eps;
                    let mut current_addrs = std::collections::HashSet::new();
                    for ep in &effective_eps {
                        current_addrs.insert(ep.addr);
                        g.discovered.insert(ep.addr, ep.clone());
                    }
                    g.discovered.retain(|addr, _| current_addrs.contains(addr));
                    let before = g.devices.len();
                    g.devices
                        .retain(|addr, _| current_addrs.contains(addr) || share_queue::is_connected(*addr));
                    if g.devices.len() != before {
                        changed = true;
                    }
                }
                if changed {
                    emit_devices(&state, &tx);
                }
            }

            if !ready {
                for (_, s) in sessions.drain() {
                    s.stop.store(true, Ordering::Relaxed);
                }
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }

            let session = session_opt.unwrap();
            let targets: Vec<DiscoveredEndpoint> = {
                let g = state.lock().unwrap();
                g.discovered.values().cloned().collect()
            };

            let target_addrs: std::collections::HashSet<SocketAddr> =
                targets.iter().map(|e| e.addr).collect();
            sessions.retain(|addr, s| {
                if !target_addrs.contains(addr) && !share_queue::is_connected(*addr) {
                    s.stop.store(true, Ordering::Relaxed);
                }
                if s.handle.is_finished() {
                    let mut removed = false;
                    if let Ok(mut g) = state.lock() {
                        removed = g.devices.remove(addr).is_some();
                    }
                    if removed {
                        emit_devices(&state, &tx);
                    }
                    false
                } else {
                    true
                }
            });

            for ep in targets {
                sessions.entry(ep.addr).or_insert_with(|| {
                    let s_stop = Arc::new(AtomicBool::new(false));
                    let s_stop_c = s_stop.clone();
                    let st = state.clone();
                    let tx_c = tx.clone();
                    let cfg = SessionConfig {
                        data_dir: data_dir.clone(),
                        receive_dir: receive_dir.clone(),
                        session: session.clone(),
                    };
                    let fallback_model = ep.model.clone().unwrap_or_else(|| "Xiaomi Device".into());
                    let fallback_type = device_type_str(u64::from(ep.device_type)).to_owned();
                    let addr = ep.addr;

                    let handle = std::thread::spawn(move || {
                        let mut backoff = 2u64;
                        while !s_stop_c.load(Ordering::Relaxed) {
                            let st_ev = st.clone();
                            let tx_ev = tx_c.clone();
                            let fm = fallback_model.clone();
                            let ft = fallback_type.clone();
                            let recv_dir_str = cfg.receive_dir.to_string_lossy().into_owned();
                            let incoming_meta: Mutex<HashMap<String, (String, usize, u64)>> =
                                Mutex::new(HashMap::new());
                            let res = handshake::sync_target(&cfg, addr, &s_stop_c, &|ev| {
                                match ev {
                                    SyncEvent::Connected => {
                                        share_queue::set_connected(addr, true);
                                    }
                                    SyncEvent::PeerCapabilities(peer) => {
                                        let entry = DeviceEntry {
                                            id: peer.id.clone(),
                                            name: if peer.name.is_empty() {
                                                fm.clone()
                                            } else {
                                                peer.name.clone()
                                            },
                                            device_type: device_type_str(peer.device_type).into(),
                                            addr,
                                            online: true,
                                            same_account: true,
                                            can_share: peer.can_share_files(),
                                            model_name: fm.clone(),
                                        };
                                        if let Ok(mut g) = st_ev.lock() {
                                            g.devices.insert(addr, entry);
                                        }
                                        emit_devices(&st_ev, &tx_ev);
                                    }
                                    SyncEvent::IncomingStarted {
                                        operation_id,
                                        file_name,
                                        file_count,
                                        total_size,
                                    } => {
                                        if let Ok(mut m) = incoming_meta.lock() {
                                            m.insert(
                                                operation_id.clone(),
                                                (file_name.clone(), file_count, total_size),
                                            );
                                        }
                                        let dev_id = st_ev
                                            .lock()
                                            .ok()
                                            .and_then(|g| g.devices.get(&addr).map(|d| d.id.clone()))
                                            .unwrap_or_else(|| addr.to_string());
                                        emit_transfer_update(
                                            &st_ev,
                                            &tx_ev,
                                            TransferUpdate {
                                                operation_id,
                                                device_id: dev_id,
                                                direction: "receive".into(),
                                                status: "running".into(),
                                                progress: 0,
                                                current_size: 0,
                                                total_size,
                                                file_name: Some(file_name),
                                                file_count,
                                                save_path: Some(recv_dir_str.clone()),
                                                error: None,
                                            },
                                        );
                                    }
                                    SyncEvent::IncomingProgress {
                                        operation_id,
                                        received,
                                        total,
                                    } => {
                                        let meta = incoming_meta
                                            .lock()
                                            .ok()
                                            .and_then(|m| m.get(&operation_id).cloned());
                                        let (file_name, file_count) = match meta {
                                            Some((n, c, _)) => (Some(n), c),
                                            None => (None, 1),
                                        };
                                        let dev_id = st_ev
                                            .lock()
                                            .ok()
                                            .and_then(|g| g.devices.get(&addr).map(|d| d.id.clone()))
                                            .unwrap_or_else(|| addr.to_string());
                                        let pct = if total == 0 {
                                            100
                                        } else {
                                            ((u128::from(received) * 100) / u128::from(total))
                                                .min(100) as u8
                                        };
                                        emit_transfer_update(
                                            &st_ev,
                                            &tx_ev,
                                            TransferUpdate {
                                                operation_id,
                                                device_id: dev_id,
                                                direction: "receive".into(),
                                                status: "running".into(),
                                                progress: pct,
                                                current_size: received,
                                                total_size: total,
                                                file_name,
                                                file_count,
                                                save_path: Some(recv_dir_str.clone()),
                                                error: None,
                                            },
                                        );
                                    }
                                    SyncEvent::IncomingCompleted {
                                        operation_id,
                                        files,
                                    } => {
                                        let meta = incoming_meta
                                            .lock()
                                            .ok()
                                            .and_then(|mut m| m.remove(&operation_id));
                                        let (file_name, meta_count, total_size) = match meta {
                                            Some((n, c, sz)) => (Some(n), c, sz.max(1)),
                                            None => (None, files as usize, 1),
                                        };
                                        let dev_id = st_ev
                                            .lock()
                                            .ok()
                                            .and_then(|g| g.devices.get(&addr).map(|d| d.id.clone()))
                                            .unwrap_or_else(|| addr.to_string());
                                        emit_transfer_update(
                                            &st_ev,
                                            &tx_ev,
                                            TransferUpdate {
                                                operation_id,
                                                device_id: dev_id,
                                                direction: "receive".into(),
                                                status: "completed".into(),
                                                progress: 100,
                                                current_size: total_size,
                                                total_size,
                                                file_name,
                                                file_count: (files as usize).max(meta_count),
                                                save_path: Some(recv_dir_str.clone()),
                                                error: None,
                                            },
                                        );
                                    }
                                    SyncEvent::IncomingFailed {
                                        operation_id,
                                        error,
                                    } => {
                                        let meta = incoming_meta
                                            .lock()
                                            .ok()
                                            .and_then(|mut m| m.remove(&operation_id));
                                        let (file_name, file_count, total_size) = match meta {
                                            Some((n, c, sz)) => (Some(n), c, sz),
                                            None => (None, 1, 0),
                                        };
                                        let dev_id = st_ev
                                            .lock()
                                            .ok()
                                            .and_then(|g| g.devices.get(&addr).map(|d| d.id.clone()))
                                            .unwrap_or_else(|| addr.to_string());
                                        emit_transfer_update(
                                            &st_ev,
                                            &tx_ev,
                                            TransferUpdate {
                                                operation_id,
                                                device_id: dev_id,
                                                direction: "receive".into(),
                                                status: "failed".into(),
                                                progress: 0,
                                                current_size: 0,
                                                total_size,
                                                file_name,
                                                file_count,
                                                save_path: None,
                                                error: Some(error),
                                            },
                                        );
                                    }
                                    SyncEvent::ClipboardSent(n) => {
                                        eprintln!("[Continuity] Clipboard -> phone synced ({n})");
                                    }
                                    SyncEvent::ClipboardReceived(n) => {
                                        eprintln!("[Continuity] Phone -> Linux clipboard updated ({n} bytes)");
                                    }
                                    SyncEvent::ClipboardImageOffered => {
                                        eprintln!("[Continuity] Clipboard image offered to phone");
                                    }
                                    _ => {}
                                }
                            });
                            share_queue::set_connected(addr, false);
                            let removed = st.lock().ok().and_then(|mut g| g.devices.remove(&addr)).is_some();
                            if removed {
                                emit_devices(&st, &tx_c);
                            }
                            if s_stop_c.load(Ordering::Relaxed) {
                                break;
                            }
                            if let Err(err) = res {
                                eprintln!(
                                    "[Continuity] Session to {} ({}) ended: {err:#}; retry in {}s",
                                    addr, ft, backoff
                                );
                                share_queue::fail_pending(addr, &format!("{err:#}"));
                            }
                            for _ in 0..backoff * 4 {
                                if s_stop_c.load(Ordering::Relaxed) {
                                    return;
                                }
                                std::thread::sleep(Duration::from_millis(250));
                            }
                            backoff = (backoff * 2).min(20);
                        }
                    });
                    SessionHandle {
                        handle,
                        stop: s_stop,
                    }
                });
            }

            std::thread::sleep(Duration::from_millis(250));
        }
    });
}

fn handle_rpc(
    method: &str,
    params: &Value,
    state: &Arc<Mutex<RuntimeState>>,
    tx: &mpsc::Sender<Vec<u8>>,
) -> Result<Value, (i64, String)> {
    match method {
        "interconnect.ping" => Ok(json!({ "ok": true })),
        "interconnect.getPlatformStatus" => Ok(json!({
            "platform": "linux",
            "nativeHostAvailable": true,
            "availability": "ready",
            "protocolVersion": "1.0.0",
            "hostVersion": "1.2.0-linux",
            "supportedMethods": [
                "interconnect.ping",
                "interconnect.getPlatformStatus",
                "interconnect.getAccountStatus",
                "interconnect.syncAccount",
                "interconnect.acceptPrivacyConsent",
                "interconnect.withdrawPrivacyConsent",
                "interconnect.listDevices",
                "interconnect.switchDevice",
                "interconnect.removeDevice",
                "interconnect.getRecentApps",
                "interconnect.checkAppIsValid",
                "interconnect.openRecentApp",
                "interconnect.disconnectRecentApp",
                "interconnect.openSharedDesktop",
                "interconnect.activateSharedDesktop",
                "interconnect.disconnectSharedDesktop",
                "interconnect.getSharedDesktopStatus",
                "interconnect.getSharedDesktopFocus",
                "interconnect.refreshFileTransferDiscovery",
                "interconnect.openFileTransfer",
                "interconnect.sendFileTransfer",
                "interconnect.cancelFileTransfer",
                "interconnect.getFileTransferStatus",
                "interconnect.getFeatureSettings",
                "interconnect.setFeatureSetting",
                "interconnect.getNetworkStatus",
                "interconnect.getPrivateNetworkStatus",
                "interconnect.getLocationAuthorizationStatus",
                "interconnect.requestLocationPermission",
                "interconnect.checkEnv"
            ]
        })),
        "interconnect.getAccountStatus" => {
            let g = state.lock().unwrap();
            Ok(json!({
                "loggedIn": g.logged_in,
                "userId": g.user_id,
                "displayName": g.nick_name.clone().or_else(|| g.user_id.clone()),
                "tokenAvailable": g.certs_ready,
                "source": "native-host"
            }))
        }
        "interconnect.syncAccount" => {
            let logged_in = params.get("loggedIn").and_then(Value::as_bool).unwrap_or(false);
            if !logged_in {
                let mut g = state.lock().unwrap();
                g.logged_in = false;
                g.user_id = None;
                g.c_user_id = None;
                g.pass_token = None;
                g.session = None;
                g.certs_ready = false;
                g.devices.clear();
                drop(g);
                emit_devices(state, tx);
                return Ok(json!({ "accepted": true }));
            }
            let uid = params
                .get("userId")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let c_uid = params
                .get("cUserId")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let pt = params
                .get("passToken")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let nick = params
                .get("nickName")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let changed = {
                let mut g = state.lock().unwrap();
                let c = g.user_id != uid || g.pass_token != pt || !g.certs_ready;
                g.logged_in = true;
                g.user_id = uid;
                g.c_user_id = c_uid;
                g.pass_token = pt;
                g.nick_name = nick;
                c
            };
            if changed {
                enroll_account_background(state.clone());
            }
            Ok(json!({ "accepted": true }))
        }
        "interconnect.acceptPrivacyConsent" => {
            {
                let mut g = state.lock().unwrap();
                g.privacy_agreed = true;
                g.force_mdns_refresh = true;
            }
            Ok(json!({ "accepted": true, "operationId": "linux-accept-privacy" }))
        }
        "interconnect.withdrawPrivacyConsent" => {
            {
                let mut g = state.lock().unwrap();
                g.privacy_agreed = false;
                g.devices.clear();
            }
            emit_devices(state, tx);
            Ok(json!({ "accepted": true, "operationId": "linux-withdraw-privacy" }))
        }
        "interconnect.listDevices" => {
            let devices = {
                let mut g = state.lock().unwrap();
                let _ = std::fs::create_dir_all(&g.download_dir);
                g.force_mdns_refresh = true;
                g.device_list_json()
            };
            Ok(json!({ "devices": devices }))
        }
        "interconnect.switchDevice" => {
            let device_id = params
                .get("deviceId")
                .and_then(Value::as_str)
                .ok_or((-32602, "Missing deviceId".to_owned()))?;
            let exists = {
                let mut g = state.lock().unwrap();
                let found = g.devices.values().any(|d| d.id == device_id);
                if found {
                    g.selected_device_id = Some(device_id.to_owned());
                }
                found
            };
            if exists {
                emit_devices(state, tx);
                Ok(json!({ "accepted": true }))
            } else {
                Ok(json!({ "accepted": false, "reason": "Device not found" }))
            }
        }
        "interconnect.removeDevice" => {
            let device_id = params.get("deviceId").and_then(Value::as_str);
            {
                let mut g = state.lock().unwrap();
                if let Some(did) = device_id {
                    if g.selected_device_id.as_deref() == Some(did) {
                        g.selected_device_id = None;
                    }
                    g.devices.retain(|_, d| d.id != did);
                }
            }
            emit_devices(state, tx);
            Ok(json!({ "accepted": true }))
        }
        "interconnect.getRecentApps" => {
            let device_id = params.get("deviceId").and_then(Value::as_str);
            let peer_ip = {
                let g = state.lock().unwrap();
                device_id
                    .and_then(|did| g.devices.values().find(|d| d.id == did))
                    .or_else(|| g.devices.values().next())
                    .map(|d| d.addr.ip())
            };
            let tools = mi_continuity_linux::scrcpy::resolve_tools();
            let apps: Vec<Value> =
                mi_continuity_linux::scrcpy::query_recent_apps(tools.as_ref(), peer_ip)
                    .into_iter()
                    .map(|(id, name, pkg)| {
                        json!({
                            "id": id,
                            "name": name,
                            "packageName": pkg
                        })
                    })
                    .collect();
            Ok(json!({ "apps": apps }))
        }
        "interconnect.checkAppIsValid" => {
            let app_id = params.get("appId").and_then(Value::as_str).unwrap_or("");
            let valid = mi_continuity_linux::scrcpy::find_app_package(app_id).is_some();
            Ok(json!({ "valid": valid }))
        }
        "interconnect.openSharedDesktop" | "interconnect.openRecentApp" => {
            let device_id = params
                .get("deviceId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let app_id = params.get("appId").and_then(Value::as_str);
            let start_pkg = if method == "interconnect.openRecentApp" {
                let pkg = app_id.and_then(mi_continuity_linux::scrcpy::find_app_package);
                if pkg.is_none() {
                    return Err((-32602, "未知的应用标识".to_owned()));
                }
                pkg
            } else {
                None
            };
            let tools = mi_continuity_linux::scrcpy::resolve_tools().ok_or_else(|| {
                (-32000, "未找到内置 scrcpy 组件，请重新安装软件包".to_owned())
            })?;
            let (dev_id, dev_name, peer_ip, mdns_eps) = {
                let g = state.lock().unwrap();
                let found = g
                    .devices
                    .values()
                    .find(|d| d.id == device_id)
                    .or_else(|| g.devices.values().next());
                match found {
                    Some(d) => (
                        d.id.clone(),
                        d.name.clone(),
                        Some(d.addr.ip()),
                        g.adb_endpoints.clone(),
                    ),
                    None => (
                        device_id.clone(),
                        "小米手机".to_owned(),
                        None,
                        g.adb_endpoints.clone(),
                    ),
                }
            };
            match mi_continuity_linux::scrcpy::try_launch_mirror(
                &tools,
                &dev_name,
                peer_ip,
                &mdns_eps,
                start_pkg,
            ) {
                Ok(mi_continuity_linux::scrcpy::LaunchOutcome::Launched(child)) => {
                    let op_id = {
                        let mut g = state.lock().unwrap();
                        g.seq += 1;
                        g.mirror_children.push((dev_id.clone(), child));
                        format!("scrcpy-{}", g.seq)
                    };
                    emit_event(
                        tx,
                        "interconnect.sharedDesktopStatusChanged",
                        json!({ "deviceId": dev_id, "status": "open", "windowId": op_id }),
                    );
                    Ok(json!({ "accepted": true, "operationId": op_id }))
                }
                Ok(mi_continuity_linux::scrcpy::LaunchOutcome::Unauthorized(msg)) => {
                    Err((-32000, msg))
                }
                Ok(mi_continuity_linux::scrcpy::LaunchOutcome::NeedsPairing(pairing_addrs)) => {
                    let st_c = state.clone();
                    let tx_c = tx.clone();
                    let dev_id_c = dev_id.clone();
                    let opened = mi_continuity_linux::scrcpy::spawn_pairing_and_launch(
                        tools,
                        dev_name,
                        peer_ip,
                        pairing_addrs,
                        start_pkg.map(str::to_owned),
                        move |child| {
                            let op_id = {
                                let mut g = st_c.lock().unwrap();
                                g.seq += 1;
                                g.mirror_children.push((dev_id_c.clone(), child));
                                format!("scrcpy-{}", g.seq)
                            };
                            emit_event(
                                &tx_c,
                                "interconnect.sharedDesktopStatusChanged",
                                json!({ "deviceId": dev_id_c, "status": "open", "windowId": op_id }),
                            );
                        },
                    );
                    let msg = if opened {
                        "已打开无线调试一键配对向导：首次无线使用请按弹窗输入 6 位配对码（已配对设备请确认手机「无线调试」开关已打开），配对后将自动打开投屏"
                    } else {
                        "无线调试配对向导窗口已在桌面打开，请在弹窗中输入配对码"
                    };
                    Err((-32000, msg.to_owned()))
                }
                Err(reason) => Err((-32000, reason)),
            }
        }
        "interconnect.activateSharedDesktop" => {
            let active = state.lock().unwrap().refresh_mirrors();
            Ok(json!({ "accepted": active.is_some() }))
        }
        "interconnect.disconnectSharedDesktop" | "interconnect.disconnectRecentApp" => {
            let prev = {
                let mut g = state.lock().unwrap();
                let first = g.refresh_mirrors();
                for (_, mut child) in g.mirror_children.drain(..) {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                first
            };
            if let Some(did) = prev {
                emit_event(
                    tx,
                    "interconnect.sharedDesktopStatusChanged",
                    json!({ "deviceId": did, "status": "closed" }),
                );
            }
            Ok(json!({ "accepted": true }))
        }
        "interconnect.getSharedDesktopStatus" => {
            let active = state.lock().unwrap().refresh_mirrors();
            Ok(json!({
                "status": if active.is_some() { "active" } else { "closed" },
                "deviceId": active
            }))
        }
        "interconnect.getSharedDesktopFocus" => {
            let active = state.lock().unwrap().refresh_mirrors();
            Ok(json!({ "focused": active.is_some(), "deviceId": active }))
        }
        "interconnect.openNativePanel" => {
            let panel = params.get("panel").and_then(Value::as_str).unwrap_or("");
            if panel == "addDevice" || panel.is_empty() {
                let mdns_eps = {
                    let mut g = state.lock().unwrap();
                    g.force_mdns_refresh = true;
                    g.adb_endpoints.clone()
                };
                let st = state.clone();
                let opened = mi_continuity_linux::scrcpy::spawn_add_device_dialog(
                    mdns_eps,
                    move |ip_opt| {
                        if let Ok(mut g) = st.lock() {
                            if let Some(ip) = ip_opt {
                                if !g.manual_probe_ips.contains(&ip) {
                                    g.manual_probe_ips.push(ip);
                                }
                            }
                            g.force_mdns_refresh = true;
                        }
                    },
                );
                Ok(json!({ "accepted": opened }))
            } else {
                Ok(json!({
                    "accepted": false,
                    "reason": format!("Linux 版不支持打开原生面板：{panel}")
                }))
            }
        }
        "interconnect.refreshFileTransferDiscovery" => {
            {
                let mut g = state.lock().unwrap();
                g.force_mdns_refresh = true;
            }
            Ok(json!({ "accepted": true }))
        }
        "interconnect.getFeatureSettings" => {
            let dir = state.lock().unwrap().download_dir.to_string_lossy().into_owned();
            Ok(json!({
                "settings": {
                    "fileTransferEnabled": true,
                    "fileTransferSaveDirectory": dir,
                    "downloadPath": dir,
                    "sharedDesktopEnabled": true,
                    "screenMirroringAudioEnabled": true,
                    "crossDeviceClipboardEnabled": true,
                    "networkCollaborationEnabled": false,
                    "keyboardMouseShareEnabled": false
                }
            }))
        }
        "interconnect.setFeatureSetting" => {
            let key = params.get("key").and_then(Value::as_str).unwrap_or("");
            if key == "fileTransferSaveDirectory" || key == "downloadPath" {
                if let Some(val) = params.get("value").and_then(Value::as_str) {
                    let p = PathBuf::from(val.trim());
                    if p.is_absolute() {
                        let _ = std::fs::create_dir_all(&p);
                        state.lock().unwrap().download_dir = p;
                        return Ok(json!({ "accepted": true }));
                    }
                    return Ok(json!({ "accepted": false, "reason": "Invalid directory path" }));
                }
            }
            Ok(json!({ "accepted": true }))
        }
        "interconnect.getNetworkStatus" => {
            let lan = !mi_continuity_linux::mdns::local_ipv4_interfaces().is_empty();
            Ok(json!({
                "connected": lan,
                "networkType": if lan { "wifi" } else { "none" },
                "hotspotActive": false,
                "lanAvailable": lan,
                "ssid": "LAN"
            }))
        }
        "interconnect.getPrivateNetworkStatus" => Ok(json!({
            "type": "a",
            "isPrivateNetworkAorB": true
        })),
        "interconnect.getLocationAuthorizationStatus" => Ok(json!({
            "authorization": "granted",
            "canRequest": false
        })),
        "interconnect.requestLocationPermission" => Ok(json!({
            "accepted": true,
            "authorization": "granted",
            "canRequest": false,
            "requestSubmitted": false
        })),
        "interconnect.checkEnv" => {
            let g = state.lock().unwrap();
            let lan = !mi_continuity_linux::mdns::local_ipv4_interfaces().is_empty();
            Ok(json!({
                "wifiEnabled": lan,
                "bluetoothEnabled": false,
                "accountLoggedIn": g.logged_in && g.certs_ready,
                "interconnectEnabled": g.privacy_agreed,
                "allReady": lan && g.logged_in && g.certs_ready && g.privacy_agreed,
                "fixedItems": []
            }))
        }
        "interconnect.getFileTransferStatus" => {
            let g = state.lock().unwrap();
            if let Some(t) = g.active_transfer.as_ref() {
                Ok(json!({
                    "running": t.running,
                    "status": t.status,
                    "progress": t.progress,
                    "operationId": t.operation_id
                }))
            } else {
                Ok(json!({
                    "running": false,
                    "status": "idle",
                    "progress": 0
                }))
            }
        }
        "interconnect.sendFileTransfer" => {
            let device_id = params
                .get("deviceId")
                .and_then(Value::as_str)
                .ok_or((-32602, "Missing deviceId".to_owned()))?;
            let paths: Vec<PathBuf> = params
                .get("filePaths")
                .and_then(Value::as_array)
                .ok_or((-32602, "Missing filePaths".to_owned()))?
                .iter()
                .filter_map(Value::as_str)
                .map(PathBuf::from)
                .collect();
            if paths.is_empty() {
                return Err((-32602, "filePaths must not be empty".to_owned()));
            }
            let (target_addr, op_id) = {
                let mut g = state.lock().unwrap();
                let addr = g
                    .devices
                    .values()
                    .find(|d| d.id == device_id && d.online && d.can_share)
                    .map(|d| d.addr)
                    .ok_or((-32000, "Target device is not online or connected".to_owned()))?;
                g.seq += 1;
                let ts = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis();
                (addr, format!("ft-linux-{ts}-{}", g.seq))
            };
            let st_c = state.clone();
            let tx_c = tx.clone();
            let sink: ProgressSink = Arc::new(move |upd| {
                emit_transfer_update(&st_c, &tx_c, upd);
            });
            share_queue::enqueue(
                op_id.clone(),
                device_id.to_owned(),
                target_addr,
                paths,
                sink,
            );
            Ok(json!({
                "accepted": true,
                "operationId": op_id
            }))
        }
        "interconnect.openFileTransfer" => {
            if let (Some(did), Some(arr)) = (
                params.get("deviceId").and_then(Value::as_str),
                params.get("filePaths").and_then(Value::as_array),
            ) {
                if !arr.is_empty() {
                    return handle_rpc(
                        "interconnect.sendFileTransfer",
                        &json!({ "deviceId": did, "filePaths": arr }),
                        state,
                        tx,
                    );
                }
            }
            Ok(json!({
                "accepted": true,
                "operationId": "open-file-transfer"
            }))
        }
        "interconnect.cancelFileTransfer" | "interconnect.cancelReceiveTransfer" => {
            let op_id = params
                .get("operationId")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or_else(|| {
                    state
                        .lock()
                        .unwrap()
                        .active_transfer
                        .as_ref()
                        .map(|t| t.operation_id.clone())
                });
            if let Some(id) = op_id {
                share_queue::cancel(&id);
                return Ok(json!({ "accepted": true, "operationId": id }));
            }
            Ok(json!({ "accepted": false, "reason": "No active transfer" }))
        }
        "interconnect.respondToTransfer"
        | "interconnect.sendFileListConfirmed"
        | "interconnect.respondToHotspotConfirm"
        | "interconnect.respondToHotspotDisconnectConfirm" => Ok(json!({ "accepted": true })),
        _ => Ok(json!({
            "accepted": false,
            "reason": format!("Method {method} is not supported on Linux")
        })),
    }
}

fn parse_socket_arg() -> String {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--socket" {
            if let Some(val) = args.next() {
                return val;
            }
        } else if let Some(val) = arg.strip_prefix("--socket=") {
            return val.to_owned();
        }
    }
    if let Ok(val) = std::env::var("MICLAW_INTERCONNECT_SOCK") {
        if !val.is_empty() {
            return val;
        }
    }
    let uid = unsafe { libc::getuid() };
    if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR") {
        if !xdg.is_empty() {
            return format!("{xdg}/miclaw-interconnect-generic.sock");
        }
    }
    format!("/tmp/miclaw-interconnect-generic-{uid}.sock")
}

fn main() {
    let sock_path = parse_socket_arg();
    let ddir = data_dir();
    let _ = std::fs::create_dir_all(&ddir);
    let dl_dir = default_download_dir();
    let _ = std::fs::create_dir_all(&dl_dir);
    mi_continuity_linux::scrcpy::warm_adb_server();

    eprintln!("[Continuity] Starting mi-continuity-linux, socket={sock_path}");

    let mut stream = None;
    for _ in 0..40 {
        match UnixStream::connect(&sock_path) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(_) => std::thread::sleep(Duration::from_millis(250)),
        }
    }
    let stream = match stream {
        Some(s) => s,
        None => {
            eprintln!("[Continuity] Failed to connect to Electron socket {sock_path}");
            std::process::exit(1);
        }
    };

    let mut writer = stream.try_clone().expect("clone unix stream");
    let mut reader = stream;

    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_w = stop.clone();

    std::thread::spawn(move || {
        while let Ok(frame) = rx.recv() {
            if writer.write_all(&frame).is_err() || writer.flush().is_err() {
                stop_w.store(true, Ordering::Relaxed);
                break;
            }
        }
    });

    // Send mandatory system.handshake + interconnect.hello notification
    send_frame(
        &tx,
        &json!({
            "jsonrpc": "2.0",
            "id": "handshake-1",
            "method": "system.handshake",
            "params": {
                "clientName": "continuity-runtime",
                "clientVersion": "1.2.0",
                "protocolVersion": "1.0.0"
            }
        }),
    );
    send_frame(
        &tx,
        &json!({
            "jsonrpc": "2.0",
            "method": "interconnect.hello",
            "params": {
                "client": "continuity-runtime",
                "protocolVersion": "1.0.0"
            }
        }),
    );

    let cached_endpoints = load_cached_endpoints(&ddir);
    let state = Arc::new(Mutex::new(RuntimeState {
        data_dir: ddir,
        download_dir: dl_dir,
        privacy_agreed: true,
        logged_in: false,
        user_id: None,
        c_user_id: None,
        pass_token: None,
        nick_name: None,
        session: None,
        certs_ready: false,
        certs_error: None,
        discovered: HashMap::new(),
        cached_endpoints,
        manual_probe_ips: Vec::new(),
        adb_endpoints: Default::default(),
        devices: HashMap::new(),
        selected_device_id: None,
        active_transfer: None,
        mirror_children: Vec::new(),
        force_mdns_refresh: false,
        seq: 0,
    }));

    start_supervisor(state.clone(), tx.clone(), stop.clone());

    let mut len_buf = [0u8; 4];
    while !stop.load(Ordering::Relaxed) {
        if reader.read_exact(&mut len_buf).is_err() {
            break;
        }
        let len = u32::from_be_bytes(len_buf) as usize;
        if len == 0 || len > 16 * 1024 * 1024 {
            eprintln!("[Continuity] Invalid JSON-RPC frame size {len}");
            break;
        }
        let mut body = vec![0u8; len];
        if reader.read_exact(&mut body).is_err() {
            break;
        }
        let Ok(msg) = serde_json::from_slice::<Value>(&body) else {
            continue;
        };
        if let (Some(id), Some(method)) = (msg.get("id").cloned(), msg.get("method").and_then(Value::as_str)) {
            let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
            match handle_rpc(method, &params, &state, &tx) {
                Ok(result) => send_frame(
                    &tx,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": result
                    }),
                ),
                Err((code, message)) => send_frame(
                    &tx,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": code, "message": message }
                    }),
                ),
            }
        }
    }

    stop.store(true, Ordering::Relaxed);
    eprintln!("[Continuity] Disconnected from Electron socket, exiting.");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_download_dir_appends_hyperconnect() {
        let p = default_download_dir();
        assert_eq!(p.file_name().and_then(|n| n.to_str()), Some("HyperConnect"));
    }

    #[test]
    fn device_list_marks_interconnect_eligible_and_respects_selected() {
        let addr1: SocketAddr = "192.168.1.2:45537".parse().unwrap();
        let addr2: SocketAddr = "192.168.1.3:45537".parse().unwrap();
        let mut devices = HashMap::new();
        devices.insert(
            addr1,
            DeviceEntry {
                id: "dev-a".into(),
                name: "Alpha".into(),
                device_type: "phone".into(),
                addr: addr1,
                online: true,
                same_account: true,
                can_share: true,
                model_name: "Alpha".into(),
            },
        );
        devices.insert(
            addr2,
            DeviceEntry {
                id: "dev-b".into(),
                name: "Beta".into(),
                device_type: "phone".into(),
                addr: addr2,
                online: true,
                same_account: true,
                can_share: true,
                model_name: "Beta".into(),
            },
        );
        let state = RuntimeState {
            data_dir: PathBuf::from("/tmp/hc-test-data"),
            download_dir: PathBuf::from("/tmp/hc-test-dl"),
            privacy_agreed: true,
            logged_in: true,
            user_id: Some("123".into()),
            c_user_id: None,
            pass_token: None,
            nick_name: None,
            session: None,
            certs_ready: true,
            certs_error: None,
            discovered: HashMap::new(),
            cached_endpoints: Vec::new(),
            manual_probe_ips: Vec::new(),
            adb_endpoints: Default::default(),
            devices,
            selected_device_id: Some("dev-b".into()),
            active_transfer: None,
            mirror_children: Vec::new(),
            force_mdns_refresh: false,
            seq: 0,
        };
        let list = state.device_list_json();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["id"], "dev-a");
        assert_eq!(list[0]["selected"], false);
        assert_eq!(list[0]["interconnectEligible"], true);
        assert_eq!(list[0]["capabilities"]["clipboard"], true);
        assert_eq!(list[1]["id"], "dev-b");
        assert_eq!(list[1]["selected"], true);
    }

    #[test]
    fn fallback_endpoints_prioritizes_adb_ip_with_cached_port() {
        let cached = vec![CachedEndpoint {
            addr: "192.168.1.2:45537".parse().unwrap(),
            device_id_hex: "501b74b8".into(),
            device_type: 1,
            model: Some("Noah的REDMI K90 Ultra".into()),
        }];
        let peer_ips = vec!["192.168.1.8".parse::<IpAddr>().unwrap()];
        let eps = fallback_endpoints_from_cache(&cached, &peer_ips);
        assert_eq!(eps.len(), 2);
        assert_eq!(eps[0].addr, "192.168.1.8:45537".parse::<SocketAddr>().unwrap());
        assert_eq!(eps[1].addr, "192.168.1.2:45537".parse::<SocketAddr>().unwrap());
        assert_eq!(eps[0].model.as_deref(), Some("Noah的REDMI K90 Ultra"));
    }
}
