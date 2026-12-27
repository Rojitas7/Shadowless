//! Shared game catalog and Discord Rich Presence over local IPC (same application id,
//! framing, and texts as the Linux client's `DiscordPresence`). Presence is shown only while a
//! known game is focused and capture is active; otherwise the activity is cleared.
//! Off by default in the dev build; toggled by the `presence` setting.

#[cfg(windows)]
use crate::ipc::windows::{open_client, PipeStream};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const APPLICATION_ID: &str = "1571906955054948393";
const MAX_PAYLOAD: usize = 64 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(10);
const RECONNECT_BACKOFF: Duration = Duration::from_secs(10);
/// Periodic active-capture heartbeat so Discord gateway reconnects or idle IPC timeouts
/// never leave Rich Presence cleared after ~15 minutes of continuous play.
const REFRESH_INTERVAL: Duration = Duration::from_secs(60);
const LARGE_IMAGE: &str = "https://raw.githubusercontent.com/Zefth051/Shadowless/main/apps/shadowless-app/assets/shadowless-256.png";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceState {
    Idle,
    InstantClip,
    Recording,
    Paused,
}

impl PresenceState {
    fn text(self) -> &'static str {
        match self {
            Self::InstantClip => "Clipping",
            Self::Recording => "Recording",
            Self::Paused => "Recording paused",
            Self::Idle => "Idle",
        }
    }
}

/// Executable name (lower case) -> game display name, from the shared `GameCatalog.json`
/// (`{"games":[{"n":name,"e":[exe,...]}]}`). Ambiguous executables are dropped.
#[derive(Debug, Default, Clone)]
pub struct Catalog {
    by_exe: HashMap<String, String>,
}

impl Catalog {
    pub fn from_json(text: &str) -> Self {
        let mut by_exe: HashMap<String, Option<String>> = HashMap::new();
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else { return Self::default() };
        for game in value["games"].as_array().into_iter().flatten() {
            let Some(name) = game["n"].as_str() else { continue };
            for exe in game["e"].as_array().into_iter().flatten().filter_map(|e| e.as_str()) {
                let exe = exe.to_ascii_lowercase();
                match by_exe.get(&exe) {
                    None => {
                        by_exe.insert(exe, Some(name.to_owned()));
                    }
                    Some(Some(existing)) if existing != name => {
                        by_exe.insert(exe, None); // ambiguous: never guess
                    }
                    _ => {}
                }
            }
        }
        Self { by_exe: by_exe.into_iter().filter_map(|(k, v)| v.map(|v| (k, v))).collect() }
    }

    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path).map(|t| Self::from_json(&t)).unwrap_or_default()
    }

    /// Candidates are process names such as `eldenring.exe` or `elden ring` (Wine/Proton
    /// and native); a `.exe` suffix is tried for names without one.
    pub fn identify<'a>(&self, candidates: impl IntoIterator<Item = &'a str>) -> Option<&str> {
        for candidate in candidates {
            let base = candidate.rsplit(['/', '\\']).next().unwrap_or(candidate).to_ascii_lowercase();
            for key in [base.clone(), format!("{base}.exe")] {
                if let Some(name) = self.by_exe.get(&key) {
                    return Some(name);
                }
            }
        }
        None
    }
}

/// Focused game on Hyprland (`hyprctl activewindow -j`), matched through the catalog.
#[cfg(unix)]
pub fn hyprland_game(catalog: &Catalog) -> Option<String> {
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let out = std::process::Command::new("hyprctl").args(["activewindow", "-j"]).output().ok()?;
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let pid = value["pid"].as_u64()?;
    let mut names = Vec::new();
    if let Ok(exe) = std::fs::read_link(format!("/proc/{pid}/exe")) {
        names.push(exe.to_string_lossy().into_owned());
    }
    if let Ok(cmdline) = std::fs::read(format!("/proc/{pid}/cmdline")) {
        // Wine/Proton: the game executable is an argument of the loader.
        names.extend(cmdline.split(|b| *b == 0).filter_map(|a| std::str::from_utf8(a).ok()).map(str::to_owned));
    }
    catalog.identify(names.iter().map(String::as_str)).map(str::to_owned)
}

