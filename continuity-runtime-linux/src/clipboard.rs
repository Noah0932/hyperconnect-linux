//! Linux X11/Wayland clipboard watcher & writer for `universalClipboard` (text, images, and copied files).
use sha2::{Digest, Sha256};
use std::{
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub(crate) const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;

pub(crate) enum Content {
    Text(String),
    Image(Image),
    Files(Vec<PathBuf>),
    Unsupported,
}

pub(crate) struct Image {
    pub name: &'static str,
    pub bytes: Vec<u8>,
}

struct X11FileReader {
    conn: x11rb::rust_connection::RustConnection,
    window: u32,
    clipboard_atom: u32,
    targets_atom: u32,
    uri_list_atom: u32,
    gnome_files_atom: u32,
    prop_atom: u32,
}

impl X11FileReader {
    fn new() -> Option<Self> {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{ConnectionExt, CreateWindowAux, WindowClass};
        let (conn, screen_num) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen_num)?.root;
        let window = conn.generate_id().ok()?;
        conn.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new(),
        )
        .ok()?;
        let clipboard_atom = conn.intern_atom(false, b"CLIPBOARD").ok()?.reply().ok()?.atom;
        let targets_atom = conn.intern_atom(false, b"TARGETS").ok()?.reply().ok()?.atom;
        let uri_list_atom = conn
            .intern_atom(false, b"text/uri-list")
            .ok()?
            .reply()
            .ok()?
            .atom;
        let gnome_files_atom = conn
            .intern_atom(false, b"x-special/gnome-copied-files")
            .ok()?
            .reply()
            .ok()?
            .atom;
        let prop_atom = conn
            .intern_atom(false, b"MICLAW_CLIP_PROP")
            .ok()?
            .reply()
            .ok()?
            .atom;
        let _ = conn.flush();
        Some(Self {
            conn,
            window,
            clipboard_atom,
            targets_atom,
            uri_list_atom,
            gnome_files_atom,
            prop_atom,
        })
    }

    fn request_selection(&self, target: u32) -> Option<(u32, Vec<u8>)> {
        use x11rb::connection::Connection;
        use x11rb::protocol::Event;
        use x11rb::protocol::xproto::ConnectionExt;

        let owner = self
            .conn
            .get_selection_owner(self.clipboard_atom)
            .ok()?
            .reply()
            .ok()?
            .owner;
        if owner == x11rb::NONE || owner == self.window {
            return None;
        }
        let _ = self
            .conn
            .delete_property(self.window, self.prop_atom);
        self.conn
            .convert_selection(
                self.window,
                self.clipboard_atom,
                target,
                self.prop_atom,
                x11rb::CURRENT_TIME,
            )
            .ok()?;
        let _ = self.conn.flush();

        let deadline = Instant::now() + Duration::from_millis(80);
        while Instant::now() < deadline {
            while let Ok(Some(ev)) = self.conn.poll_for_event() {
                if let Event::SelectionNotify(sn) = ev {
                    if sn.property == x11rb::NONE {
                        return None;
                    }
                    let reply = self
                        .conn
                        .get_property(true, self.window, self.prop_atom, x11rb::protocol::xproto::AtomEnum::ANY, 0, 262_144)
                        .ok()?
                        .reply()
                        .ok()?;
                    return Some((reply.type_, reply.value));
                }
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        None
    }

    fn read_copied_files(&self) -> Option<Vec<PathBuf>> {
        let (_, targets_raw) = self.request_selection(self.targets_atom)?;
        let mut has_uri_list = false;
        let mut has_gnome = false;
        for chunk in targets_raw.chunks_exact(4) {
            let atom = u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            if atom == self.uri_list_atom {
                has_uri_list = true;
            } else if atom == self.gnome_files_atom {
                has_gnome = true;
            }
        }
        if !has_uri_list && !has_gnome {
            return None;
        }
        let raw = if has_gnome {
            self.request_selection(self.gnome_files_atom)
                .or_else(|| self.request_selection(self.uri_list_atom))
        } else {
            self.request_selection(self.uri_list_atom)
        }?;
        let text = std::str::from_utf8(&raw.1).ok()?;
        let paths = parse_file_uri_list(text);
        if paths.is_empty() {
            None
        } else {
            Some(paths)
        }
    }
}

pub(crate) fn parse_file_uri_list(raw: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed == "copy"
            || trimmed == "cut"
        {
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("file://") else {
            continue;
        };
        let path_part = rest.strip_prefix("localhost").unwrap_or(rest);
        if !path_part.starts_with('/') {
            continue;
        }
        let Some(decoded) = percent_decode(path_part) else {
            continue;
        };
        let p = PathBuf::from(decoded);
        if p.is_file() {
            paths.push(p);
        }
    }
    paths
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let h1 = *bytes.get(i + 1)?;
            let h2 = *bytes.get(i + 2)?;
            let hex = [h1, h2];
            let s = std::str::from_utf8(&hex).ok()?;
            let val = u8::from_str_radix(s, 16).ok()?;
            out.push(val);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

struct ClipboardState {
    wayland: Option<crate::wayland_clipboard::WaylandClipboard>,
    wayland_unsupported: bool,
    backend: Option<arboard::Clipboard>,
    x11_files: Option<X11FileReader>,
    change_seq: u64,
    last_digest: Option<[u8; 32]>,
}

static ENABLED: AtomicBool = AtomicBool::new(true);
static CLIPBOARD: OnceLock<Mutex<ClipboardState>> = OnceLock::new();

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Release);
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

fn state_lock() -> &'static Mutex<ClipboardState> {
    CLIPBOARD.get_or_init(|| {
        Mutex::new(ClipboardState {
            wayland: None,
            wayland_unsupported: false,
            backend: None,
            x11_files: None,
            change_seq: 0,
            last_digest: None,
        })
    })
}

