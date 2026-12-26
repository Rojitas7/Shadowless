//! Peripheral input overlay service (Linux): owns the evdev source and the sidecar session, tells the single Core
//! thread about live edges, and runs the polkit-gated access setup off-thread. Everything is opt-in:
//! `input_layout=none` (the default) means no input device is ever opened.

use super::{Inbox, Message};
use serde_json::json;
use shadowless_input::{
    enumerate, group_devices, triples, AccessDevice, AccessOutcome, EvdevSource, InputAccess, InputEvent, Outcome, SessionState,
    SidecarSession, SourceStatus,
};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

pub(super) struct InputService {
    session: Arc<Mutex<SidecarSession>>,
    source: Option<EvdevSource>,
    generation: u64,
    published_held: BTreeSet<String>,
    #[cfg(test)]
    start_fake: Option<tests::SourceFactory>,
    layout: String,
    sidecar: bool,
    capture_active: bool,
    recording_output: bool,
    buffer_ms: i64,
    access: Arc<InputAccess>,
    access_busy: Mutex<bool>,
    /// Set when the reader restarts after the admin dialog: inputs already held then are not shown or recorded.
    quiet_from: Option<i64>,
    sender: Inbox,
}

impl InputService {
    pub(super) fn new(sender: Inbox, app_dir: &Path) -> InputService {
        InputService {
            session: Arc::new(Mutex::new(SidecarSession::new())),
            source: None,
            generation: 0,
            published_held: BTreeSet::new(),
            #[cfg(test)]
            start_fake: None,
            layout: "none".into(),
            sidecar: false,
            capture_active: false,
            recording_output: false,
            buffer_ms: 0,
            access: Arc::new(InputAccess::discover(app_dir)),
            access_busy: Mutex::new(false),
            quiet_from: None,
            sender,
        }
    }

    /// Applies `input_layout` / `input_sidecar`. The source runs only while a layout is chosen.
    pub(super) fn configure(&mut self, layout: &str, sidecar: bool) -> BTreeSet<String> {
        let released = if self.layout != layout { self.reset_reader() } else { BTreeSet::new() };
        self.layout = layout.to_owned();
        self.sidecar = sidecar;
        self.reconcile();
        released
    }

    fn reset_reader(&mut self) -> BTreeSet<String> {
        let released = self.stop_reader();
        if let Ok(mut session) = self.session.lock() {
            session.clear_history();
        }
        released
    }

    fn stop_reader(&mut self) -> BTreeSet<String> {
        self.generation = self.generation.wrapping_add(1);
        if let Some(mut source) = self.source.take() {
            source.stop();
        }
        std::mem::take(&mut self.published_held)
    }

    fn access_running(&self) -> bool {
        self.access_busy.lock().map_or(true, |busy| *busy)
    }

    // Reject queued messages from the stopped reader, including its shutdown edges.
    pub(super) fn accept_edge(&mut self, generation: u64, id: &str, down: bool) -> bool {
        if generation != self.generation {
            return false;
        }
        if down {
            self.published_held.insert(id.to_owned());
        } else {
            self.published_held.remove(id);
        }
        true
    }

    pub(super) fn capture_changed(&mut self, active: bool, recording: bool, buffer_secs: u32) {
        self.capture_active = active;
        self.recording_output = recording;
        self.buffer_ms = i64::from(buffer_secs) * 1000;
        self.reconcile();
    }

