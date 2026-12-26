//! Active-window adapter trait, Hyprland IPC socket adapter, and platform stubs.
//!
//! No injection, no memory reads, no network. Hyprland uses the local Unix
//! sockets under `$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE/`.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Snapshot of the currently focused window reported by a compositor or OS.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveWindowInfo {
    pub pid: Option<u32>,
    pub address: Option<String>,
    pub class: Option<String>,
    /// Local-only disambiguation hint; never uploaded.
    pub title: Option<String>,
}

/// Events emitted by a compositor active-window stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HyprlandEvent {
    /// `activewindowv2>><address>`
    ActiveWindowV2 { address: String },
    /// `activewindow>><class>,<title>`
    ActiveWindow { class: String, title: String },
}

/// Platform-agnostic active-window adapter boundary.
pub trait ActiveWindowAdapter {
    fn adapter_name(&self) -> &'static str;

    /// Query the currently active window (bounded, read-only).
    fn active_window(&self) -> Option<ActiveWindowInfo>;

    /// Suggested bounded fallback polling interval when event streaming is unavailable.
    fn fallback_poll_interval(&self) -> Duration {
        Duration::from_millis(1000)
    }
}

/// Hyprland active-window adapter using `.socket.sock` (command) and `.socket2.sock` (events).
#[derive(Debug, Clone)]
pub struct HyprlandAdapter {
    command_socket: PathBuf,
    event_socket: PathBuf,
    io_timeout: Duration,
    fallback_poll_interval: Duration,
}

impl HyprlandAdapter {
    /// Construct from `$XDG_RUNTIME_DIR` and `$HYPRLAND_INSTANCE_SIGNATURE`.
    pub fn from_env() -> Option<Self> {
        let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")?;
        let sig = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
        if sig.is_empty() {
            return None;
        }
        let base = PathBuf::from(runtime_dir).join("hypr").join(sig);
        Some(Self::from_dir(base))
    }

    /// Construct from an explicit Hyprland runtime directory (useful for tests/fixtures).
    pub fn from_dir(dir: impl AsRef<Path>) -> Self {
        let dir = dir.as_ref();
        Self {
            command_socket: dir.join(".socket.sock"),
            event_socket: dir.join(".socket2.sock"),
            io_timeout: Duration::from_millis(150),
            fallback_poll_interval: Duration::from_millis(1000),
        }
    }

    pub fn command_socket(&self) -> &Path {
        &self.command_socket
    }

    pub fn event_socket(&self) -> &Path {
        &self.event_socket
    }

    /// Parse a single line from Hyprland's `.socket2.sock` event stream.
    pub fn parse_event_line(line: &str) -> Option<HyprlandEvent> {
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        let (event, data) = trimmed.split_once(">>")?;
        match event {
            "activewindowv2" => Some(HyprlandEvent::ActiveWindowV2 {
                address: data.trim().to_owned(),
            }),
            "activewindow" => {
                let (class, title) = data.split_once(',').unwrap_or((data, ""));
                Some(HyprlandEvent::ActiveWindow {
                    class: class.to_owned(),
                    title: title.to_owned(),
                })
            }
            _ => None,
        }
    }

    /// Parse `j/activewindow` JSON payload into `ActiveWindowInfo`.
    pub fn parse_activewindow_json(json: &str) -> Option<ActiveWindowInfo> {
        let trimmed = json.trim();
        if trimmed.is_empty() || trimmed == "{}" {
            return None;
        }
        let pid = extract_json_u32(trimmed, "pid");
        let address = extract_json_string(trimmed, "address");
        let class = extract_json_string(trimmed, "class");
        let title = extract_json_string(trimmed, "title");
        if pid.is_none() && address.is_none() && class.is_none() {
            return None;
        }
        Some(ActiveWindowInfo {
            pid,
            address,
            class,
            title,
        })
    }

    /// Query `.socket.sock` with `j/activewindow` (hyprctl-equivalent).
    #[cfg(unix)]
    pub fn query_active_window(&self) -> Option<ActiveWindowInfo> {
        let raw = self.send_command("j/activewindow")?;
        Self::parse_activewindow_json(&raw)
    }