pub fn frame(opcode: u32, payload: &[u8]) -> Option<Vec<u8>> {
    if payload.len() > MAX_PAYLOAD {
        return None;
    }
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&opcode.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    Some(out)
}

fn read_frame(stream: &mut impl Read) -> io::Result<(u32, Vec<u8>)> {
    let mut header = [0u8; 8];
    stream.read_exact(&mut header)?;
    let opcode = u32::from_le_bytes(header[..4].try_into().unwrap());
    let len = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
    if len > MAX_PAYLOAD || opcode > 4 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "bad Discord frame"));
    }
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload)?;
    Ok((opcode, payload))
}

pub fn activity_command(nonce: &str, pid: u32, state: PresenceState, game: Option<&str>) -> String {
    let activity = match state {
        PresenceState::Idle => serde_json::Value::Null,
        state => {
            let details = match game.map(|g| g.split_whitespace().collect::<Vec<_>>().join(" ")) {
                Some(g) if !g.is_empty() => {
                    let g: String = g.chars().take(100).collect();
                    format!("{} \"{g}\"", state.text())
                }
                _ => state.text().to_owned(),
            };
            serde_json::json!({
                "details": details,
                "assets": { "large_image": LARGE_IMAGE, "large_text": "Shadowless" },
            })
        }
    };
    serde_json::json!({"cmd": "SET_ACTIVITY", "nonce": nonce, "args": {"pid": pid, "activity": activity}}).to_string()
}

#[cfg(unix)]
fn socket_paths() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(over) = std::env::var_os("SHADOWLESS_DISCORD_IPC_DIR") {
        dirs.push(over.into()); // tests and unusual installs
    } else {
        for name in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
            if let Some(p) = std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute()) {
                dirs.push(p);
            }
        }
        dirs.push("/tmp".into());
        if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute()) {
            dirs.push(rt.join("app/com.discordapp.Discord"));
            dirs.push(rt.join("app/com.discordapp.DiscordCanary"));
            dirs.push(rt.join("snap.discord"));
        }
        dirs.dedup();
    }
    dirs.iter().flat_map(|d| (0..10).map(move |i| d.join(format!("discord-ipc-{i}")))).collect()
}

#[cfg(unix)]
type DiscordStream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type DiscordStream = PipeStream;