    fn reconcile(&mut self) {
        let wanted = self.layout != "none" && !self.access.cleanup_pending();
        let state = SessionState {
            enabled: wanted && self.sidecar,
            layout: self.layout.clone(),
            capture_active: self.capture_active,
            recording_output: self.recording_output,
            buffer_ms: self.buffer_ms,
        };
        if let Ok(mut session) = self.session.lock() {
            session.update(&state);
        }
        // No reader while the admin dialog is up: the password must reach neither the HUD nor the sidecar.
        if wanted && self.source.is_none() && !self.access_running() {
            let allowlist = SidecarSession::allowlist_for(&self.layout);
            if allowlist.is_empty() {
                return;
            }
            let session = self.session.clone();
            let sender = self.sender.clone();
            let generation = self.generation;
            // shortcut: inputs pressed in the first 250 ms after the dialog are dropped with their release; the snapshot of
            // keys still held (e.g. the Enter that confirmed the password) arrives in that window.
            let mut quiet = self.quiet_from.take().map(|t| (t + 250, BTreeSet::new()));
            let sink = move |event: InputEvent| {
                if let Some((until, held)) = &mut quiet {
                    if event.down && event.t_ms <= *until {
                        held.insert(event.id.clone());
                        return;
                    }
                    if !event.down && held.remove(&event.id) {
                        return;
                    }
                }
                let (id, down) = (event.id.clone(), event.down);
                if let Ok(mut session) = session.lock() {
                    session.record(event);
                }
                let _ = sender.try_send(Message::InputEdge { generation, id, down });
            };
            match self.start_source(allowlist, sink) {
                Ok(source) => self.source = Some(source),
                Err(error) => shadowless_diagnostics::notice!("Shadowless: input source could not start: {error}"),
            }
        }
    }

    fn start_source(&self, allowlist: BTreeSet<String>, sink: impl FnMut(InputEvent) + Send + 'static) -> std::io::Result<EvdevSource> {
        #[cfg(test)]
        if let Some(start) = &self.start_fake {
            return start(allowlist, Box::new(sink));
        }
        EvdevSource::start(allowlist, sink)
    }

    pub(super) fn capture_started(&self, continuous: bool) {
        if let Ok(mut session) = self.session.lock() {
            session.capture_started(continuous);
        }
    }
    pub(super) fn recording_started(&self) {
        if let Ok(mut session) = self.session.lock() {
            session.recording_started();
        }
    }
    pub(super) fn recording_paused(&self) {
        if let Ok(mut session) = self.session.lock() {
            session.recording_paused();
        }
    }
    pub(super) fn recording_stop_requested(&self) {
        if let Ok(mut session) = self.session.lock() {
            session.recording_stop_requested();
        }
    }
    pub(super) fn replay_save_requested(&self) {
        if let Ok(mut session) = self.session.lock() {
            session.replay_save_requested(-1);
        }
    }

    /// Writes `<clip>.inputs.json` when the session allows it. Failure never affects the clip.
    pub(super) fn write_clip(&self, clip: &Path, recording: bool) -> Option<String> {
        let mut session = self.session.lock().ok()?;
        match session.write_clip(clip, recording) {
            Outcome::Failed(error) => {
                shadowless_diagnostics::notice!("Shadowless: input events were not saved: {error}");
                Some(error)
            }
            _ => None,
        }
    }

    fn source_status(&self) -> (&'static str, String) {
        match self.source.as_ref().map(EvdevSource::status) {
            None | Some(SourceStatus::Stopped) => ("off", String::new()),
            Some(SourceStatus::Active) => ("active", String::new()),
            Some(SourceStatus::NoDevices) => ("no-devices", String::new()),
            Some(SourceStatus::PermissionDenied) => ("permission-denied", "Input device access denied.".into()),
            Some(SourceStatus::Error(detail)) => ("error", detail),
        }
    }

    pub(super) fn status_json(&self) -> String {
        let (status, detail) = self.source_status();
        json!({
            "layout": self.layout, "sidecar": self.sidecar, "source": status, "detail": detail,
            "access_available": self.access.available(), "rule_installed": self.access.rule_installed(),
            "helper": self.access.helper_path().is_some(), "cleanup_pending": self.access.cleanup_pending(),
        })
        .to_string()
    }

    pub(super) fn devices_json(&self) -> String {
        let groups = group_devices(&enumerate(Path::new("/sys/class/input"), Path::new("/dev/input")));
        let rows: Vec<_> = groups.iter().map(device_json).collect();
        json!({ "devices": rows, "all_readable": shadowless_input::all_readable(&groups) }).to_string()
    }

    pub(super) fn retry(&self) {
        if let Some(source) = &self.source {
            source.retry_inaccessible();
        }
    }