    #[cfg(not(unix))]
    pub fn query_active_window(&self) -> Option<ActiveWindowInfo> {
        None
    }

    /// Resolve a specific window `address` (from `activewindowv2`) to `ActiveWindowInfo`
    /// by querying `j/activewindow` first and falling back to `j/clients`.
    #[cfg(unix)]
    pub fn resolve_address(&self, address: &str) -> Option<ActiveWindowInfo> {
        let normalized = normalize_hypr_address(address);
        if normalized.is_empty() {
            return None;
        }
        if let Some(info) = self.query_active_window() {
            if info
                .address
                .as_deref()
                .is_some_and(|a| normalize_hypr_address(a) == normalized)
            {
                return Some(info);
            }
        }
        let clients_raw = self.send_command("j/clients")?;
        find_client_by_address(&clients_raw, &normalized)
    }

    #[cfg(not(unix))]
    pub fn resolve_address(&self, _address: &str) -> Option<ActiveWindowInfo> {
        None
    }

    /// Read the next `activewindowv2` event from `.socket2.sock` and resolve its PID.
    ///
    /// Returns `None` if the event socket is unavailable or times out (callers
    /// can then fall back to bounded polling via `active_window()`).
    #[cfg(unix)]
    pub fn next_event_window(&self) -> Option<ActiveWindowInfo> {
        use std::os::unix::net::UnixStream;

        let stream = UnixStream::connect(&self.event_socket).ok()?;
        let _ = stream.set_read_timeout(Some(self.io_timeout));
        let mut reader = BufReader::new(stream);
        let mut line = String::new();

        for _ in 0..32 {
            line.clear();
            let n = reader.read_line(&mut line).ok()?;
            if n == 0 {
                return None;
            }
            if let Some(HyprlandEvent::ActiveWindowV2 { address }) = Self::parse_event_line(&line) {
                if address.is_empty() {
                    return Some(ActiveWindowInfo::default());
                }
                return self.resolve_address(&address);
            }
        }
        None
    }

    #[cfg(not(unix))]
    pub fn next_event_window(&self) -> Option<ActiveWindowInfo> {
        None
    }

    #[cfg(unix)]
    fn send_command(&self, cmd: &str) -> Option<String> {
        use std::os::unix::net::UnixStream;

        let mut stream = UnixStream::connect(&self.command_socket).ok()?;
        let _ = stream.set_read_timeout(Some(self.io_timeout));
        let _ = stream.set_write_timeout(Some(self.io_timeout));
        stream.write_all(cmd.as_bytes()).ok()?;
        let mut buf = Vec::with_capacity(1024);
        stream.take(256 * 1024).read_to_end(&mut buf).ok()?;
        String::from_utf8(buf).ok()
    }
}

impl ActiveWindowAdapter for HyprlandAdapter {
    fn adapter_name(&self) -> &'static str {
        "hyprland"
    }

    fn active_window(&self) -> Option<ActiveWindowInfo> {
        self.query_active_window()
    }

    fn fallback_poll_interval(&self) -> Duration {
        self.fallback_poll_interval
    }
}

/// Unimplemented stub for other Wayland compositors (Sway/GNOME/ext-foreign-toplevel).
#[derive(Debug, Default, Clone)]
pub struct WaylandGenericStub;

impl ActiveWindowAdapter for WaylandGenericStub {
    fn adapter_name(&self) -> &'static str {
        "wayland-unimplemented"
    }

    fn active_window(&self) -> Option<ActiveWindowInfo> {
        None
    }
}

/// Unimplemented stub retained for backwards-compatible tests.
#[derive(Debug, Default, Clone)]
pub struct X11WindowStub;

impl ActiveWindowAdapter for X11WindowStub {
    fn adapter_name(&self) -> &'static str {
        "x11-unimplemented"
    }

    fn active_window(&self) -> Option<ActiveWindowInfo> {
        None
    }
}

/// Unimplemented stub retained for backwards-compatible tests.
#[derive(Debug, Default, Clone)]
pub struct WindowsWindowStub;

