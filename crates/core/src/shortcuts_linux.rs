//! Global shortcuts on Linux: XDG GlobalShortcuts portal session (unprivileged).
//! Hyprland's portal does not assign keys itself, so the triggers are also installed as native
//! `global` binds (checked against `hyprctl -j binds` first, never overwriting a foreign bind).
//! When the portal is missing the status says so and the Core CLI (`req <socket> <command>`)
//! remains the compositor-bind fallback.
use crate::shortcuts::{effective, Slot, Status, Trigger, COUNT, IDS};
use std::collections::HashMap;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::MatchRule;

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const PORTAL_HYPRLAND: &str = "org.freedesktop.impl.portal.desktop.hyprland";
const PATH: &str = "/org/freedesktop/portal/desktop";
const IFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
const REBIND_BACKOFF_SECS: [u64; 6] = [1, 2, 5, 10, 15, 30];
const MAX_AUTO_REBIND_ATTEMPTS: u32 = 8;
const STABLE_SESSION_SECS: u64 = 10;
const DESCRIPTIONS: [&str; COUNT] = [
    "Show or hide the Shadowless overlay",
    "Save the replay",
    "Start or stop capture",
    "Pause or resume recording",
    "Add a recording marker",
    "Mute or unmute microphone",
];

/// Binds are tagged with the profile's app id, so a release Core and a dev bundle on the same Hyprland never treat
/// each other's binds as stale or overwrite them.
fn lua_table(app_id: &str) -> String {
    format!("__shadowless_binds_{}", app_id.replace(|c: char| !c.is_ascii_alphanumeric(), "_"))
}
fn stale_prefix(app_id: &str) -> String {
    format!("Shadowless ({app_id}):")
}
/// Ours and left by a Core that died without cleaning up. Builds before per-profile tags wrote "Shadowless dev:" in
/// every profile; no current build writes it, so it is stale everywhere.
fn is_stale(description: &str, app_id: &str) -> bool {
    description.starts_with(&stale_prefix(app_id)) || description.starts_with("Shadowless dev:")
}
enum Change {
    Triggers([String; COUNT]),
    /// Hyprland reloaded its config (e.g. hyprland.conf edited, or our autostart block written): runtime binds are gone.
    Reload,
    /// Portal session closed or desktop/Hyprland portal changed D-Bus owner: re-establish session and binds.
    PortalLost(String),
    Stop,
}

#[derive(Default)]
struct RebindBackoff {
    attempts: u32,
}

impl RebindBackoff {
    fn reset(&mut self) {
        self.attempts = 0;
    }

    fn reset_if_stable(&mut self, uptime: Duration) {
        if uptime >= Duration::from_secs(STABLE_SESSION_SECS) {
            self.attempts = 0;
        }
    }

    fn next_delay(&mut self) -> Option<Duration> {
        if self.attempts >= MAX_AUTO_REBIND_ATTEMPTS {
            return None;
        }
        let idx = (self.attempts as usize).min(REBIND_BACKOFF_SECS.len() - 1);
        self.attempts += 1;
        Some(Duration::from_secs(REBIND_BACKOFF_SECS[idx]))
    }
}

fn should_report_owner_change(closing: &AtomicBool, old_owner: &str, new_owner: &str) -> bool {
    !closing.load(Ordering::Acquire) && old_owner != new_owner && (!old_owner.is_empty() || !new_owner.is_empty())
}