    pub(super) fn access_finished(&mut self, outcome: &AccessOutcome, removing: bool) -> BTreeSet<String> {
        if let Ok(mut busy) = self.access_busy.lock() {
            *busy = false;
        }
        // Existing descriptors survive ACL removal. A fresh reader must pass the kernel's open checks.
        let released = if self.access.cleanup_pending() || removing && outcome.result.access_ended() {
            self.reset_reader()
        } else {
            BTreeSet::new()
        };
        // The reader was stopped for the dialog; a fresh one opens whatever the new access allows.
        self.quiet_from = Some(shadowless_input::monotonic_ms());
        self.reconcile();
        released
    }

    /// Starts the polkit setup off-thread for the requested triples (re-verified against the current devices:
    /// nothing a client sends is ever passed on unchecked). Returns an error text when it cannot start.
    /// Returns the held inputs released by stopping the reader for the dialog (publish them whatever the result).
    pub(super) fn grant(&mut self, requested: &[String]) -> (BTreeSet<String>, Result<(), String>) {
        let groups = group_devices(&enumerate(Path::new("/sys/class/input"), Path::new("/dev/input")));
        let mut chosen: Vec<AccessDevice> = Vec::new();
        for triple in requested {
            let found = groups.iter().flat_map(|g| std::iter::once(g.clone()).chain(g.alternatives.iter().map(|c| g.as_class(*c))))
                .find(|candidate| &candidate.triple() == triple);
            match found {
                Some(device) => chosen.push(device),
                None => return (BTreeSet::new(), Err(format!("device {triple} is not connected"))),
            }
        }
        if triples(&chosen).is_empty() {
            return (BTreeSet::new(), Err("No supported device was selected.".into()));
        }
        self.spawn_access(false, move |access| access.grant(&chosen))
    }

    pub(super) fn revoke(&mut self) -> (BTreeSet<String>, Result<(), String>) {
        self.spawn_access(true, |access| access.revoke())
    }

    fn spawn_access(&mut self, removing: bool, job: impl FnOnce(&InputAccess) -> AccessOutcome + Send + 'static) -> (BTreeSet<String>, Result<(), String>) {
        {
            let Ok(mut busy) = self.access_busy.lock() else { return (BTreeSet::new(), Err("busy".into())) };
            if *busy {
                return (BTreeSet::new(), Err("A setup is already in progress.".into()));
            }
            *busy = true;
        }
        let released = self.stop_reader();
        let (access, sender) = (self.access.clone(), self.sender.clone());
        let spawned = std::thread::Builder::new()
            .name("input-access".into())
            .spawn(move || {
                let outcome = job(&access);
                let _ = sender.send(Message::InputAccessDone { outcome, removing });
            });
        if let Err(e) = spawned {
            // The job never ran: without this, every later grant/revoke would be refused as "in progress".
            if let Ok(mut flag) = self.access_busy.lock() {
                *flag = false;
            }
            self.reconcile();
            return (released, Err(e.to_string()));
        }
        (released, Ok(()))
    }

    #[allow(dead_code)]
    pub(super) fn shutdown(&mut self) {
        if let Some(mut source) = self.source.take() {
            source.stop();
        }
        if let Ok(mut session) = self.session.lock() {
            session.shutdown();
        }
    }
}

pub(super) fn access_event(outcome: &AccessOutcome) -> String {
    format!(
        "event input-access {}",
        json!({ "result": format!("{:?}", outcome.result), "message": outcome.message })
    )
}