fn ensure_wayland(state: &mut ClipboardState) -> bool {
    if state.wayland.as_ref().is_some_and(|w| !w.is_alive()) {
        eprintln!("[Continuity] Wayland clipboard connection closed; reconnecting");
        state.wayland = None;
    }
    if state.wayland.is_none() && !state.wayland_unsupported {
        match crate::wayland_clipboard::WaylandClipboard::connect_env() {
            crate::wayland_clipboard::ConnectOutcome::Connected(wl) => {
                eprintln!("[Continuity] Using native Wayland data-control clipboard backend");
                state.wayland = Some(wl);
            }
            crate::wayland_clipboard::ConnectOutcome::Unsupported => {
                eprintln!(
                    "[Continuity] Wayland data-control unavailable on this compositor; falling back to X11 clipboard"
                );
                state.wayland_unsupported = true;
            }
            crate::wayland_clipboard::ConnectOutcome::Unavailable => {}
        }
    }
    state.wayland.is_some()
}

fn cached_to_content(content: crate::wayland_clipboard::CachedContent) -> Content {
    match content {
        crate::wayland_clipboard::CachedContent::Files(paths) => Content::Files(paths),
        crate::wayland_clipboard::CachedContent::Text(text) => Content::Text(text),
        crate::wayland_clipboard::CachedContent::Image { name, bytes } => Content::Image(Image {
            name,
            bytes: bytes.to_vec(),
        }),
        crate::wayland_clipboard::CachedContent::Unsupported => Content::Unsupported,
    }
}

pub(crate) fn hash_bytes(kind: u8, bytes: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update([kind]);
    h.update(bytes);
    h.finalize().into()
}

pub(crate) fn change_count() -> u64 {
    state_lock().lock().map(|g| g.change_seq).unwrap_or(0)
}

pub(crate) enum ReadPoll {
    /// Current clipboard state is not yet resolved (disabled, lock busy, no backend,
    /// or Wayland selection read still in flight). Preserve `initial_clipboard`.
    Pending,
    /// Current clipboard baseline was observed with no outgoing change (includes
    /// initial baseline seeding and empty/unsupported selection). Carries `change_seq`.
    Unchanged(u64),
    /// New outgoing clipboard content after initialization.
    Updated(u64, Content),
}

fn poll_wayland_snapshot(
    state: &mut ClipboardState,
    poll: crate::wayland_clipboard::SnapshotPoll,
    last_count: u64,
    initial: bool,
) -> ReadPoll {
    match poll {
        crate::wayland_clipboard::SnapshotPoll::Pending => ReadPoll::Pending,
        crate::wayland_clipboard::SnapshotPoll::Ready(None) => {
            state.last_digest = None;
            ReadPoll::Unchanged(state.change_seq)
        }
        crate::wayland_clipboard::SnapshotPoll::Ready(Some(item)) => {
            if state.last_digest == Some(item.digest) {
                if state.change_seq != last_count && !initial {
                    return ReadPoll::Updated(state.change_seq, cached_to_content(item.content));
                }
                return ReadPoll::Unchanged(state.change_seq);
            }
            state.last_digest = Some(item.digest);
            if initial {
                return ReadPoll::Unchanged(state.change_seq);
            }
            if !matches!(
                item.content,
                crate::wayland_clipboard::CachedContent::Unsupported
            ) {
                state.change_seq = state.change_seq.wrapping_add(1);
            }
            ReadPoll::Updated(state.change_seq, cached_to_content(item.content))
        }
    }
}