impl ActiveWindowAdapter for WindowsWindowStub {
    fn adapter_name(&self) -> &'static str {
        "windows-unimplemented"
    }

    fn active_window(&self) -> Option<ActiveWindowInfo> {
        None
    }
}

/// Read-only Windows foreground-window adapter (`GetForegroundWindow` -> `GetWindowThreadProcessId`
/// -> `GetClassNameW` / `GetWindowTextW`).
#[derive(Debug, Default, Clone)]
pub struct WindowsActiveWindowAdapter;

impl ActiveWindowAdapter for WindowsActiveWindowAdapter {
    fn adapter_name(&self) -> &'static str {
        "windows-win32"
    }

    #[cfg(windows)]
    fn active_window(&self) -> Option<ActiveWindowInfo> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetClassNameW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
        };
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == 0 {
            return None;
        }
        let mut class_buf = [0u16; 256];
        let class_len = unsafe { GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32) };
        let class = (class_len > 0).then(|| String::from_utf16_lossy(&class_buf[..class_len as usize]));

        let mut title_buf = [0u16; 512];
        let title_len = unsafe { GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32) };
        let title = (title_len > 0).then(|| String::from_utf16_lossy(&title_buf[..title_len as usize]));

        Some(ActiveWindowInfo {
            pid: Some(pid),
            address: Some(format!("0x{:x}", hwnd as usize)),
            class,
            title,
        })
    }

    #[cfg(not(windows))]
    fn active_window(&self) -> Option<ActiveWindowInfo> {
        None
    }
}

/// Bounded X11 active-window fallback using `xprop` (`_NET_ACTIVE_WINDOW` -> `_NET_WM_PID`, `WM_CLASS`, `_NET_WM_NAME`).
#[derive(Debug, Default, Clone)]
pub struct X11ActiveWindowAdapter;

impl X11ActiveWindowAdapter {
    pub fn parse_xprop_active_window_id(stdout: &str) -> Option<String> {
        let token = stdout.split('#').nth(1)?.split(',').next()?.trim();
        if token.starts_with("0x") && token != "0x0" {
            Some(token.to_owned())
        } else {
            None
        }
    }

    pub fn parse_xprop_window_details(stdout: &str, address: String) -> Option<ActiveWindowInfo> {
        let mut pid = None;
        let mut class = None;
        let mut title = None;
        for line in stdout.lines() {
            if let Some(rest) = line.strip_prefix("_NET_WM_PID(CARDINAL) = ") {
                pid = rest.trim().parse::<u32>().ok().filter(|&p| p > 0);
            } else if let Some(rest) = line.strip_prefix("WM_CLASS(STRING) = ") {
                class = rest
                    .split(',')
                    .last()
                    .map(|s| s.trim().trim_matches('"').to_owned())
                    .filter(|s| !s.is_empty());
            } else if let Some(rest) = line
                .strip_prefix("_NET_WM_NAME(UTF8_STRING) = ")
                .or_else(|| line.strip_prefix("WM_NAME(STRING) = "))
            {
                let t = rest.trim().trim_matches('"').to_owned();
                if !t.is_empty() {
                    title = Some(t);
                }
            }
        }
        if pid.is_none() && class.is_none() {
            return None;
        }
        Some(ActiveWindowInfo {
            pid,
            address: Some(address),
            class,
            title,
        })
    }
}

impl ActiveWindowAdapter for X11ActiveWindowAdapter {
    fn adapter_name(&self) -> &'static str {
        "x11-xprop"
    }

    #[cfg(target_os = "linux")]
    fn active_window(&self) -> Option<ActiveWindowInfo> {
        use std::process::Command;
        if std::env::var_os("DISPLAY").is_none() {
            return None;
        }
        let root = Command::new("xprop")
            .args(["-root", "_NET_ACTIVE_WINDOW"])
            .output()
            .ok()
            .filter(|o| o.status.success())?;
        let win_id = Self::parse_xprop_active_window_id(&String::from_utf8_lossy(&root.stdout))?;
        let detail = Command::new("xprop")
            .args(["-id", &win_id, "_NET_WM_PID", "WM_CLASS", "_NET_WM_NAME", "WM_NAME"])
            .output()
            .ok()
            .filter(|o| o.status.success())?;
        Self::parse_xprop_window_details(&String::from_utf8_lossy(&detail.stdout), win_id)
    }

    #[cfg(not(target_os = "linux"))]
    fn active_window(&self) -> Option<ActiveWindowInfo> {
        None
    }
}

