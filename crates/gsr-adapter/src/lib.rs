//! Linux control and supervision for GPU Screen Recorder sessions.

#[cfg(unix)]
mod audio;
#[cfg(unix)]
mod backend;
#[cfg(unix)]
mod capture;
#[cfg(unix)]
mod contract_events;
#[cfg(unix)]
mod process;
#[cfg(all(unix, test))]
mod tests;
#[cfg(any(unix, test))]
mod wire;

#[cfg(unix)]
pub use backend::GsrBackend;
#[cfg(unix)]
pub use capture::{capture_capabilities, parse_engine_info};
pub use contracts::{BackendError, Capabilities, CaptureMode, Event, PermissionKind, State};

#[cfg(unix)]
use process::Recorder;
#[cfg(unix)]
use std::{
    fs,
    io::{self, ErrorKind},
    os::unix::{net::UnixStream, process::ExitStatusExt},
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
    sync::mpsc::TryRecvError,
    thread,
    time::{Duration, Instant, SystemTime},
};

#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    SaveReplay {
        seconds: Option<u32>,
        restart_replay: Option<bool>,
    },
    StartReplayRecording,
    ToggleReplayRecording,
    StopReplayRecording,
    SetPaused(bool),
    TogglePause,
    RecordingPosition,
    Stop,
}

#[cfg(unix)]
/// The engine's window-scoped route outage reason (`shadowless-audio-app-failed`).
const ROUTE_OUTAGE: &str = "route-unavailable";
#[cfg(unix)]
const POLL_INTERVAL: Duration = Duration::from_millis(5);
#[cfg(unix)]
const MAX_FINALIZATION_WINDOWS: u32 = 8;

#[cfg(unix)]
pub fn clear_session_env(command: &mut Command) {
    for key in [
        "SHADOWLESS_DYNAMIC_AUDIO", "SHADOWLESS_AUDIO_SPOOL_DIR", "SHADOWLESS_AUDIO_APPS_FILE",
        "SHADOWLESS_GAME_AUDIO_APP", "SHADOWLESS_GSR_PARENT_PID", "SHADOWLESS_AUDIO_LEVELS_FILE",
        "SHADOWLESS_MICROPHONE_SOURCE", "SHADOWLESS_MICROPHONE_FOLLOW_DEFAULT", "SHADOWLESS_FOUR_TRACK_AUDIO",
    ] {
        command.env_remove(key);
    }
}

/// Owns the child and serializes mutations through exclusive access to `send`.
#[cfg(unix)]
pub struct Adapter {
    recorder: Recorder,
    mode: CaptureMode,
    output: PathBuf,
    timeout: Duration,
    next_id: i64,
    uncertainty: Option<BackendError>,
    exit: Option<ExitStatus>,
    events: Vec<Event>,
    recording_save_failed: bool,
    dynamic_audio: bool,
    device_audio: bool,
    replay_audio_incomplete: bool,
    replay_recording: bool,
    last_finalization_progress: Option<Instant>,
    authenticating: bool,
    managed_spool: Option<contracts::AudioSpoolLaunch>,
    /// The engine advertised `shadowless_audio_ready|1` for this dynamic session.
    ready: Option<contracts::DynamicAudioEvent>,
    /// The engine advertised `shadowless_audio_terminal_inventory|1`: recording and replay saves need one.
    terminal_inventory: bool,
    /// Recent terminal inventories, bounded; consumed by the matching save.
    terminals: std::collections::VecDeque<contracts::TerminalInventory>,
    #[cfg(test)]
    test_transport: Option<PathBuf>,
}

/// Terminal inventories kept for correlation. One save is outstanding at a time; extras are stale.
const TERMINAL_BACKLOG: usize = 4;

#[cfg(unix)]
impl Adapter {
    /// Launch a caller-configured recorder, appending an adapter-owned `-ipc` path.
    /// The caller supplies capture arguments and an existing clip output directory.
    pub fn spawn(
        command: Command,
        mode: CaptureMode,
        output: PathBuf,
        timeout: Duration,
    ) -> Result<Self, BackendError> {
        Self::spawn_configured(command, mode, output, timeout, None, None, None)
    }