/// Poll the desktop clipboard and return updated content when changed.
pub(crate) fn read_update(last_count: u64, initial: bool) -> ReadPoll {
    if !is_enabled() {
        return ReadPoll::Pending;
    }
    let Ok(mut guard) = state_lock().lock() else {
        return ReadPoll::Pending;
    };

    if ensure_wayland(&mut guard) {
        let poll = guard
            .wayland
            .as_ref()
            .expect("ensure_wayland returned true")
            .poll_snapshot();
        return poll_wayland_snapshot(&mut guard, poll, last_count, initial);
    }

    if guard.x11_files.is_none() {
        guard.x11_files = X11FileReader::new();
    }
    if let Some(paths) = guard.x11_files.as_ref().and_then(X11FileReader::read_copied_files) {
        let joined = paths
            .iter()
            .filter_map(|p| p.to_str())
            .collect::<Vec<_>>()
            .join("\n");
        let digest = hash_bytes(3, joined.as_bytes());
        if guard.last_digest == Some(digest) {
            return ReadPoll::Unchanged(guard.change_seq);
        }
        guard.last_digest = Some(digest);
        if initial {
            return ReadPoll::Unchanged(guard.change_seq);
        }
        guard.change_seq = guard.change_seq.wrapping_add(1);
        return ReadPoll::Updated(guard.change_seq, Content::Files(paths));
    }

    if guard.backend.is_none() {
        guard.backend = arboard::Clipboard::new().ok();
    }
    let Some(cb) = guard.backend.as_mut() else {
        return ReadPoll::Pending;
    };

    if let Ok(text) = cb.get_text() {
        if !text.is_empty() {
            let digest = hash_bytes(1, text.as_bytes());
            if guard.last_digest == Some(digest) {
                if guard.change_seq != last_count && !initial {
                    return ReadPoll::Updated(guard.change_seq, Content::Text(text));
                }
                return ReadPoll::Unchanged(guard.change_seq);
            }
            guard.last_digest = Some(digest);
            if initial {
                return ReadPoll::Unchanged(guard.change_seq);
            }
            guard.change_seq = guard.change_seq.wrapping_add(1);
            return ReadPoll::Updated(guard.change_seq, Content::Text(text));
        }
    }

    if let Ok(img) = cb.get_image() {
        let mut raw_key = Vec::with_capacity(16 + img.bytes.len().min(65536));
        raw_key.extend_from_slice(&(img.width as u64).to_le_bytes());
        raw_key.extend_from_slice(&(img.height as u64).to_le_bytes());
        let sample = img.bytes.as_ref();
        raw_key.extend_from_slice(&sample[..sample.len().min(65536)]);
        let digest = hash_bytes(2, &raw_key);
        if guard.last_digest == Some(digest) {
            return ReadPoll::Unchanged(guard.change_seq);
        }
        guard.last_digest = Some(digest);
        if initial {
            return ReadPoll::Unchanged(guard.change_seq);
        }
        if let Ok(png_bytes) = encode_rgba_png(img.width, img.height, &img.bytes) {
            if !png_bytes.is_empty() && png_bytes.len() <= MAX_IMAGE_BYTES {
                guard.change_seq = guard.change_seq.wrapping_add(1);
                return ReadPoll::Updated(
                    guard.change_seq,
                    Content::Image(Image {
                        name: "Clipboard.png",
                        bytes: png_bytes,
                    }),
                );
            }
        }
        return ReadPoll::Updated(guard.change_seq, Content::Unsupported);
    }

    guard.last_digest = None;
    ReadPoll::Unchanged(guard.change_seq)
}

/// Write UTF-8 text received from an authenticated phone into the Linux clipboard.
pub(crate) fn write(text: &str) -> anyhow::Result<u64> {
    if !is_enabled() {
        return Ok(change_count());
    }
    let mut guard = state_lock()
        .lock()
        .map_err(|_| anyhow::anyhow!("Clipboard mutex poisoned"))?;

    if ensure_wayland(&mut guard) {
        let res = guard
            .wayland
            .as_ref()
            .expect("ensure_wayland returned true")
            .write_text(text);
        match res {
            Ok(()) => {
                guard.last_digest = Some(hash_bytes(1, text.as_bytes()));
                guard.change_seq = guard.change_seq.wrapping_add(1);
                return Ok(guard.change_seq);
            }
            Err(err) => {
                eprintln!("[Continuity] Wayland clipboard write failed ({err:#}); falling back to X11");
                guard.wayland = None;
            }
        }
    }

    if guard.backend.is_none() {
        guard.backend = Some(arboard::Clipboard::new()?);
    }
    let cb = guard
        .backend
        .as_mut()
        .ok_or_else(|| anyhow::anyhow!("Clipboard unavailable"))?;
    cb.set_text(text.to_owned())?;
    guard.last_digest = Some(hash_bytes(1, text.as_bytes()));
    guard.change_seq = guard.change_seq.wrapping_add(1);
    Ok(guard.change_seq)
}