/// Bounded KDE Plasma Wayland fallback using `kdotool` when installed (degrades safely to `None`).
#[derive(Debug, Default, Clone)]
pub struct KdePlasmaAdapter;

impl ActiveWindowAdapter for KdePlasmaAdapter {
    fn adapter_name(&self) -> &'static str {
        "kde-plasma"
    }

    #[cfg(target_os = "linux")]
    fn active_window(&self) -> Option<ActiveWindowInfo> {
        use std::process::Command;
        use std::sync::atomic::{AtomicBool, Ordering};
        static KDOTOOL_MISSING: AtomicBool = AtomicBool::new(false);
        if KDOTOOL_MISSING.load(Ordering::Relaxed) {
            return None;
        }
        let out = match Command::new("kdotool")
            .args(["getactivewindow", "getwindowpid"])
            .output()
        {
            Ok(o) if o.status.success() => o,
            Ok(_) => return None,
            Err(e) => {
                if e.kind() == std::io::ErrorKind::NotFound {
                    KDOTOOL_MISSING.store(true, Ordering::Relaxed);
                }
                return None;
            }
        };
        let pid = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|&p| p > 0)?;
        Some(ActiveWindowInfo {
            pid: Some(pid),
            address: None,
            class: None,
            title: None,
        })
    }

    #[cfg(not(target_os = "linux"))]
    fn active_window(&self) -> Option<ActiveWindowInfo> {
        None
    }
}

/// Select the best available read-only active-window adapter for the current environment.
pub fn default_active_window_adapter() -> Box<dyn ActiveWindowAdapter + Send + Sync> {
    #[cfg(windows)]
    {
        Box::new(WindowsActiveWindowAdapter)
    }
    #[cfg(not(windows))]
    {
        if let Some(hypr) = HyprlandAdapter::from_env() {
            return Box::new(hypr);
        }
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_ascii_lowercase();
        let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default().to_ascii_lowercase();
        if desktop.contains("kde") && session == "wayland" {
            return Box::new(KdePlasmaAdapter);
        }
        if std::env::var_os("DISPLAY").is_some() {
            return Box::new(X11ActiveWindowAdapter);
        }
        Box::new(WaylandGenericStub)
    }
}

fn normalize_hypr_address(addr: &str) -> String {
    addr.trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X")
        .to_ascii_lowercase()
}

fn find_client_by_address(clients_json: &str, normalized_addr: &str) -> Option<ActiveWindowInfo> {
    // Split top-level objects in `j/clients` array by `"address"` occurrences.
    let mut start = 0;
    while let Some(pos) = clients_json[start..].find("\"address\"") {
        let abs = start + pos;
        let obj_start = clients_json[..abs].rfind('{').unwrap_or(abs);
        let next_obj = clients_json[abs + 9..]
            .find("\"address\"")
            .map(|rel| abs + 9 + rel)
            .unwrap_or(clients_json.len());
        let slice = &clients_json[obj_start..next_obj];
        if let Some(info) = HyprlandAdapter::parse_activewindow_json(slice) {
            if info
                .address
                .as_deref()
                .is_some_and(|a| normalize_hypr_address(a) == normalized_addr)
            {
                return Some(info);
            }
        }
        start = abs + 9;
    }
    None
}

fn extract_json_u32(json: &str, key: &str) -> Option<u32> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)?;
    let rest = &json[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let val = digits.parse::<u32>().ok()?;
    if val == 0 { None } else { Some(val) }
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)?;
    let rest = &json[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for ch in after[1..].chars() {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            return Some(out);
        }
        out.push(ch);
    }
    None
}