    fn spawn_configured(
        command: Command,
        mode: CaptureMode,
        output: PathBuf,
        timeout: Duration,
        levels: Option<&contracts::AudioLevels>,
        apps: Option<&contracts::AppAudioPreferences>,
        overlays: Option<&contracts::OverlayScene>,
    ) -> Result<Self, BackendError> {
        if command.get_args().any(|arg| arg == "-ipc") {
            return Err(BackendError::Transient(
                "The adapter supplies the GSR IPC path".into(),
            ));
        }
        let output = fs::canonicalize(output).map_err(backend_io)?;
        if !output.is_dir() || timeout.is_zero() {
            return Err(BackendError::Transient(
                "GSR requires an output directory and a positive command timeout".into(),
            ));
        }

        Ok(Self {
            recorder: Recorder::spawn(command, levels, apps, overlays).map_err(backend_io)?,
            mode,
            output,
            timeout,
            next_id: 1,
            uncertainty: None,
            exit: None,
            events: Vec::new(),
            recording_save_failed: false,
            dynamic_audio: apps.is_some(),
            device_audio: false,
            replay_audio_incomplete: false,
            replay_recording: false,
            last_finalization_progress: None,
            authenticating: false,
            managed_spool: None,
            ready: None,
            terminal_inventory: false,
            terminals: std::collections::VecDeque::new(),
            #[cfg(test)]
            test_transport: None,
        })
    }