#[cfg(unix)]
fn open_discord_stream() -> io::Result<DiscordStream> {
    let mut last_err = io::Error::new(io::ErrorKind::NotFound, "Discord is not running");
    for path in socket_paths() {
        if !path.exists() {
            continue;
        }
        match DiscordStream::connect(&path) {
            Ok(stream) => {
                stream.set_read_timeout(Some(IO_TIMEOUT))?;
                stream.set_write_timeout(Some(IO_TIMEOUT))?;
                return Ok(stream);
            }
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

#[cfg(windows)]
fn open_discord_stream() -> io::Result<DiscordStream> {
    use windows_sys::Win32::Storage::FileSystem::{FILE_READ_DATA, FILE_WRITE_DATA, SYNCHRONIZE};

    for index in 0..10 {
        let name: Vec<_> = format!(r"\\.\pipe\discord-ipc-{index}")
            .encode_utf16()
            .chain([0])
            .collect();
        if let Ok(handle) = open_client(&name, FILE_READ_DATA | FILE_WRITE_DATA | SYNCHRONIZE) {
            let mut stream = PipeStream::new(handle);
            stream.set_deadline(Instant::now() + IO_TIMEOUT);
            return Ok(stream);
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, "No Discord IPC pipe is available"))
}

struct Connection {
    stream: DiscordStream,
}

impl Connection {
    fn open() -> io::Result<Self> {
        let mut stream = open_discord_stream()?;
        let hello = serde_json::json!({"v": 1, "client_id": APPLICATION_ID}).to_string();
        stream.write_all(&frame(0, hello.as_bytes()).unwrap())?;
        loop {
            let (opcode, payload) = read_frame(&mut stream)?;
            match opcode {
                3 => stream.write_all(&frame(4, &payload).ok_or_else(|| io::Error::other("oversized ping"))?)?,
                1 => {
                    let v: serde_json::Value = serde_json::from_slice(&payload).map_err(io::Error::other)?;
                    if v["cmd"] == "DISPATCH" && v["evt"] == "READY" {
                        return Ok(Self { stream });
                    }
                    if v["evt"] == "ERROR" {
                        return Err(io::Error::other("Discord rejected the handshake"));
                    }
                }
                _ => return Err(io::Error::other("Discord closed the connection")),
            }
        }
    }

    fn set_activity(&mut self, state: PresenceState, game: Option<&str>) -> io::Result<()> {
        #[cfg(windows)]
        self.stream.set_deadline(Instant::now() + IO_TIMEOUT);
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let nonce = format!("sl-{}", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let body = activity_command(&nonce, std::process::id(), state, game);
        self.stream.write_all(&frame(1, body.as_bytes()).ok_or_else(|| io::Error::other("oversized activity"))?)?;
        loop {
            let (opcode, payload) = read_frame(&mut self.stream)?;
            match opcode {
                3 => self.stream.write_all(&frame(4, &payload).ok_or_else(|| io::Error::other("oversized ping"))?)?,
                1 => {
                    let v: serde_json::Value = serde_json::from_slice(&payload).map_err(io::Error::other)?;
                    if v["evt"] == "ERROR" {
                        return Err(io::Error::other("Discord rejected the activity"));
                    }
                    if v["cmd"] == "SET_ACTIVITY" && v["nonce"] == nonce.as_str() {
                        return Ok(());
                    }
                }
                _ => return Err(io::Error::other("Discord closed the connection")),
            }
        }
    }
}

struct Shared {
    inner: Mutex<Inner>,
    wake: Condvar,
}

struct Inner {
    enabled: bool,
    state: PresenceState,
    stop: bool,
}

pub struct Presence {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl Presence {
    /// `detect` returns the focused game's name; it runs on the worker thread every `poll`.
    pub fn start(detect: impl Fn() -> Option<String> + Send + 'static, poll: Duration) -> Self {
        Self::start_with_refresh(detect, poll, REFRESH_INTERVAL)
    }

    fn start_with_refresh(
        detect: impl Fn() -> Option<String> + Send + 'static,
        poll: Duration,
        refresh: Duration,
    ) -> Self {
        let shared = Arc::new(Shared { inner: Mutex::new(Inner { enabled: false, state: PresenceState::Idle, stop: false }), wake: Condvar::new() });
        let worker = {
            let shared = shared.clone();
            thread::Builder::new().name("shadowless-presence".into()).spawn(move || run(&shared, &detect, poll, refresh)).ok()
        };
        Self { shared, worker }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.shared.inner.lock().unwrap().enabled = enabled;
        self.shared.wake.notify_all();
    }

    pub fn set_state(&self, state: PresenceState) {
        self.shared.inner.lock().unwrap().state = state;
        self.shared.wake.notify_all();
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        self.shared.inner.lock().unwrap().stop = true;
        self.shared.wake.notify_all();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn run(shared: &Shared, detect: &dyn Fn() -> Option<String>, poll: Duration, refresh: Duration) {
    let mut connection: Option<Connection> = None;
    let mut sent: Option<(PresenceState, Option<String>)> = None;
    let mut last_sent: Option<Instant> = None;
    let mut next_connect = Instant::now();
    let mut next_detect = Instant::now();
    let mut game: Option<String> = None;
    loop {
        let (enabled, state, stop) = {
            let g = shared.inner.lock().unwrap();
            let (g, _) = shared.wake.wait_timeout(g, Duration::from_millis(500).min(poll)).unwrap();
            (g.enabled, g.state, g.stop)
        };
        if stop {
            if let Some(c) = connection.as_mut() {
                let _ = c.set_activity(PresenceState::Idle, None); // clear on exit
            }
            return;
        }
        if Instant::now() >= next_detect {
            game = if enabled { detect() } else { None };
            next_detect = Instant::now() + poll;
        }
        let wanted = if enabled && state != PresenceState::Idle { (state, game.clone()) } else { (PresenceState::Idle, None) };
        let refresh_due = wanted.0 != PresenceState::Idle
            && last_sent.is_some_and(|t| t.elapsed() >= refresh);
        if (!refresh_due && sent.as_ref() == Some(&wanted))
            || (sent.is_none() && wanted.0 == PresenceState::Idle)
        {
            continue;
        }
        if connection.is_none() {
            if Instant::now() < next_connect {
                continue;
            }
            match Connection::open() {
                Ok(c) => connection = Some(c),
                Err(_) => {
                    next_connect = Instant::now() + RECONNECT_BACKOFF;
                    continue;
                }
            }
        }
        let result = connection.as_mut().unwrap().set_activity(wanted.0, wanted.1.as_deref());
        match result {
            Ok(()) => {
                sent = Some(wanted);
                last_sent = Some(Instant::now());
            }
            Err(_) => {
                // Existing IPC socket may have been dropped by Discord after a long idle stretch
                // or client restart: try one immediate reconnect before backing off.
                connection = None;
                sent = None;
                last_sent = None;
                if let Ok(mut fresh) = Connection::open() {
                    if fresh.set_activity(wanted.0, wanted.1.as_deref()).is_ok() {
                        connection = Some(fresh);
                        sent = Some(wanted);
                        last_sent = Some(Instant::now());
                        continue;
                    }
                }
                next_connect = Instant::now() + RECONNECT_BACKOFF;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::net::UnixListener;
    #[cfg(unix)]
    static DISCORD_IPC_ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn frame_encodes_a_little_endian_header_and_raw_payload() {
        let encoded = frame(1, b"{}\0").unwrap();
        assert_eq!(encoded, b"\x01\x00\x00\x00\x03\x00\x00\x00{}\0");
        assert_eq!(read_frame(&mut encoded.as_slice()).unwrap(), (1, b"{}\0".to_vec()));
    }

    #[test]
    fn catalog_matches_exe_and_drops_ambiguous() {
        let c = Catalog::from_json(r#"{"games":[{"n":"Elden Ring","e":["eldenring.exe"]},{"n":"A","e":["x.exe"]},{"n":"B","e":["x.exe"]}]}"#);
        assert_eq!(c.identify(["/games/steam/Z:\\games\\EldenRing.exe"]), Some("Elden Ring"));
        assert_eq!(c.identify(["eldenring"]), Some("Elden Ring"));
        assert_eq!(c.identify(["x.exe"]), None);
        assert_eq!(c.identify(["firefox"]), None);
    }

    #[test]
    fn catalog_matches_windows_paths_in_candidate_order() {
        let catalog = Catalog::from_json(
            r#"{"games":[{"n":"First","e":["first.exe"]},{"n":"Second","e":["SECOND.EXE"]}]}"#,
        );
        assert_eq!(
            catalog.identify([
                r"C:\Games\unknown.exe",
                r"\\?\C:\Games\Second\second.ExE",
                "first.exe",
            ]),
            Some("Second"),
        );
        assert_eq!(catalog.identify([r"C:\Games\first"]), Some("First"));
    }

    #[test]
    fn activity_text_matches_the_existing_client() {
        let v: serde_json::Value = serde_json::from_str(&activity_command("n", 1, PresenceState::InstantClip, Some("Elden  Ring"))).unwrap();
        assert_eq!(v["args"]["activity"]["details"], "Clipping \"Elden Ring\"");
        assert_eq!(v["args"]["activity"]["assets"]["large_image"], LARGE_IMAGE);
        assert!(LARGE_IMAGE.ends_with("/Zefth051/Shadowless/main/apps/shadowless-app/assets/shadowless-256.png"));
        let desktop: serde_json::Value = serde_json::from_str(&activity_command("n", 1, PresenceState::Recording, None)).unwrap();
        assert_eq!(desktop["args"]["activity"]["details"], "Recording");
        let v: serde_json::Value = serde_json::from_str(&activity_command("n", 1, PresenceState::Idle, Some("G"))).unwrap();
        assert!(v["args"]["activity"].is_null());
        assert!(frame(1, &vec![0; MAX_PAYLOAD + 1]).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn talks_to_a_fake_discord() {
        let _guard = DISCORD_IPC_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("sl-disc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let listener = UnixListener::bind(dir.join("discord-ipc-0")).unwrap();
        std::env::set_var("SHADOWLESS_DISCORD_IPC_DIR", &dir);
        let (tx, rx) = std::sync::mpsc::channel();
        let server = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let (op, hello) = read_frame(&mut s).unwrap();
            assert_eq!(op, 0);
            tx.send(String::from_utf8(hello).unwrap()).unwrap();
            let ready = br#"{"cmd":"DISPATCH","evt":"READY","data":{}}"#;
            s.write_all(&frame(1, ready).unwrap()).unwrap();
            s.write_all(&frame(3, b"{}").unwrap()).unwrap(); // ping before the first activity
            let mut seen = 0;
            while seen < 2 {
                let (op, body) = read_frame(&mut s).unwrap();
                if op == 4 { continue; }
                seen += 1;
                let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
                tx.send(v["args"]["activity"].to_string()).unwrap();
                let reply = serde_json::json!({"cmd":"SET_ACTIVITY","nonce":v["nonce"]}).to_string();
                s.write_all(&frame(1, reply.as_bytes()).unwrap()).unwrap();
            }
        });
        let presence = Presence::start(|| Some("Elden Ring".into()), Duration::from_millis(50));
        presence.set_enabled(true);
        presence.set_state(PresenceState::Recording);
        let hello = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(hello.contains(APPLICATION_ID));
        let activity = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(activity.contains("Recording \\\"Elden Ring\\\""), "{activity}");
        presence.set_state(PresenceState::Idle);
        let cleared = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(cleared, "null");
        drop(presence);
        server.join().unwrap();
        std::env::remove_var("SHADOWLESS_DISCORD_IPC_DIR");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn reestablishes_and_resends_activity_after_server_drops_connection_while_game_unchanged() {
        let _guard = DISCORD_IPC_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("sl-disc-reconn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let listener = UnixListener::bind(dir.join("discord-ipc-0")).unwrap();
        std::env::set_var("SHADOWLESS_DISCORD_IPC_DIR", &dir);
        let (tx, rx) = std::sync::mpsc::channel();
        let server = thread::spawn(move || {
            // Session 1: accept, handshake, receive initial Minecraft activity, then drop socket!
            {
                let (mut s, _) = listener.accept().unwrap();
                let (op, _) = read_frame(&mut s).unwrap();
                assert_eq!(op, 0);
                s.write_all(&frame(1, br#"{"cmd":"DISPATCH","evt":"READY","data":{}}"#).unwrap()).unwrap();
                let (_, body) = read_frame(&mut s).unwrap();
                let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
                tx.send(("conn1", v["args"]["activity"].to_string())).unwrap();
                let reply = serde_json::json!({"cmd":"SET_ACTIVITY","nonce":v["nonce"]}).to_string();
                s.write_all(&frame(1, reply.as_bytes()).unwrap()).unwrap();
                // Simulate Discord dropping the idle IPC socket after ~15 minutes.
            }
            // Session 2: Presence must notice on refresh, reconnect, and re-send Minecraft activity!
            {
                let (mut s, _) = listener.accept().unwrap();
                let (op, _) = read_frame(&mut s).unwrap();
                assert_eq!(op, 0);
                s.write_all(&frame(1, br#"{"cmd":"DISPATCH","evt":"READY","data":{}}"#).unwrap()).unwrap();
                let (_, body) = read_frame(&mut s).unwrap();
                let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
                tx.send(("conn2", v["args"]["activity"].to_string())).unwrap();
                let reply = serde_json::json!({"cmd":"SET_ACTIVITY","nonce":v["nonce"]}).to_string();
                s.write_all(&frame(1, reply.as_bytes()).unwrap()).unwrap();
            }
        });
        let presence = Presence::start_with_refresh(
            || Some("Minecraft".into()),
            Duration::from_millis(30),
            Duration::from_millis(120),
        );
        presence.set_enabled(true);
        presence.set_state(PresenceState::InstantClip);
        let (c1, act1) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(c1, "conn1");
        assert!(act1.contains("Clipping \\\"Minecraft\\\""), "{act1}");
        // Game and state never change; heartbeat must detect dropped conn1 and restore on conn2.
        let (c2, act2) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(c2, "conn2");
        assert!(act2.contains("Clipping \\\"Minecraft\\\""), "{act2}");
        drop(presence);
        server.join().unwrap();
        std::env::remove_var("SHADOWLESS_DISCORD_IPC_DIR");
        let _ = std::fs::remove_dir_all(dir);
    }
}