fn encode_rgba_png(width: usize, height: usize, rgba: &[u8]) -> anyhow::Result<Vec<u8>> {
    let w = u32::try_from(width)?;
    let h = u32::try_from(height)?;
    anyhow::ensure!(w > 0 && h > 0, "Empty clipboard image");
    let expected = width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| anyhow::anyhow!("Image dimension overflow"))?;
    anyhow::ensure!(rgba.len() == expected, "Unexpected RGBA buffer size");
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(rgba)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_rgba_png() {
        let rgba = [255, 0, 0, 255, 0, 255, 0, 255];
        let bytes = encode_rgba_png(2, 1, &rgba).unwrap();
        assert!(bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
    }

    #[test]
    fn parses_gnome_and_uri_list_files() {
        let tmp = std::env::temp_dir().join("clip-uri-test.txt");
        std::fs::write(&tmp, b"ok").unwrap();
        let uri = format!("copy\nfile://{}\n# comment\nhttp://ignore.me/a\n", tmp.display());
        let parsed = parse_file_uri_list(&uri);
        assert_eq!(parsed, vec![tmp.clone()]);
        std::fs::remove_file(tmp).ok();
        assert_eq!(percent_decode("/tmp/hello%20%E4%B8%AD%E6%96%87").as_deref(), Some("/tmp/hello 中文"));
    }

    fn fresh_state() -> ClipboardState {
        ClipboardState {
            wayland: None,
            wayland_unsupported: false,
            backend: None,
            x11_files: None,
            change_seq: 0,
            last_digest: None,
        }
    }

    fn cached_text(text: &str) -> crate::wayland_clipboard::CachedItem {
        crate::wayland_clipboard::CachedItem {
            digest: hash_bytes(1, text.as_bytes()),
            content: crate::wayland_clipboard::CachedContent::Text(text.to_owned()),
        }
    }

    #[test]
    fn wayland_initial_pending_does_not_leak_slow_preexisting_selection() {
        let mut st = fresh_state();
        let preexisting = cached_text("old secret");
        let new_item = cached_text("fresh copy");

        assert!(matches!(
            poll_wayland_snapshot(
                &mut st,
                crate::wayland_clipboard::SnapshotPoll::Pending,
                0,
                true,
            ),
            ReadPoll::Pending
        ));

        assert!(matches!(
            poll_wayland_snapshot(
                &mut st,
                crate::wayland_clipboard::SnapshotPoll::Ready(Some(preexisting.clone())),
                0,
                true,
            ),
            ReadPoll::Unchanged(0)
        ));

        assert!(matches!(
            poll_wayland_snapshot(
                &mut st,
                crate::wayland_clipboard::SnapshotPoll::Ready(Some(preexisting)),
                0,
                false,
            ),
            ReadPoll::Unchanged(0)
        ));

        match poll_wayland_snapshot(
            &mut st,
            crate::wayland_clipboard::SnapshotPoll::Ready(Some(new_item)),
            0,
            false,
        ) {
            ReadPoll::Updated(1, Content::Text(t)) => assert_eq!(t, "fresh copy"),
            _ => panic!("expected Updated(1, Text(\"fresh copy\"))"),
        }
    }

    #[test]
    fn wayland_initial_empty_selection_clears_initial_and_sends_first_copy() {
        let mut st = fresh_state();
        let first_copy = cached_text("first copy");

        assert!(matches!(
            poll_wayland_snapshot(
                &mut st,
                crate::wayland_clipboard::SnapshotPoll::Ready(None),
                0,
                true,
            ),
            ReadPoll::Unchanged(0)
        ));

        match poll_wayland_snapshot(
            &mut st,
            crate::wayland_clipboard::SnapshotPoll::Ready(Some(first_copy)),
            0,
            false,
        ) {
            ReadPoll::Updated(1, Content::Text(t)) => assert_eq!(t, "first copy"),
            _ => panic!("expected Updated(1, Text(\"first copy\"))"),
        }
    }
}