    /// Wait for a connectable socket. This only establishes listener availability.
    pub fn wait_for_listener(&mut self, timeout: Duration) -> Result<(), BackendError> {
        let started = Instant::now();
        let socket = self.recorder.socket();
        loop {
            self.ensure_running()?;
            if self.listener_available(&socket)? {
                return Ok(());
            }
            let remaining = timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(BackendError::Transient(
                    "GSR listener did not appear before the deadline".into(),
                ));
            }
            thread::sleep(POLL_INTERVAL.min(remaining));
        }
    }

    fn listener_available(&self, socket: &Path) -> Result<bool, BackendError> {
        #[cfg(test)]
        if let Some(path) = &self.test_transport {
            return Ok(path.is_dir());
        }
        match UnixStream::connect(socket) {
            Ok(_) => Ok(true),
            Err(err)
                if matches!(
                    err.kind(),
                    ErrorKind::NotFound | ErrorKind::ConnectionRefused
                ) =>
            {
                Ok(false)
            }
            Err(err) => Err(backend_io(err)),
        }
    }

    fn wait_for_ready(&mut self, timeout: Duration) -> Result<(), BackendError> {
        let started = Instant::now();
        self.wait_for_listener(timeout)?;
        let probe = self.probe(timeout.saturating_sub(started.elapsed()));
        self.ensure_running()?;
        probe
    }

    fn probe(&self, timeout: Duration) -> Result<(), BackendError> {
        #[cfg(test)]
        if let Some(path) = &self.test_transport {
            return tests::probe(path, timeout);
        }
        wire::probe(&self.recorder.socket(), timeout)
    }

    /// Send exactly one mutation, waiting for its complete, correlated reply.
    /// Queued acknowledgements are distinct from the corresponding log events.
    pub fn send(&mut self, request: Request) -> Result<(), BackendError> {
        self.ensure_running()?;
        if let Some(error) = &self.uncertainty {
            return Err(error.clone());
        }
        self.validate_request(request)?;
        let id = self.next_id;
        self.next_id = id.checked_add(1).unwrap_or(1);
        let result = self.send_request(id, request);
        if let Err(error @ BackendError::UnknownResult { .. }) = &result {
            self.uncertainty = Some(error.clone());
        }
        result
    }

    /// Drain published clips and parsed markers, and check for an unexpected child exit.
    pub fn poll_events(&mut self) -> Result<Vec<Event>, BackendError> {
        self.drain_markers();
        if self.exit.is_none() {
            if let Some(status) = self.recorder.try_wait().map_err(backend_io)? {
                let _ = self.report_exit(status, false);
            }
        }
        Ok(std::mem::take(&mut self.events))
    }

    fn ensure_running(&mut self) -> Result<(), BackendError> {
        if self.exit.is_some() {
            return Err(BackendError::NotRunning);
        }
        if let Some(status) = self.recorder.try_wait().map_err(backend_io)? {
            return Err(self
                .report_exit(status, false)
                .expect_err("unexpected exit"));
        }
        Ok(())
    }

    fn validate_request(&self, request: Request) -> Result<(), BackendError> {
        let supported = match request {
            Request::SaveReplay { .. } => self.mode != CaptureMode::Recording,
            Request::StartReplayRecording
            | Request::ToggleReplayRecording
            | Request::StopReplayRecording => self.mode == CaptureMode::RecordingWithReplay,
            Request::SetPaused(_) | Request::TogglePause => self.mode == CaptureMode::Recording,
            Request::RecordingPosition | Request::Stop => true,
        };
        if !supported {
            return Err(BackendError::Unsupported);
        }
        if let Request::SaveReplay {
            seconds: Some(seconds),
            ..
        } = request
        {
            if seconds == 0 || seconds > i32::MAX as u32 {
                return Err(BackendError::Transient(
                    "Invalid GSR replay duration".into(),
                ));
            }
        }
        Ok(())
    }

    fn recording_position(&mut self) -> Result<Option<contracts::RecordingPosition>, BackendError> {
        if self.mode == CaptureMode::Replay {
            return Ok(None);
        }
        self.ensure_running()?;
        let id = self.next_id;
        self.next_id = id.checked_add(1).unwrap_or(1);
        // A failed read cannot leave a mutation pending or fence subsequent recording commands.
        let reply = self.reply(id, Request::RecordingPosition)?;
        if reply.as_deref() == Some("idle") {
            return Ok(None);
        }
        let invalid = || BackendError::Transient("GSR did not report a valid recording position".into());
        let (micros, path) = reply.as_deref().and_then(|line| line.split_once(' ')).ok_or_else(invalid)?;
        let elapsed = Duration::from_micros(micros.parse().map_err(|_| invalid())?);
        let path = fs::canonicalize(path).map_err(backend_io)?;
        if !path.starts_with(&self.output) || !path.is_file() {
            return Err(invalid());
        }
        Ok(Some(contracts::RecordingPosition { path, elapsed }))
    }

    fn send_request(&mut self, id: i64, request: Request) -> Result<(), BackendError> {
        let ending_recording = matches!(request, Request::StopReplayRecording | Request::Stop);
        self.drain_markers();
        let prior_events = self.events.len();
        if request == Request::StartReplayRecording {
            self.recording_save_failed = false;
        }
        if matches!(request, Request::SaveReplay { .. }) && self.replay_audio_incomplete {
            return Err(BackendError::Transient("Replay audio is incomplete. Restart replay to start a new buffer.".into()));
        }
        let data = match self.reply(id, request) {
            Ok(data) => data,
            Err(error) => {
                self.drain_markers();
                if request == Request::StopReplayRecording
                    && matches!(error, BackendError::Transient(_))
                    && self.dynamic_audio && self.replay_recording
                    && self.recording_position().is_ok_and(|position| position.is_none())
                {
                    self.replay_recording = false;
                    self.events.push(Event::RecordingChanged(false));
                }
                return Err(error);
            }
        };
        match request {
            Request::StartReplayRecording => self.replay_recording = true,
            Request::StopReplayRecording => self.replay_recording = false,
            _ => {}
        }
        if request == Request::Stop {
            self.finish_stop(id)?;
        } else {
            self.drain_markers();
        }
        if ending_recording && self.recording_save_failed {
            if request == Request::StopReplayRecording {
                self.recording_save_failed = false;
            }
            return Err(BackendError::Transient("GSR failed to finalize the recording".into()));
        }

        let recording_clip = request == Request::StopReplayRecording
            || request == Request::Stop && self.mode == CaptureMode::Recording;
        if matches!(
            request,
            Request::SaveReplay { .. } | Request::StopReplayRecording
        ) || (request == Request::Stop && self.mode == CaptureMode::Recording)
        {
            if recording_clip {
                self.publish_recording(data, request == Request::StopReplayRecording)?;
            } else {
                if self.replay_audio_incomplete {
                    return Err(BackendError::Transient("Replay audio is incomplete. Restart replay to start a new buffer.".into()));
                }
                self.publish_clip(data)?;
            }
        } else if request == Request::Stop && self.mode == CaptureMode::RecordingWithReplay {
            let path = self.events[prior_events..].iter().find_map(|event| match event {
                Event::DynamicAudio(contracts::DynamicAudioEvent::Finalized { path, .. }) => path.to_str().map(str::to_owned),
                _ => None,
            });
            if path.is_some() {
                self.publish_recording(path, false)?;
            }
        }
        Ok(())
    }

    fn publish_recording(&mut self, data: Option<String>, wait_for_log: bool) -> Result<(), BackendError> {
        let path = self.clip_path(data)?;
        if self.dynamic_audio || self.managed_spool.is_some() {
            // The IPC reply and recorder logs travel on separate channels.
            let deadline = Instant::now() + self.timeout.min(Duration::from_secs(1));
            let streams = loop {
                let streams = self.events.iter().find_map(|event| match event {
                    Event::DynamicAudio(contracts::DynamicAudioEvent::Finalized { path: reported, streams })
                        if reported == &path => Some(*streams),
                    _ => None,
                });
                if streams.is_some() || !wait_for_log || Instant::now() >= deadline {
                    break streams;
                }
                thread::sleep(POLL_INTERVAL);
                self.drain_markers();
            };
            let streams = streams.filter(|count| *count > 0)
                .ok_or_else(|| BackendError::Transient("The recorder did not confirm audio finalization".into()))?;
            let inventory = if self.terminal_inventory {
                Some(Box::new(self.take_terminal(contracts::TerminalKind::Recording, &path, Some(streams), wait_for_log)?))
            } else {
                None
            };
            // Checked after every drain (the inventory wait drains too): a failure seen at any point rejects.
            if self.recording_save_failed {
                return Err(BackendError::Transient("The recorder reported incomplete audio finalization".into()));
            }
            if let Some(spool) = &self.managed_spool {
                self.events.push(Event::AudioRecordingCommitted {
                    spool: spool.directory.clone(), path: path.clone(), streams: Some(streams), inventory,
                });
            }
        }
        self.events.push(Event::ClipSaved { path, ts: SystemTime::now() });
        Ok(())
    }

    fn reply(&mut self, id: i64, request: Request) -> Result<Option<String>, BackendError> {
        #[cfg(test)]
        let transport = self.test_transport.clone();
        let socket = self.recorder.socket();
        let timeout = self.timeout;
        let mut last = self.last_finalization_progress;
        let mut poll = || {
            self.drain_markers();
            let previous = std::mem::replace(&mut last, self.last_finalization_progress);
            last != previous
        };
        let progress = matches!(request, Request::Stop | Request::StopReplayRecording)
            .then_some(&mut poll as &mut dyn FnMut() -> bool);
        #[cfg(test)]
        if let Some(path) = transport {
            return tests::exchange(&path, id, request, timeout, progress);
        }
        wire::exchange_progress(&socket, id, request, timeout, progress)
    }

    fn stop_session(&mut self) -> Result<(), BackendError> {
        self.drain_markers();
        if let Some(error) = self.uncertainty.take() {
            // A global shutdown is safe after an uncertain mutation. Never
            // retry the original request or publish an ambiguous completion.
            let _ = self.send(Request::Stop);
            return Err(error);
        }
        let recording = if self.replay_recording {
            self.send(Request::StopReplayRecording)
        } else {
            Ok(())
        };
        // STOP is independent of an uncertain record-off request.
        self.uncertainty = None;
        let stop = self.send(Request::Stop);
        recording.and(stop)
    }

    fn publish_clip(&mut self, data: Option<String>) -> Result<(), BackendError> {
        let path = self.clip_path(data)?;
        if self.terminal_inventory && self.dynamic_audio {
            let inventory = self.take_terminal(contracts::TerminalKind::Replay, &path, None, true)?;
            if self.replay_audio_incomplete {
                return Err(BackendError::Transient("Replay audio is incomplete. Restart replay to start a new buffer.".into()));
            }
            // Core checks it against the probe its clip-layout worker already runs before publication.
            self.events.push(Event::DynamicAudio(contracts::DynamicAudioEvent::Terminal(Box::new(inventory))));
        }
        self.events.push(Event::ClipSaved { path, ts: SystemTime::now() });
        Ok(())
    }

    /// Wait briefly for the terminal inventory of `path` (logs and IPC replies travel separately), then
    /// require exactly one consistent, successful inventory. Identical duplicates are tolerated.
    fn take_terminal(
        &mut self, kind: contracts::TerminalKind, path: &Path, streams: Option<u32>, wait: bool,
    ) -> Result<contracts::TerminalInventory, BackendError> {
        let reject = |reason: &str| BackendError::Transient(format!("The recorder did not confirm the saved audio inventory ({reason})"));
        let reported = |terminal: &contracts::TerminalInventory| terminal.kind == kind && terminal.path.as_deref().is_some_and(|reported| {
            reported == path || fs::canonicalize(reported).is_ok_and(|reported| reported == path)
        });
        let deadline = Instant::now() + self.timeout.min(Duration::from_secs(1));
        while wait && !self.terminals.iter().any(reported) && Instant::now() < deadline {
            thread::sleep(POLL_INTERVAL);
            self.drain_markers();
        }
        let mut matching = Vec::new();
        self.terminals.retain(|terminal| {
            let hit = reported(terminal);
            if hit { matching.push(terminal.clone()); }
            !hit
        });
        let Some(first) = matching.first().cloned() else { return Err(reject("TerminalInventoryMissing")) };
        if matching.iter().any(|other| *other != first) {
            return Err(reject("ConflictingTerminalInventory"));
        }
        let mut first = first;
        first.path = Some(path.to_path_buf());
        first.confirms(kind, path, streams.unwrap_or(first.streams)).map_err(reject)?;
        Ok(first)
    }

    /// H1: a dynamic session on an engine with `shadowless_audio_ready|1` is usable only after its positive
    /// acknowledgement for the launched mode and spool. Absence before `timeout` fails the launch.
    pub(crate) fn await_audio_ready(&mut self, spool: &Path, timeout: Duration) -> Result<(), BackendError> {
        let expected = match self.mode {
            CaptureMode::Replay => contracts::ReadyMode::Replay,
            CaptureMode::RecordingWithReplay => contracts::ReadyMode::Both,
            CaptureMode::Recording => contracts::ReadyMode::Recording,
        };
        let deadline = Instant::now() + timeout;
        loop {
            self.drain_markers();
            if let Some(reason) = self.events.iter().find_map(|event| match event {
                Event::DynamicAudio(contracts::DynamicAudioEvent::Degraded { reason: reason @ ("AudioRouterLost"
                    | "RecorderContractEventTooLong" | "InvalidRecorderContractEvent" | "ConflictingRecorderReady") }) => Some(*reason),
                _ => None,
            }) {
                return Err(BackendError::Transient(format!("Dynamic audio did not start cleanly ({reason})")));
            }
            if let Some(contracts::DynamicAudioEvent::Ready { mode, spool: reported }) = &self.ready {
                let same = |a: &Path, b: &Path| a == b || fs::canonicalize(a).ok().zip(fs::canonicalize(b).ok()).is_some_and(|(a, b)| a == b);
                let spool_matches = match expected {
                    // Recording reports the engine directory it created inside the configured spool.
                    contracts::ReadyMode::Recording => reported.parent().is_some_and(|parent| same(parent, spool)),
                    _ => same(reported, spool),
                };
                if *mode != expected || !spool_matches {
                    return Err(BackendError::Transient("Dynamic audio started for a different session (DynamicAudioReadyMismatch)".into()));
                }
                return Ok(());
            }
            self.ensure_running()?;
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(BackendError::Transient("Dynamic audio did not confirm startup before the deadline (DynamicAudioReadyTimeout)".into()));
            }
            thread::sleep(POLL_INTERVAL.min(remaining));
        }
    }

    fn clip_path(&self, data: Option<String>) -> Result<PathBuf, BackendError> {
        data
            .as_deref()
            .map(Path::new)
            .filter(|path| path.is_absolute())
            .and_then(|path| fs::canonicalize(path).ok())
            .filter(|path| path.starts_with(&self.output))
            .filter(|path| fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() > 0))
            .ok_or_else(|| {
                BackendError::Transient(
                    "GSR did not confirm a nonempty clip in the output directory".into(),
                )
            })
    }

    fn finish_stop(&mut self, id: i64) -> Result<(), BackendError> {
        let started = Instant::now();
        loop {
            let logs_closed = self.drain_markers();
            if let Some(status) =
                self.recorder
                    .try_wait()
                    .map_err(|err| BackendError::UnknownResult {
                        id,
                        reason: format!("Cannot determine GSR exit status: {err}"),
                    })?
            {
                // The exit status is conclusive on failure. On success, let both
                // pipes finish so a finalization failure cannot race publication.
                if !status.success() || logs_closed {
                    return self.report_exit(status, true);
                }
            }
            let last_activity = self.last_finalization_progress.filter(|time| *time > started).unwrap_or(started);
            let remaining = self.timeout.saturating_sub(last_activity.elapsed()).min(
                self.timeout.saturating_mul(MAX_FINALIZATION_WINDOWS).saturating_sub(started.elapsed())
            );
            if remaining.is_zero() {
                return Err(BackendError::UnknownResult {
                    id,
                    reason: "GSR did not finish shutdown before the deadline".into(),
                });
            }
            thread::sleep(POLL_INTERVAL.min(remaining));
        }
    }

    fn drain_markers(&mut self) -> bool {
        loop {
            let event = match self.recorder.logs.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => return true,
            };
            if self.exit.is_some() && !matches!(event, Event::Diagnostic(_)) {
                continue;
            }
            match &event {
                Event::Diagnostic(line) if line == "gsr error: Failed to save recording" => {
                    self.recording_save_failed = true;
                }
                Event::AuthenticationChanged(pending) => self.authenticating = *pending,
                Event::RecordingChanged(on) if self.mode == CaptureMode::RecordingWithReplay => self.replay_recording = *on,
                Event::FinalizationProgress => {
                    self.last_finalization_progress = Some(Instant::now());
                    if let Some(spool) = &self.managed_spool {
                        (spool.finalizing)();
                    }
                }
                Event::DynamicAudio(contracts::DynamicAudioEvent::FinalizeFailed { .. }) if !self.device_audio => {
                    self.recording_save_failed = true;
                }
                // A per-app route outage is scoped to the replay window on an engine with per-save terminal
                // inventories: the engine keeps the outage interval, reports it as a warning in the inventory of
                // overlapping replay saves (so valid video and other audio tracks are still saved), and forgets it
                // once it ages out of the buffer. Fatal omissions, other failures (a rejected app, router loss,
                // unreadable events) and older engines stay fail-closed.
                Event::DynamicAudio(contracts::DynamicAudioEvent::AppFailed { reason, .. })
                    if self.terminal_inventory && reason == ROUTE_OUTAGE => {}
                Event::DynamicAudio(contracts::DynamicAudioEvent::AppFailed { .. }
                    | contracts::DynamicAudioEvent::Degraded { reason: "AudioRouterLost" | "RecorderAudioLogTooLong" | "InvalidRecorderAudioEvent" })
                    if !self.device_audio => {
                    self.replay_audio_incomplete = true;
                }
                Event::DynamicAudio(ready @ contracts::DynamicAudioEvent::Ready { .. }) if !self.device_audio => {
                    match &self.ready {
                        None => self.ready = Some(ready.clone()),
                        Some(first) if first == ready => continue,
                        Some(_) => {
                            // A second, different acknowledgement means the session identity is uncertain.
                            self.replay_audio_incomplete = true;
                            self.recording_save_failed = true;
                            self.events.push(Event::DynamicAudio(contracts::DynamicAudioEvent::Degraded {
                                reason: "ConflictingRecorderReady",
                            }));
                            continue;
                        }
                    }
                }
                Event::DynamicAudio(contracts::DynamicAudioEvent::Terminal(inventory)) => {
                    if self.terminals.len() >= TERMINAL_BACKLOG {
                        self.terminals.pop_front();
                    }
                    self.terminals.push_back((**inventory).clone());
                    continue;
                }
                Event::DynamicAudio(contracts::DynamicAudioEvent::Degraded {
                    reason: "RecorderContractEventTooLong" | "InvalidRecorderContractEvent",
                }) if !self.device_audio => {
                    // An unreadable terminal or ready event can never confirm a save.
                    self.replay_audio_incomplete = true;
                    self.recording_save_failed = true;
                }
                Event::DynamicAudio(contracts::DynamicAudioEvent::App { name, .. }) if !self.device_audio => {
                    if let Err(error) = self.recorder.register_app(name) {
                        self.events.push(Event::Diagnostic(format!("Could not update audio application choices: {error}")));
                        self.events.push(Event::DynamicAudio(contracts::DynamicAudioEvent::Degraded {
                            reason: "ApplicationChoicesUnavailable",
                        }));
                    }
                }
                _ => {}
            }
            self.events.push(event);
        }
    }

    fn report_exit(&mut self, status: ExitStatus, expected: bool) -> Result<(), BackendError> {
        self.exit = Some(status);
        if self.authenticating {
            self.authenticating = false;
            self.events.push(Event::AuthenticationChanged(false));
        }
        if expected && status.success() {
            self.events.push(Event::StateChanged(State::Stopped));
            return Ok(());
        }
        let error = BackendError::EngineCrashed {
            code: status
                .code()
                .unwrap_or_else(|| -status.signal().unwrap_or(1)),
        };
        self.events.push(Event::Failed(error.clone()));
        Err(error)
    }
}

#[cfg(unix)]
fn backend_io(err: io::Error) -> BackendError {
    BackendError::Transient(err.to_string())
}