/// Forwards Hyprland's `configreloaded` event; reconnects if the socket closes. Ends when the worker is gone.
fn watch_reloads(path: &std::path::Path, changes: Sender<Change>) {
    use std::io::BufRead;
    loop {
        if let Ok(stream) = std::os::unix::net::UnixStream::connect(path) {
            for line in std::io::BufReader::new(stream).lines() {
                let Ok(line) = line else { break };
                if line.starts_with("configreloaded>>") && changes.send(Change::Reload).is_err() {
                    return;
                }
            }
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

fn bind_description(app_id: &str, id: &str) -> String {
    format!("{} {id}", stale_prefix(app_id))
}

pub struct Shortcuts {
    /// Activations received from the portal / executed by Core (tells where an event is lost).
    counters: Arc<(std::sync::atomic::AtomicU64, std::sync::atomic::AtomicU64)>,
    changes: Option<Sender<Change>>,
    worker: Option<std::thread::JoinHandle<()>>,
    status: Arc<Mutex<Status>>,
}

impl Shortcuts {
    /// Starts the worker. `activate` is called from a worker thread with an action id.
    pub fn start(app_id: &str, stored: &[Option<String>; COUNT], activate: impl Fn(&str) + Send + Sync + 'static) -> Self {
        let status = Arc::new(Mutex::new(Status::new("none", "starting", Slot::Pending)));
        let (changes, rx) = mpsc::channel();
        let (shared, app_id) = (status.clone(), app_id.to_owned());
        let triggers = effective(stored);
        let counters: Arc<(std::sync::atomic::AtomicU64, std::sync::atomic::AtomicU64)> = Default::default();
        let received = counters.clone();
        let activate = move |id: &str| {
            received.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let line = format!("Shadowless: portal delivered shortcut {id}");
            shadowless_diagnostics::note_safe(&line, &format!("Shadowless: portal delivered shortcut {}", crate::shortcuts::action_name(id)));
            activate(id);
        };
        if let (Some(dir), Some(sig)) = (std::env::var_os("XDG_RUNTIME_DIR"), std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")) {
            let path = std::path::Path::new(&dir).join("hypr").join(sig).join(".socket2.sock");
            let reloads = changes.clone();
            let _ = std::thread::Builder::new().name("hypr-reloads".into()).spawn(move || watch_reloads(&path, reloads));
        }
        let worker_changes = changes.clone();
        let worker = std::thread::Builder::new()
            .name("shortcuts".into())
            .spawn(move || run(&app_id, triggers, worker_changes, rx, &shared, Arc::new(activate)))
            .ok();
        Self { counters, changes: Some(changes), worker, status }
    }

    /// Applies new effective triggers (rebinds the session).
    pub fn set(&self, stored: &[Option<String>; COUNT]) {
        if let Some(changes) = &self.changes {
            let _ = changes.send(Change::Triggers(effective(stored)));
        }
    }

    /// Called by Core after it ran an action.
    pub fn executed(&self) {
        self.counters.1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// `(received from the portal, executed by Core)`.
    pub fn activations(&self) -> (u64, u64) {
        use std::sync::atomic::Ordering::Relaxed;
        (self.counters.0.load(Relaxed), self.counters.1.load(Relaxed))
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_else(|e| e.into_inner().clone())
    }
}

impl Drop for Shortcuts {
    /// Removes the compositor binds before Core exits (the worker does it when its channel closes).
    fn drop(&mut self) {
        // The reload watcher holds a sender too, so the channel never closes by itself: stop explicitly.
        if let Some(changes) = self.changes.take() {
            let _ = changes.send(Change::Stop);
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

type Activate = Arc<dyn Fn(&str) + Send + Sync>;

fn publish(status: &Mutex<Status>, value: Status) {
    *status.lock().unwrap_or_else(|e| e.into_inner()) = value;
}

fn run(
    app_id: &str,
    mut triggers: [String; COUNT],
    changes: Sender<Change>,
    rx: Receiver<Change>,
    status: &Mutex<Status>,
    activate: Activate,
) {
    let hyprland = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some();
    let mut hypr = Hypr::default();
    let mut backoff = RebindBackoff::default();
    let mut rebind_paused = false;
    loop {
        let (session, connected_at) = match connect(app_id, &triggers, &changes, status, &activate, hyprland, &mut hypr) {
            Ok(session) => {
                rebind_paused = false;
                (Some(session), Some(Instant::now()))
            }
            Err(reason) => {
                publish(status, Status::new("none", &reason, Slot::Unassigned));
                (None, None)
            }
        };
        // Wait for a change; a lost portal is retried with bounded backoff (e.g. after a portal restart).
        let mut reloaded = false;
        let mut portal_lost = false;
        let mut pending_delay: Option<Duration> = None;
        loop {
            let wait = if session.is_none() && !rebind_paused {
                Duration::from_secs(15)
            } else {
                Duration::from_secs(60)
            };
            match rx.recv_timeout(wait) {
                Ok(Change::Triggers(next)) => {
                    triggers = next;
                    backoff.reset();
                    rebind_paused = false;
                    break;
                }
                // Re-register the same triggers: the portal session and the compositor binds are rebuilt together.
                Ok(Change::Reload) => {
                    reloaded = true;
                    backoff.reset();
                    rebind_paused = false;
                    break;
                }
                Ok(Change::PortalLost(reason)) => {
                    portal_lost = true;
                    if let Some(since) = connected_at {
                        backoff.reset_if_stable(since.elapsed());
                    }
                    match backoff.next_delay() {
                        Some(delay) => {
                            let msg = format!(
                                "Shadowless: GlobalShortcuts lost ({reason}); automatic rebind in {}s",
                                delay.as_secs()
                            );
                            shadowless_diagnostics::note_safe(&msg, &msg);
                            publish(status, Status::new("none", &format!("GlobalShortcuts portal lost ({reason}); rebinding"), Slot::Unassigned));
                            pending_delay = Some(delay);
                            break;
                        }
                        None => {
                            rebind_paused = true;
                            let msg = "Shadowless: GlobalShortcuts auto-rebind paused after repeated failures";
                            shadowless_diagnostics::note_safe(msg, msg);
                            publish(status, Status::new("none", "GlobalShortcuts portal lost; rebind paused after retries", Slot::Unassigned));
                            if let Some(s) = &session {
                                s.abandon();
                            }
                            hypr.remove();
                        }
                    }
                }
                Ok(Change::Stop) => {
                    if let Some(session) = &session {
                        session.close();
                    }
                    hypr.remove();
                    return;
                }
                Err(RecvTimeoutError::Timeout) if session.is_none() && !rebind_paused => {
                    if backoff.next_delay().is_some() {
                        break;
                    }
                    rebind_paused = true;
                    let msg = "Shadowless: GlobalShortcuts auto-rebind paused after repeated connection failures";
                    shadowless_diagnostics::note_safe(msg, msg);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    hypr.remove();
                    return;
                }
            }
        }
        if let Some(session) = session {
            if should_send_remote_close(portal_lost) {
                session.close();
            } else {
                session.abandon();
            }
        }
        if reloaded {
            // The reload already dropped our binds; unbinding by key now could remove a user bind the new config added.
            hypr.forget();
        } else {
            hypr.remove();
        }
        if let Some(delay) = pending_delay {
            let deadline = Instant::now() + delay;
            while let Some(rem) = deadline.checked_duration_since(Instant::now()) {
                match rx.recv_timeout(rem) {
                    Ok(Change::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                    Ok(Change::Triggers(next)) => {
                        triggers = next;
                        backoff.reset();
                        break;
                    }
                    Ok(Change::Reload) => {
                        backoff.reset();
                        break;
                    }
                    Ok(Change::PortalLost(_)) => {
                        // Coalesce burst signals while backing off.
                    }
                    Err(RecvTimeoutError::Timeout) => break,
                }
            }
        }
    }
}

struct Session {
    conn: Connection,
    handle: OwnedObjectPath,
    closing: Arc<AtomicBool>,
}

fn should_send_remote_close(portal_lost: bool) -> bool {
    !portal_lost
}

impl Session {
    fn abandon(&self) {
        self.closing.store(true, Ordering::Release);
    }

    fn close(&self) {
        self.closing.store(true, Ordering::Release);
        let _ = self.conn.call_method(Some(SERVICE), self.handle.as_str(), Some("org.freedesktop.portal.Session"), "Close", &());
    }
}

fn spawn_portal_watchers(
    conn: &Connection,
    handle: &OwnedObjectPath,
    closing: &Arc<AtomicBool>,
    changes: &Sender<Change>,
    hyprland: bool,
) {
    // 1. Watch org.freedesktop.portal.Session.Closed for our active session path.
    if let Ok(closed_rule) = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.Session")
        .and_then(|b| b.member("Closed"))
        .and_then(|b| b.path(handle.as_str()))
        .map(|b| b.build())
    {
        if let Ok(signals) = MessageIterator::for_match_rule(closed_rule, conn, None) {
            let (closing, tx) = (closing.clone(), changes.clone());
            let _ = std::thread::Builder::new().name("shortcut-session-closed".into()).spawn(move || {
                if signals.flatten().next().is_some() && !closing.load(Ordering::Acquire) {
                    let _ = tx.send(Change::PortalLost("portal session closed".into()));
                }
            });
        }
    }

    // 2. Watch org.freedesktop.DBus.NameOwnerChanged for the desktop portal (and Hyprland portal backend).
    let mut watched_names = vec![SERVICE];
    if hyprland {
        watched_names.push(PORTAL_HYPRLAND);
    }
    for service in watched_names {
        if let Ok(owner_rule) = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.DBus")
            .and_then(|b| b.member("NameOwnerChanged"))
            .and_then(|b| b.arg(0, service))
            .map(|b| b.build())
        {
            if let Ok(signals) = MessageIterator::for_match_rule(owner_rule, conn, None) {
                let (closing, tx) = (closing.clone(), changes.clone());
                let _ = std::thread::Builder::new().name("shortcut-portal-owner".into()).spawn(move || {
                    for message in signals.flatten() {
                        if let Ok((name, old_owner, new_owner)) =
                            message.body().deserialize::<(String, String, String)>()
                        {
                            if should_report_owner_change(&closing, &old_owner, &new_owner) {
                                let _ = tx.send(Change::PortalLost(format!("{name} owner changed")));
                                break;
                            }
                        }
                    }
                });
            }
        }
    }
}

fn connect(
    app_id: &str,
    triggers: &[String; COUNT],
    changes: &Sender<Change>,
    status: &Mutex<Status>,
    activate: &Activate,
    hyprland: bool,
    hypr: &mut Hypr,
) -> Result<Session, String> {
    let conn = zbus::blocking::connection::Builder::session()
        .and_then(|b| b.method_timeout(Duration::from_secs(5)).build())
        .map_err(|e| format!("no session bus: {e}"))?;
    // A host application registers its identity; sandboxed ones get it from the sandbox.
    let _ = conn.call_method(
        Some(SERVICE),
        PATH,
        Some("org.freedesktop.host.portal.Registry"),
        "Register",
        &(app_id, HashMap::<&str, Value>::new()),
    );
    let version = conn
        .call_method(Some(SERVICE), PATH, Some("org.freedesktop.DBus.Properties"), "Get", &(IFACE, "version"))
        .map_err(|_| "the desktop portal has no GlobalShortcuts interface; bind the Core CLI in the compositor".to_owned())?;
    drop(version);

    let sender = conn.unique_name().map(|n| n.as_str().trim_start_matches(':').replace('.', "_")).unwrap_or_default();
    let token = format!("shadowless_{}", std::process::id());
    let create = request(&conn, &sender, &token, "CreateSession", || {
        let options = HashMap::from([("handle_token", Value::from(token.as_str())), ("session_handle_token", Value::from(token.as_str()))]);
        conn.call_method(Some(SERVICE), PATH, Some(IFACE), "CreateSession", &(options,))
    })?;
    let handle: String = create
        .get("session_handle")
        .and_then(|v| <&str>::try_from(&**v).ok().map(str::to_owned))
        .ok_or("the portal returned no session")?;
    let handle = OwnedObjectPath::try_from(handle).map_err(|e| e.to_string())?;
    let closing = Arc::new(AtomicBool::new(false));
    spawn_portal_watchers(&conn, &handle, &closing, changes, hyprland);

    // Subscribe before binding so no activation is missed.
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.GlobalShortcuts")
        .and_then(|b| b.member("Activated"))
        .map_err(|e| e.to_string())?
        .build();
    let signals = MessageIterator::for_match_rule(rule, &conn, None).map_err(|e| e.to_string())?;
    let (session_path, notify) = (handle.to_string(), activate.clone());
    let _ = std::thread::Builder::new().name("shortcut-signals".into()).spawn(move || {
        for message in signals.flatten() {
            if let Ok((session, id, _ts, _opts)) = message.body().deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>)>() {
                if session.as_str() == session_path {
                    notify(&id);
                }
            }
        }
    });

    let bind_token = format!("{token}_bind");
    let shortcuts: Vec<(&str, HashMap<&str, Value>)> = IDS
        .iter()
        .zip(DESCRIPTIONS)
        .zip(triggers)
        .filter(|(_, trigger)| !trigger.is_empty())
        .map(|((id, description), trigger)| {
            let mut props = HashMap::from([("description", Value::from(description))]);
            if let Ok(t) = Trigger::parse(trigger) {
                props.insert("preferred_trigger", Value::from(t.portal()));
            }
            (*id, props)
        })
        .collect();
    let results = request(&conn, &sender, &bind_token, "BindShortcuts", || {
        let options = HashMap::from([("handle_token", Value::from(bind_token.as_str()))]);
        conn.call_method(Some(SERVICE), PATH, Some(IFACE), "BindShortcuts", &(&handle, &shortcuts, "", options))
    })?;

    let described: Vec<(String, HashMap<String, OwnedValue>)> = results
        .get("shortcuts")
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| Vec::<(String, HashMap<String, OwnedValue>)>::try_from(v).ok())
        .unwrap_or_default();
    let assigned = |id: &str| {
        described.iter().any(|(i, p)| {
            i == id && p.get("trigger_description").and_then(|v| <&str>::try_from(&**v).ok()).is_some_and(|s| !s.is_empty())
        })
    };
    let mut slots: [Slot; COUNT] = std::array::from_fn(|i| if assigned(IDS[i]) { Slot::Active } else { Slot::Unassigned });
    let mut backend = "portal";
    if hyprland {
        // xdph never assigns keys: install native global binds (conflicts are reported, not overwritten).
        backend = "portal+hyprland";
        slots = hypr.install(app_id, triggers);
    }
    publish(status, Status { backend, note: String::new(), slots });
    Ok(Session { conn, handle, closing })
}

/// Calls a portal method that answers through `Request::Response`; returns its results.
fn request(
    conn: &Connection,
    sender: &str,
    token: &str,
    method: &str,
    call: impl FnOnce() -> zbus::Result<zbus::Message>,
) -> Result<HashMap<String, OwnedValue>, String> {
    let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.Request")
        .and_then(|b| b.member("Response"))
        .and_then(|b| b.path(path.as_str()))
        .map_err(|e| e.to_string())?
        .build();
    let mut responses = MessageIterator::for_match_rule(rule, conn, None).map_err(|e| e.to_string())?;
    call().map_err(|e| format!("{method}: {e}"))?;
    // The iterator has no timeout: wait on a helper thread so a silent portal cannot hang the worker.
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::spawn(move || {
        let reply = responses.next().and_then(Result::ok).and_then(|m| m.body().deserialize::<(u32, HashMap<String, OwnedValue>)>().ok());
        let _ = tx.send(reply);
    });
    match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(Some((0, results))) => Ok(results),
        Ok(Some(_)) => Err(format!("{method} was cancelled or rejected")),
        _ => Err(format!("{method} timed out")),
    }
}

/// Native Hyprland `global` binds owned by this Core.
#[derive(Default)]
struct Hypr {
    owned: Vec<Trigger>,
    ids: Vec<&'static str>,
    lua: bool,
    /// Lua table of the binds installed by `install` (per app id).
    table: String,
}

fn hyprctl(args: &[&str]) -> Option<String> {
    let out = Command::new("hyprctl").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// Returns true when a Hyprland bind entry already belongs to Shadowless's own shortcut `id`
/// (either via `global` + `<app_id>:<id>`, or via Hyprland Lua `HL.Dispatcher(global)` carrying
/// our portal description or profile tag).
fn is_own_bind(bind: &serde_json::Value, app_id: &str, id: &str, description: &str) -> bool {
    let dispatcher = bind["dispatcher"].as_str().unwrap_or_default();
    let is_global = dispatcher == "global" || dispatcher == "HL.Dispatcher(global)";
    if !is_global {
        return false;
    }
    let expected_arg = format!("{app_id}:{id}");
    if bind["arg"].as_str() == Some(expected_arg.as_str()) {
        return true;
    }
    bind["description"].as_str().is_some_and(|d| {
        d == description || d == bind_description(app_id, id)
    })
}

/// Returns true for legacy/stale `bindp` or Lua binds left behind by an earlier Core of `app_id`.
fn is_stale_bind(bind: &serde_json::Value, app_id: &str) -> bool {
    if bind["description"].as_str().is_some_and(|d| is_stale(d, app_id)) {
        return true;
    }
    let prefix = format!("{app_id}:");
    bind["dispatcher"].as_str() == Some("global")
        && bind["arg"].as_str().is_some_and(|a| a.starts_with(&prefix))
}

impl Hypr {
    fn install(&mut self, app_id: &str, triggers: &[String; COUNT]) -> [Slot; COUNT] {
        let binds: Vec<serde_json::Value> =
            hyprctl(&["-j", "binds"]).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let mut slots: [Slot; COUNT] = std::array::from_fn(|_| Slot::Unassigned);
        self.table = lua_table(app_id);
        // Binds left by a Core that died without cleaning up carry our description or app_id arg: drop them first.
        let (stale, binds): (Vec<_>, Vec<_>) = binds
            .into_iter()
            .partition(|b| is_stale_bind(b, app_id));
        for b in &stale {
            let mask = b["modmask"].as_u64().unwrap_or(0);
            let mut parts = Vec::new();
            for (bit, name) in [(4, "CTRL"), (8, "ALT"), (1, "SHIFT"), (64, "SUPER")] {
                if mask & bit != 0 {
                    parts.push(name.to_owned());
                }
            }
            let key = b["key"].as_str().unwrap_or_default().to_owned();
            if b["dispatcher"].as_str() == Some("global") {
                hyprctl(&["keyword", "unbind", &format!("{},{}", parts.join(" "), key)]);
            } else {
                parts.push(key);
                hyprctl(&["eval", &format!("hl.unbind(\"{}\")", parts.join(" + "))]);
            }
        }
        for (i, text) in triggers.iter().enumerate() {
            let Ok(t) = Trigger::parse(text) else { continue };
            let (mask, key) = (u64::from(t.hypr_mask()), t.key.to_lowercase());
            let matching: Vec<&serde_json::Value> = binds
                .iter()
                .filter(|b| {
                    b["modmask"].as_u64() == Some(mask)
                        && b["key"].as_str().is_some_and(|k| k.eq_ignore_ascii_case(&key))
                })
                .collect();
            if !matching.is_empty() {
                if matching.iter().any(|b| is_own_bind(b, app_id, IDS[i], DESCRIPTIONS[i])) {
                    slots[i] = Slot::Active;
                } else {
                    slots[i] = Slot::Conflict;
                }
                continue;
            }
            if self.bind(app_id, IDS[i], &t) {
                slots[i] = Slot::Active;
                self.owned.push(t);
                self.ids.push(IDS[i]);
            }
        }
        slots
    }

    fn bind(&mut self, app_id: &str, id: &str, t: &Trigger) -> bool {
        let modifiers = {
            let mut m = Vec::new();
            for (on, n) in [(t.ctrl, "CTRL"), (t.alt, "ALT"), (t.shift, "SHIFT"), (t.logo, "SUPER")] {
                if on {
                    m.push(n);
                }
            }
            m
        };
        let hypr_key = t.hypr_key();
        if !self.lua {
            let spec = format!("{},{},global,{app_id}:{id}", modifiers.join(" "), hypr_key);
            match hyprctl(&["keyword", "bindp", &spec]) {
                Some(reply) if reply.trim() == "ok" => return true,
                Some(reply) if !(reply.contains("non-legacy") || reply.contains("unknown request")) => return false,
                _ => self.lua = true, // Lua-configured Hyprland: legacy keywords are refused
            }
        }
        let mut parts = modifiers.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        parts.push(hypr_key.to_owned());
        let (table, description) = (&self.table, bind_description(app_id, id));
        let code = format!(
            "{table} = {table} or {{}}; {table}[\"{id}\"] = hl.bind(\"{}\", hl.dsp.global(\"{app_id}:{id}\"), {{dont_inhibit=true, submap_universal=true, description=\"{description}\"}})",
            parts.join(" + ")
        );
        hyprctl(&["eval", &code]).is_some_and(|r| r.trim() == "ok")
    }

    fn forget(&mut self) {
        self.owned.clear();
        self.ids.clear();
    }

    fn remove(&mut self) {
        for (t, id) in self.owned.drain(..).zip(self.ids.drain(..)) {
            if self.lua {
                let (table, r) = (&self.table, format!("{}[\"{id}\"]", self.table));
                hyprctl(&["eval", &format!("if {table} and {r} then {r}:remove(); {r}=nil end")]);
            } else {
                let mut m = Vec::new();
                for (on, n) in [(t.ctrl, "CTRL"), (t.alt, "ALT"), (t.shift, "SHIFT"), (t.logo, "SUPER")] {
                    if on {
                        m.push(n);
                    }
                }
                hyprctl(&["keyword", "unbind", &format!("{},{}", m.join(" "), t.key)]);
            }
        }
    }
}

impl Drop for Hypr {
    fn drop(&mut self) {
        self.remove();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hyprland_binds_are_tagged_per_profile_so_dev_and_release_never_remove_each_other() {
        let (release, dev) = ("io.github.zefth051.Shadowless", "io.github.zefth051.ShadowlessDev");
        let (rt, rd) = (lua_table(release), bind_description(release, "save"));
        let (dt, dd) = (lua_table(dev), bind_description(dev, "save"));
        assert_ne!(rt, dt);
        assert!(rt.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'), "a Lua identifier: {rt}");
        assert!(rd.starts_with(&stale_prefix(release)) && dd.starts_with(&stale_prefix(dev)));
        assert!(!dd.starts_with(&stale_prefix(release)), "release startup must not treat dev binds as stale");
        assert!(!rd.starts_with(&stale_prefix(dev)), "dev startup must not treat release binds as stale");
        assert!(!rd.contains("dev"), "release users never see a dev label: {rd}");
        assert!(is_stale(&rd, release) && !is_stale(&dd, release) && !is_stale(&rd, dev));
    }

    #[test]
    fn a_hyprland_config_reload_asks_for_the_binds_again() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".socket2.sock");
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let (tx, rx) = mpsc::channel();
        let watched = path.clone();
        std::thread::spawn(move || watch_reloads(&watched, tx));
        let (mut events, _) = listener.accept().unwrap();
        events.write_all(b"activewindow>>kitty,term\nconfigreloaded>>\n").unwrap();
        assert!(matches!(rx.recv_timeout(Duration::from_secs(3)), Ok(Change::Reload)));
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err(), "only the reload is forwarded");
    }

    #[test]
    fn binds_left_by_pre_profile_builds_are_stale_in_every_profile() {
        // Every build before per-profile tags wrote "Shadowless dev: <id>"; a crash left them in the live Hyprland.
        for profile in ["io.github.zefth051.Shadowless", "io.github.zefth051.ShadowlessDev"] {
            assert!(is_stale("Shadowless dev: toggle-overlay", profile), "{profile}");
        }
        assert!(!is_stale("Some other app: Shadowless dev:", "io.github.zefth051.Shadowless"));
    }

    #[test]
    fn rebind_backoff_escalates_caps_and_resets_after_stable_session() {
        let mut backoff = RebindBackoff::default();
        let seq: Vec<u64> = (0..MAX_AUTO_REBIND_ATTEMPTS)
            .map(|_| backoff.next_delay().expect("bounded attempt").as_secs())
            .collect();
        assert_eq!(seq, vec![1, 2, 5, 10, 15, 30, 30, 30]);
        assert!(backoff.next_delay().is_none(), "must stop auto-rebind after max attempts to prevent infinite loop");

        // Short uptime does not reset backoff; stable uptime (>= STABLE_SESSION_SECS) does.
        backoff.reset_if_stable(Duration::from_secs(STABLE_SESSION_SECS - 1));
        assert!(backoff.next_delay().is_none());
        backoff.reset_if_stable(Duration::from_secs(STABLE_SESSION_SECS));
        assert_eq!(backoff.next_delay(), Some(Duration::from_secs(1)));
    }

    #[test]
    fn lost_portal_session_skips_remote_close() {
        assert!(should_send_remote_close(false));
        assert!(!should_send_remote_close(true));
    }

    #[test]
    fn owner_change_filter_ignores_intentional_close_and_noop_signals() {
        let closing = AtomicBool::new(false);
        assert!(should_report_owner_change(&closing, ":1.42", ""));
        assert!(should_report_owner_change(&closing, "", ":1.99"));
        assert!(should_report_owner_change(&closing, ":1.42", ":1.99"));
        assert!(!should_report_owner_change(&closing, ":1.42", ":1.42"));
        assert!(!should_report_owner_change(&closing, "", ""));

        closing.store(true, Ordering::Release);
        assert!(!should_report_owner_change(&closing, ":1.42", ":1.99"));
    }

    #[test]
    fn recognizes_own_hyprland_global_binds_as_active_not_conflict() {
        let app_id = "io.github.zefth051.Shadowless";
        let lua_global = serde_json::json!({
            "modmask": 8,
            "key": "Z",
            "description": "Show or hide the Shadowless overlay",
            "dispatcher": "HL.Dispatcher(global)",
            "arg": "332"
        });
        assert!(is_own_bind(&lua_global, app_id, "toggle-overlay", DESCRIPTIONS[0]));
        assert!(!is_own_bind(&lua_global, app_id, "save-replay", DESCRIPTIONS[1]));

        let legacy_global = serde_json::json!({
            "modmask": 0,
            "key": "F8",
            "description": "",
            "dispatcher": "global",
            "arg": "io.github.zefth051.Shadowless:save-replay"
        });
        assert!(is_own_bind(&legacy_global, app_id, "save-replay", DESCRIPTIONS[1]));
        assert!(is_stale_bind(&legacy_global, app_id));

        let foreign_exec = serde_json::json!({
            "modmask": 64,
            "key": "M",
            "description": "",
            "dispatcher": "HL.Dispatcher(exec_cmd)",
            "arg": "30"
        });
        assert!(!is_own_bind(&foreign_exec, app_id, "toggle-mic", DESCRIPTIONS[5]));
        assert!(!is_stale_bind(&foreign_exec, app_id));
    }
}