fn device_json(group: &AccessDevice) -> serde_json::Value {
    json!({
        "name": group.name, "vendor": group.vendor, "product": group.product, "class": group.class.name(),
        "triple": group.triple(), "readable": group.readable, "event": group.event_number,
        "alternatives": group.alternatives.iter().map(|c| group.as_class(*c).triple()).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use shadowless_input::{encode_event, Backend, InputTimeline, Probe, RawEvent, RetryPolicy};
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
    use std::sync::mpsc::{sync_channel, Receiver};
    use std::time::Duration;

    pub(super) type SourceFactory = Box<dyn Fn(BTreeSet<String>, Box<dyn FnMut(InputEvent) + Send>) -> io::Result<EvdevSource> + Send>;

    // Pipes carry evdev records without requiring any devices. The fake checks
    // permission only at open time, just like a real evdev file descriptor.
    #[derive(Clone)]
    struct FakeBackend {
        denied: Arc<Mutex<bool>>,
        opened: std::sync::mpsc::Sender<(String, OwnedFd)>,
    }

    impl Backend for FakeBackend {
        fn open(&self, path: &Path) -> io::Result<RawFd> {
            let name = path.file_name().unwrap().to_str().unwrap();
            if name == "event0" && *self.denied.lock().unwrap() {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            let mut fds = [0; 2];
            // SAFETY: pipe2 writes two descriptors into the provided array.
            if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: we own both newly created descriptors.
            self.opened.send((name.into(), unsafe { OwnedFd::from_raw_fd(fds[1]) })).unwrap();
            Ok(fds[0])
        }

        fn probe(&self, _: RawFd) -> Result<Probe, Probe> {
            Ok(Probe::default())
        }

        fn snapshot(&self, _: RawFd) -> Vec<RawEvent> {
            if *self.denied.lock().unwrap() {
                // Only event1 can open once event0 has lost access.
                vec![RawEvent { kind: 1, code: 30, value: 1 }]
            } else {
                vec![]
            }
        }
    }

    fn send_key(writer: &OwnedFd, code: u16) {
        let bytes = encode_event(RawEvent { kind: 1, code, value: 1 });
        // SAFETY: writer is live and bytes describes an initialized buffer.
        assert_eq!(unsafe { libc::write(writer.as_raw_fd(), bytes.as_ptr().cast(), bytes.len()) }, bytes.len() as isize);
    }

    fn next_edge(messages: &Receiver<Message>) -> Message {
        messages.recv_timeout(Duration::from_secs(3)).expect("input edge")
    }

    #[test]
    fn revocation_closes_live_devices_and_clears_input_before_completion() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["event0", "event1"] {
            std::fs::write(dir.path().join(name), []).unwrap();
        }
        let (inbox, messages) = sync_channel(16);
        let (opened, devices) = std::sync::mpsc::channel();
        let backend = FakeBackend { denied: Arc::default(), opened };
        let mut input = InputService::new(inbox, dir.path());
        // Use a scratch access inventory so the test never depends on system configuration.
        let unused = dir.path().join("unused");
        input.access = Arc::new(InputAccess::for_testing(unused.clone(), unused.clone(), unused, dir.path().into()));
        let source_dir = dir.path().to_path_buf();
        let fake = backend.clone();
        input.start_fake = Some(Box::new(move |allowlist, sink| {
            EvdevSource::start_with(source_dir.clone(), allowlist, Box::new(fake.clone()), RetryPolicy::default(), sink)
        }));
        assert!(input.configure("qwerty", true).is_empty());
        input.capture_changed(true, false, 60);
        input.capture_started(false);
        let (name, revoked) = devices.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(name, "event0");
        let (name, still_allowed) = devices.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(name, "event1");
        send_key(&revoked, 17);
        let Message::InputEdge { generation, id, down } = next_edge(&messages) else { panic!("missing live edge") };
        assert_eq!((id.as_str(), down), ("key.w", true));
        assert!(input.accept_edge(generation, &id, down));
        send_key(&revoked, 30);
        let Message::InputEdge { generation: pending_generation, id: pending_id, down: pending_down } = next_edge(&messages)
            else { panic!("missing queued edge") };
        assert_eq!((pending_id.as_str(), pending_down), ("key.a", true));

        let clip = dir.path().join("clip.mp4");
        input.replay_save_requested();
        assert_eq!(input.write_clip(&clip, false), None);
        let sidecar = shadowless_input::sidecar_path(&clip);
        assert_eq!(InputTimeline::load(&sidecar).unwrap().event_count(), 2);
        *backend.denied.lock().unwrap() = true;

        let released = input.access_finished(&AccessOutcome {
            result: shadowless_input::AccessResult::Removed, message: String::new(), diagnostics: String::new(),
        }, true);

        assert_pipe_closed(&revoked);
        assert_pipe_closed(&still_allowed);
        assert_eq!(released, BTreeSet::from(["key.w".to_owned()]));
        assert!(!input.accept_edge(pending_generation, &pending_id, pending_down));
        assert_eq!(input.write_clip(&clip, false), None);
        assert_eq!(InputTimeline::load(&sidecar).unwrap().event_count(), 0);

        let (name, still_allowed) = devices.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(name, "event1");
        // key.a, still held when the dialog closed, is not re-published; a later press is.
        std::thread::sleep(Duration::from_millis(300));
        send_key(&still_allowed, 17);
        loop {
            let Message::InputEdge { generation, id, down } = next_edge(&messages) else { panic!("missing restarted edge") };
            if input.accept_edge(generation, &id, down) {
                assert_eq!((id.as_str(), down), ("key.w", true));
                break;
            }
        }
        assert_eq!(input.configure("none", true), BTreeSet::from(["key.w".to_owned()]));
        assert_pipe_closed(&still_allowed);
        assert!(input.source.is_none());
    }

    #[test]
    fn no_device_is_read_while_the_admin_dialog_is_up() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["event0", "event1"] {
            std::fs::write(dir.path().join(name), []).unwrap();
        }
        let (inbox, messages) = sync_channel(16);
        let (opened, devices) = std::sync::mpsc::channel();
        let backend = FakeBackend { denied: Arc::default(), opened };
        let backend_state = backend.denied.clone();
        let mut input = InputService::new(inbox, dir.path());
        let unused = dir.path().join("unused");
        input.access = Arc::new(InputAccess::for_testing(unused.clone(), unused.clone(), unused, dir.path().into()));
        let source_dir = dir.path().to_path_buf();
        input.start_fake = Some(Box::new(move |allowlist, sink| {
            EvdevSource::start_with(source_dir.clone(), allowlist, Box::new(backend.clone()), RetryPolicy::default(), sink)
        }));
        input.configure("qwerty", true);
        input.capture_changed(true, false, 60);
        input.capture_started(false);
        let (_, first) = devices.recv_timeout(Duration::from_secs(3)).unwrap();
        let (_, second) = devices.recv_timeout(Duration::from_secs(3)).unwrap();
        send_key(&first, 17);
        let Message::InputEdge { generation, id, down } = next_edge(&messages) else { panic!("missing live edge") };
        assert!(input.accept_edge(generation, &id, down));

        let (finish, dialog) = std::sync::mpsc::channel::<()>();
        let (released, started) = input.spawn_access(false, move |_| {
            dialog.recv().unwrap();
            AccessOutcome { result: shadowless_input::AccessResult::Granted, message: String::new(), diagnostics: String::new() }
        });
        started.unwrap();

        // The held key is released and every device is closed before the dialog can take a keystroke.
        assert_eq!(released, BTreeSet::from(["key.w".to_owned()]));
        assert_pipe_closed(&first);
        assert_pipe_closed(&second);
        input.capture_changed(true, false, 60);
        assert!(input.source.is_none(), "a capture change must not reopen devices during the dialog");
        // ...nor drop the replay's input history recorded before the dialog.
        let clip = dir.path().join("clip.mp4");
        input.replay_save_requested();
        assert_eq!(input.write_clip(&clip, false), None);
        // key.w down, plus the release recorded when the reader stopped
        assert_eq!(InputTimeline::load(&shadowless_input::sidecar_path(&clip)).unwrap().event_count(), 2);

        // A key still held when the dialog closes (the snapshot reports key.a on event1) is neither shown nor recorded.
        *backend_state.lock().unwrap() = true;
        finish.send(()).unwrap();
        let outcome = loop {
            if let Message::InputAccessDone { outcome, .. } = next_edge(&messages) { break outcome; }
        };
        assert!(input.access_finished(&outcome, false).is_empty());
        let (name, reopened) = devices.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(name, "event1");
        assert!(messages.recv_timeout(Duration::from_millis(400)).is_err(), "held key leaked after the dialog");
        send_key(&reopened, 17);
        let Message::InputEdge { id, down, .. } = next_edge(&messages) else { panic!("missing live edge after the dialog") };
        assert_eq!((id.as_str(), down), ("key.w", true));
    }

    fn assert_pipe_closed(writer: &OwnedFd) {
        let mut descriptor = libc::pollfd { fd: writer.as_raw_fd(), events: libc::POLLOUT, revents: 0 };
        // SAFETY: descriptor refers to one live pipe fd.
        assert_eq!(unsafe { libc::poll(&mut descriptor, 1, 0) }, 1);
        assert_ne!(descriptor.revents & libc::POLLERR, 0, "reader still holds the input device");
    }
}
