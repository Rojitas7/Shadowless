use super::{HostProcess, ProcessSpawner, POLL_INTERVAL};
use contracts::{
    AppIdentity, AudioCapabilities, AudioConfig, AudioDegradation, AudioEntry, AudioPlan, AudioTrack, BackendError, Capabilities,
    CaptureBackend, CaptureCapabilities, CaptureConfig, CaptureMode, DynamicAudioEvent, EffectiveCapture, Event, EventSink, TrackRole,
};
use serde_json::{json, Value};
use std::io;
use std::num::NonZeroU8;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Instant, SystemTime};

#[path = "replay_capture.rs"]
mod capture;
#[path = "replay_audio.rs"]
mod audio;

type Reply<T> = Sender<T>;

enum Command {
    Capabilities(Reply<Result<Value, BackendError>>),
    AudioCatalog(Reply<Result<Vec<AudioEntry>, BackendError>>),
    UpdateAudio(Value, Reply<Result<(), BackendError>>),
    UpdateOverlays(Value, Reply<Result<(), BackendError>>),
    Start(CaptureMode, Value, Option<Box<EffectiveCapture>>, EventSink, Reply<Result<(), BackendError>>),
    Save(Reply<Result<(), BackendError>>),
    Control(Control, Reply<Result<(), BackendError>>),
    Stop(Reply<Result<Vec<Event>, BackendError>>),
}

enum Control {
    Recording(bool),
    Paused(bool),
}

/// The capture supervisor owns recovery. This worker owns one pipe and child
/// at a time and serializes both commands and status polling.
pub(super) struct ReplayBackend {
    commands: Option<Sender<Command>>,
    worker: Option<JoinHandle<()>>,
    outcomes: EventSink,
    settings: Value,
    sink: Option<EventSink>,
}

impl ReplayBackend {
    pub(super) fn new(
        spawner: impl ProcessSpawner,
        settings: Value,
        organize_by_game: bool,
        outcomes: EventSink,
    ) -> io::Result<Self> {
        if !settings["outputDirectory"]
            .as_str()
            .is_some_and(|path| Path::new(path).is_absolute())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "EngineHost requires an absolute outputDirectory",
            ));
        }
        let (commands, inbox) = mpsc::channel();
        let worker = thread::Builder::new().name("engine-host-replay".into()).spawn({
            let outcomes = outcomes.clone();
            move || run(spawner, inbox, organize_by_game, &outcomes)
        })?;
        Ok(Self {
            commands: Some(commands),
            worker: Some(worker),
            outcomes,
            settings,
            sink: None,
        })
    }

    fn command<T>(&self, command: impl FnOnce(Reply<T>) -> Command) -> Result<T, BackendError> {
        let (reply, result) = mpsc::channel();
        let disconnected = || BackendError::EngineCrashed { code: -1 };
        self.commands
            .as_ref()
            .ok_or_else(disconnected)?
            .send(command(reply))
            .map_err(|_| disconnected())?;
        result.recv().map_err(|_| disconnected())
    }
}

impl ReplayBackend {
    fn start_with(
        &self,
        mode: CaptureMode,
        audio: &AudioPlan,
        mut settings: Value,
        effective: Option<Box<EffectiveCapture>>,
    ) -> Result<(), BackendError> {
        if settings["recordingAudio"].is_null() {
            apply_audio_plan(&mut settings, audio)?;
        }
        let sink = self.sink.clone().unwrap_or_else(|| std::sync::Arc::new(|_| {}));
        self.command(|reply| Command::Start(mode, settings, effective, sink, reply))?
    }
}

impl CaptureBackend for ReplayBackend {
    fn capabilities(&self) -> Capabilities {
        capture::base_capabilities(&self.command(Command::Capabilities).and_then(|r| r).unwrap_or_default())
    }

    fn capture_capabilities(&self) -> CaptureCapabilities {
        capture::capabilities(&self.command(Command::Capabilities).and_then(|r| r).unwrap_or_default(), &self.settings)
    }

    fn audio_capabilities(&self) -> Result<AudioCapabilities, BackendError> {
        self.command(Command::Capabilities)?.map(|host| audio::capabilities(&host))
    }

    fn audio_catalog(&self) -> Result<Vec<AudioEntry>, BackendError> {
        self.command(Command::AudioCatalog)?
    }

    fn resolve_audio(&self, requested: &AudioConfig, caps: &Capabilities) -> contracts::EffectiveAudio {
        let audio_caps = self.audio_capabilities().unwrap_or_default();
        audio::resolve(requested, caps, &audio_caps, &self.settings)
    }

    fn update_audio(&mut self, previous: &AudioConfig, candidate: &AudioConfig) -> Result<(), BackendError> {
        self.command(|reply| Command::UpdateAudio(audio::changed_controls(previous, candidate), reply))?
    }

    fn update_overlays(&mut self, scene: &contracts::OverlayScene) -> Result<(), BackendError> {
        let settings = json!({"enabled": scene.enabled, "layers": capture::overlay_layers(scene)});
        self.command(|reply| Command::UpdateOverlays(settings, reply))?
    }

    fn start(&mut self, mode: CaptureMode, audio: &AudioPlan) -> Result<(), BackendError> {
        self.start_with(mode, audio, self.settings.clone(), None)
    }

    fn start_configured(
        &mut self, mode: CaptureMode, audio: &AudioPlan, config: &CaptureConfig,
    ) -> Result<Option<EffectiveCapture>, BackendError> {
        let host = self.command(Command::Capabilities)??;
        if mode != CaptureMode::Replay && !capture::supports_recording(&host) {
            return Err(BackendError::Unsupported);
        }
        let mut settings = self.settings.clone();
        if let Some(audio) = &config.audio {
            audio::prepare(&mut settings, audio);
        }
        let caps = capture::capabilities(&host, &settings);
        let effective = capture::prepare(&mut settings, &caps, config);
        self.start_with(mode, audio, settings, Some(Box::new(effective.clone())))?;
        Ok(Some(effective))
    }

    fn save_clip(&mut self) -> Result<(), BackendError> {
        self.command(Command::Save)?
    }

    fn set_recording(&mut self, on: bool) -> Result<(), BackendError> {
        self.command(|reply| Command::Control(Control::Recording(on), reply))?
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), BackendError> {
        self.command(|reply| Command::Control(Control::Paused(paused), reply))?
    }

    fn stop(&mut self) {
        let _ = self.stop_finalized();
    }

    fn stop_finalized(&mut self) -> Result<(), BackendError> {
        match self.stop_with_events() {
            Ok(events) => {
                for event in events {
                    (self.outcomes)(event);
                }
                Ok(())
            }
            Err(error) => {
                (self.outcomes)(Event::Failed(error.clone()));
                Err(error)
            }
        }
    }

    fn stop_with_events(&mut self) -> Result<Vec<Event>, BackendError> {
        self.command(Command::Stop)?
    }

    fn events(&mut self, sink: EventSink) {
        self.sink = Some(sink);
    }
}

impl Drop for ReplayBackend {
    fn drop(&mut self) {
        self.commands.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn run<S: ProcessSpawner>(
    mut spawner: S,
    inbox: Receiver<Command>,
    organize_by_game: bool,
    outcomes: &EventSink,
) {
    let mut host: Option<Session<S::Process>> = None;
    let mut next_poll = Instant::now() + POLL_INTERVAL;
    loop {
        if Instant::now() >= next_poll {
            if let Some(session) = host.as_mut() {
                if let Err(error) = session.poll(organize_by_game, outcomes) {
                    lose(&mut host, &error, outcomes);
                }
            }
            next_poll = Instant::now() + POLL_INTERVAL;
        }
        match inbox.recv_timeout(next_poll.saturating_duration_since(Instant::now())) {
            Ok(Command::Capabilities(reply)) => {
                let result = connect(&mut spawner, &mut host).and_then(Session::capabilities);
                let capabilities = result.map_err(|error| lose(&mut host, &error, outcomes));
                let _ = reply.send(capabilities);
            }
            Ok(Command::AudioCatalog(reply)) => {
                let result = connect(&mut spawner, &mut host).and_then(Session::audio_catalog);
                // Optional telemetry failures must leave a running capture alone.
                let _ = reply.send(result.unwrap_or_else(|error| Err(BackendError::Transient(error.to_string()))));
            }
            Ok(Command::UpdateAudio(settings, reply)) => {
                let result = match host.as_mut().filter(|host| host.sink.is_some()) {
                    Some(session) if audio::supports_controls(&settings, &session.audio_caps) => {
                        let result = session.mutate("replay-audio-update", json!({"settings": settings}));
                        finish_mutation(result, &mut host, outcomes).map(drop)
                    }
                    Some(_) => Err(BackendError::Unsupported),
                    None => Err(BackendError::NotRunning),
                };
                let _ = reply.send(result);
            }
            Ok(Command::UpdateOverlays(settings, reply)) => {
                let result = host.as_mut().filter(|session| session.sink.is_some())
                    .ok_or(BackendError::NotRunning)
                    .and_then(|session| session.mutate("capture-overlays", settings)
                        .map_err(|(_, error)| BackendError::Transient(error.to_string()))?
                        .map(drop));
                let _ = reply.send(result);
            }
            Ok(Command::Start(mode, settings, effective, sink, reply)) => {
                let result = connect(&mut spawner, &mut host).and_then(|session| {
                    let caps = if mode == CaptureMode::Replay { Value::Null } else { session.capabilities()? };
                    Ok(caps)
                });
                let result = result.map_err(|error| lose(&mut host, &error, outcomes))
                    .and_then(|caps| start(&mut host, mode, settings, effective, sink, &caps, outcomes));
                let _ = reply.send(result);
            }
            Ok(Command::Save(reply)) => {
                let result = save(&mut host, organize_by_game, outcomes);
                let _ = reply.send(result);
            }
            Ok(Command::Control(command, reply)) => {
                let result = control(&mut host, command, outcomes);
                let _ = reply.send(result);
            }
            Ok(Command::Stop(reply)) => {
                let _ = reply.send(stop(&mut host, organize_by_game, outcomes));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                match stop(&mut host, organize_by_game, outcomes) {
                    Ok(events) => events.into_iter().for_each(outcomes.as_ref()),
                    Err(error) => outcomes(Event::Failed(error)),
                }
                return;
            }
        }
    }
}

fn connect<'a, S: ProcessSpawner>(
    spawner: &mut S,
    host: &'a mut Option<Session<S::Process>>,
) -> io::Result<&'a mut Session<S::Process>> {
    if host.is_none() {
        let mut session = Session::new(spawner.spawn()?);
        // Core always starts a fresh child. Never adopt an existing capture.
        let status = session.status()?;
        if status["lastRequestId"] != 0 || status["replay"]["state"] != "stopped" {
            return Err(invalid("Expected a fresh EngineHost replay session"));
        }
        *host = Some(session);
    }
    Ok(host.as_mut().unwrap())
}

fn start<P: HostProcess>(
    host: &mut Option<Session<P>>,
    mode: CaptureMode,
    mut settings: Value,
    effective: Option<Box<EffectiveCapture>>,
    sink: EventSink,
    caps: &Value,
    outcomes: &EventSink,
) -> Result<(), BackendError> {
    let recording_audio = settings.as_object_mut().and_then(|fields| fields.remove("recordingAudio"));
    let mut request = json!({"settings": settings});
    if let Some(audio) = recording_audio {
        request["recordingAudio"] = audio;
    }
    match mode {
        CaptureMode::Replay => {}
        CaptureMode::Recording if capture::supports_recording(caps) => request["mode"] = json!("recording"),
        CaptureMode::RecordingWithReplay if caps["replay"] == true && capture::supports_recording(caps) => {
            request["mode"] = json!("both");
        }
        _ => return Err(BackendError::Unsupported),
    }
    let codec = request["settings"]["codec"].as_str().unwrap_or("h264").to_owned();
    if let Some(dir) = request["settings"]["outputDirectory"].as_str() {
        let _ = std::fs::create_dir_all(dir);
    }
    let result = host.as_mut().unwrap().mutate("replay-start", request);
    finish_mutation(result, host, outcomes)?;
    let session = host.as_mut().unwrap();
    session.sink = Some(sink);
    session.mode = mode;
    session.recording_active = mode == CaptureMode::Recording;
    session.can_pause = caps["pause"] == true;
    session.effective = effective.map(|config| (config, codec));
    Ok(())
}

fn save<P: HostProcess>(
    host: &mut Option<Session<P>>,
    organize_by_game: bool,
    outcomes: &EventSink,
) -> Result<(), BackendError> {
    let session = host
        .as_mut()
        .filter(|host| host.sink.is_some())
        .ok_or(BackendError::NotRunning)?;
    if session.mode == CaptureMode::Recording {
        return Err(BackendError::Unsupported);
    }
    // The host retains one save record. Consume it before another mutation
    // can replace it, including when a second save arrives between polls.
    if let Err(error) = session.poll(organize_by_game, outcomes) {
        return Err(lose(host, &error, outcomes));
    }
    if session.pending.is_some() || session.save_fenced {
        return Err(BackendError::Transient("save-pending".into()));
    }
    let result = session.mutate("replay-save", json!({}));
    let id = finish_mutation(result, host, outcomes)?;
    host.as_mut().unwrap().pending = Some(id);
    Ok(())
}

fn control<P: HostProcess>(
    host: &mut Option<Session<P>>,
    control: Control,
    outcomes: &EventSink,
) -> Result<(), BackendError> {
    let session = host.as_mut().filter(|session| session.sink.is_some()).ok_or(BackendError::NotRunning)?;
    let (command, request) = match control {
        Control::Recording(on) if session.mode == CaptureMode::RecordingWithReplay => {
            if session.recording_active == on {
                return Ok(());
            }
            ("recording-set", json!({"on": on}))
        }
        Control::Paused(paused) if session.mode == CaptureMode::Recording && session.can_pause => {
            if session.paused == paused {
                return Ok(());
            }
            ("recording-pause", json!({"paused": paused}))
        }
        _ => return Err(BackendError::Unsupported),
    };
    let result = session.mutate(command, request);
    let id = finish_mutation(result, host, outcomes)?;
    let session = host.as_mut().unwrap();
    match control {
        Control::Recording(on) => {
            session.recording_active = on;
            if let Some(sink) = &session.sink {
                sink(Event::RecordingChanged(on));
            }
            if !on {
                let receipt = session.status()
                    .and_then(|status| recording_result(&status["replay"], id, outcomes));
                match receipt {
                    Ok(result) => {
                        session.completed_recordings.push(result?);
                        session.publish_recordings(outcomes);
                    }
                    Err(error) => {
                        lose(host, &error, outcomes);
                        return Err(unknown(id, &error));
                    }
                }
            }
        }
        Control::Paused(paused) => session.report_pause(paused),
    }
    Ok(())
}

fn stop<P: HostProcess>(
    host: &mut Option<Session<P>>,
    organize_by_game: bool,
    outcomes: &EventSink,
) -> Result<Vec<Event>, BackendError> {
    let Some(mut session) = host.take() else {
        return Ok(Vec::new());
    };
    if session.sink.take().is_none() {
        session.process.shutdown();
        return Ok(Vec::new());
    }
    // A correlated stop error can still leave a finalized replay or recording.
    // After a transport failure, dropping the child fences the pipe.
    let stop_error = match session.mutate("replay-stop", json!({})) {
        Ok(result) => result.err(),
        Err((id, error)) => {
            session.report_loss(&error, outcomes);
            return Err(unknown(id, &error));
        }
    };
    let id = session.last_mutation;
    let mut events = Vec::new();
    let collect = session.recording_active || !session.completed_recordings.is_empty();
    let result = session.status().and_then(|status| {
        let replay = &status["replay"];
        if let Some(event) = session.observe_save(replay, organize_by_game, outcomes)? {
            if collect {
                events.push(event);
            } else {
                outcomes(event);
            }
        }
        if replay["state"] != "stopped" || session.pending.is_some() {
            return Err(invalid("EngineHost did not settle capture on stop"));
        }
        events.append(&mut session.completed_recordings);
        if session.recording_active {
            recording_result(replay, id, outcomes).map(|result| result.map(|event| events.push(event)))
        } else {
            Ok(Ok(()))
        }
    });
    let result = match result {
        Ok(result) => result,
        Err(error) => {
            events.into_iter().for_each(outcomes.as_ref());
            session.report_loss(&error, outcomes);
            return Err(unknown(id, &error));
        }
    };
    session.process.shutdown();
    if let Err(error) = result.and(stop_error.map_or(Ok(()), Err)) {
        events.into_iter().for_each(outcomes.as_ref());
        return Err(error);
    }
    Ok(events)
}

fn recording_result(replay: &Value, id: i64, outcomes: &EventSink) -> io::Result<Result<Event, BackendError>> {
    let receipt = &replay["recording"];
    if replay["recordingActive"] != false || receipt["id"] != id {
        return Err(invalid("EngineHost did not settle the recording for this request"));
    }
    match receipt["state"].as_str() {
        Some("completed") => Ok(finalized_path(receipt, false, outcomes)
            .map(|path| Event::ClipSaved { path, ts: SystemTime::now() })
            .map_err(|error| BackendError::Transient(error.to_string()))),
        Some("failed") => Ok(Err(host_error(&receipt["error"]))),
        _ => Err(invalid("Invalid EngineHost recording result")),
    }
}

type Mutation = Result<Result<i64, BackendError>, (i64, io::Error)>;

fn finish_mutation<P: HostProcess>(
    result: Mutation,
    host: &mut Option<Session<P>>,
    outcomes: &EventSink,
) -> Result<i64, BackendError> {
    match result {
        Ok(reply) => reply,
        Err((id, error)) => {
            lose(host, &error, outcomes);
            Err(unknown(id, &error))
        }
    }
}

fn lose<P: HostProcess>(
    host: &mut Option<Session<P>>,
    reason: &io::Error,
    outcomes: &EventSink,
) -> BackendError {
    if let Some(mut session) = host.take() {
        let error = reason.get_ref().and_then(|reason| reason.downcast_ref::<BackendError>())
            .cloned().unwrap_or_else(|| session.process.failure());
        session.report_loss(reason, outcomes);
        // Drop the job before allowing recovery to spawn a replacement.
        let sink = session.sink.take();
        drop(session);
        if let Some(sink) = sink {
            sink(Event::Failed(error.clone()));
        }
        error
    } else {
        outcomes(Event::Diagnostic(format!("EngineHost: {reason}")));
        BackendError::EngineCrashed { code: -1 }
    }
}

struct Session<P> {
    process: P,
    sink: Option<EventSink>,
    generation: i64,
    last_id: i64,
    last_mutation: i64,
    pending: Option<i64>,
    save_fenced: bool,
    mode: CaptureMode,
    recording_active: bool,
    completed_recordings: Vec<Event>,
    can_pause: bool,
    paused: bool,
    state: Option<String>,
    audio: Option<(AudioPlan, Option<AudioDegradation>)>,
    audio_fallback: Option<String>,
    preferred_microphone_available: Option<bool>,
    default_output_changes: u64,
    reported_audio_overflow: usize,
    audio_catalog_revision: Option<u64>,
    audio_caps: AudioCapabilities,
    effective: Option<(Box<EffectiveCapture>, String)>,
}

impl<P: HostProcess> Session<P> {
    fn new(process: P) -> Self {
        Self {
            process,
            sink: None,
            generation: 0,
            last_id: 0,
            last_mutation: 0,
            pending: None,
            save_fenced: false,
            mode: CaptureMode::Replay,
            recording_active: false,
            completed_recordings: Vec::new(),
            can_pause: false,
            paused: false,
            state: None,
            audio: None,
            audio_fallback: None,
            preferred_microphone_available: None,
            default_output_changes: 0,
            reported_audio_overflow: 0,
            audio_catalog_revision: None,
            audio_caps: AudioCapabilities::default(),
            effective: None,
        }
    }

    fn next_id(&mut self) -> io::Result<i64> {
        self.last_id = self
            .last_id
            .checked_add(1)
            .ok_or_else(|| invalid("EngineHost request IDs exhausted"))?;
        Ok(self.last_id)
    }

    fn mutate(&mut self, command: &str, mut request: Value) -> Mutation {
        let id = self.next_id().map_err(|error| (self.last_id, error))?;
        request["cmd"] = json!(command);
        request["id"] = json!(id);
        request["generation"] = json!(self.generation);
        if request.to_string().len() > super::protocol::MAX_LINE_BYTES {
            return Ok(Err(BackendError::Transient(
                "EngineHost request exceeds 64 KiB".into(),
            )));
        }
        let reply = self
            .process
            .exchange(&request)
            .map_err(|error| (id, error))?;
        let accepted = reply["ev"] == command;
        let generation = if accepted && command == "replay-start" {
            self.generation
                .checked_add(1)
                .ok_or_else(|| (id, invalid("EngineHost generations exhausted")))?
        } else {
            self.generation
        };
        correlate(&reply, id, generation).map_err(|error| (id, error))?;
        if accepted {
            self.generation = generation;
            self.last_mutation = id;
            if command == "replay-start" && !reply["capture_stage"].is_null()
                && reply["capture_stage"] != "recording"
            {
                return Ok(Err(BackendError::Transient(
                    "capture-source-not-ready: stage=source-ready EngineHost acknowledged start before capture was ready.".into(),
                )));
            }
            Ok(Ok(id))
        } else if reply["ev"] == "error" {
            let code = reply["code"]
                .as_str()
                .ok_or_else(|| (id, invalid("Missing EngineHost error code")))?;
            if matches!(
                code,
                "invalid-request-id" | "duplicate-or-old-request" | "stale-generation"
            ) {
                return Err((
                    id,
                    invalid(format!("EngineHost rejected request fence: {code}")),
                ));
            }
            self.last_mutation = id;
            Ok(Err(host_error(&reply)))
        } else {
            Err((id, invalid(format!("Expected EngineHost {command} reply"))))
        }
    }

    fn capabilities(&mut self) -> io::Result<Value> {
        let mut reply = self.process.exchange(&json!({"cmd": "caps"}))?;
        let caps = &reply["caps"];
        if reply["ev"] != "caps" || !caps.is_object() {
            return Err(invalid("Expected EngineHost caps reply"));
        }
        self.audio_caps = audio::capabilities(caps);
        Ok(reply["caps"].take())
    }

    fn audio_catalog(&mut self) -> io::Result<Result<Vec<AudioEntry>, BackendError>> {
        let caps = audio::capabilities(&self.capabilities()?);
        if !caps.endpoints && !caps.applications {
            return Ok(Err(BackendError::Unsupported));
        }
        let id = self.next_id()?;
        let reply = self.process.exchange(&json!({"cmd": "audio-catalog", "id": id}))?;
        correlate(&reply, id, self.generation)?;
        match reply["ev"].as_str() {
            Some("audio-catalog") => Ok(audio::catalog(&reply["entries"], &caps)),
            Some("error") => Ok(Err(host_error(&reply))),
            _ => Err(invalid("Expected EngineHost audio-catalog reply")),
        }
    }

    fn status(&mut self) -> io::Result<Value> {
        let id = self.next_id()?;
        let reply = self.process.exchange(&json!({"cmd": "status", "id": id}))?;
        correlate(&reply, id, self.generation)?;
        if reply["ev"] != "status"
            || reply["pid"] != self.process.identity().0
            || reply["lastRequestId"] != self.last_mutation
            || !reply["replay"].is_object()
        {
            return Err(invalid(
                "Expected EngineHost status for this child and request fence",
            ));
        }
        Ok(reply)
    }

    fn poll(&mut self, organize_by_game: bool, outcomes: &EventSink) -> io::Result<()> {
        self.process.check()?;
        if self.sink.is_some() {
            self.observe_status(organize_by_game, outcomes)?;
        }
        Ok(())
    }

    fn observe_status(
        &mut self,
        organize_by_game: bool,
        outcomes: &EventSink,
    ) -> io::Result<()> {
        let reply = self.status()?;
        let replay = &reply["replay"];
        if let Some(event) = self.observe_save(replay, organize_by_game, outcomes)? {
            outcomes(event);
        }
        self.publish_recordings(outcomes);
        let state = replay["state"]
            .as_str()
            .ok_or_else(|| invalid("Missing EngineHost replay state"))?;
        match state {
            // libobs can report an inactive encoder while the output starts.
            // The host applies the health grace period and reports faults.
            "active" | "inactive" | "waiting-for-hook" | "paused" => {}
            "faulted" => {
                let fault = replay["fault"].as_str().unwrap_or("EngineHost replay faulted");
                if fault.starts_with("capture-source-lost: ") {
                    return Err(io::Error::other(BackendError::Transient(fault.into())));
                }
                return Err(io::Error::other(fault.to_owned()));
            }
            _ => {
                return Err(invalid(format!(
                    "Unexpected EngineHost replay state: {state}"
                )))
            }
        }
        self.report_pause(state == "paused");
        if self.state.as_deref() != Some(state) {
            if state == "waiting-for-hook" {
                outcomes(Event::Diagnostic(
                    "Replay is waiting for a game hook".into(),
                ));
            }
            self.state = Some(state.into());
        }
        if let Some((config, expected_codec)) = &mut self.effective {
            let codec = replay["codec"].as_str().filter(|codec| {
                ["h264", "hevc", "av1"].contains(codec)
            });
            if config.config.codec.as_deref() != codec {
                config.config.codec = codec.map(str::to_owned);
                config.adjusted.retain(|&key| key != "codec");
                if codec.is_some_and(|codec| codec != expected_codec) {
                    config.adjusted.push("codec");
                }
                if let Some(sink) = &self.sink {
                    sink(Event::CaptureEffective(Some(config.clone())));
                }
            }
        }
        let audio = effective_audio(replay)?;
        let modern = replay["audio"]["recordingMode"].is_string();
        let fallback = replay["audioFallback"].as_str().filter(|code| code.len() <= 64);
        let runtime_notice = fallback.and_then(audio::runtime_fallback_notice);
        let fallback_changed = self.audio_fallback.as_deref() != fallback;
        if self.audio.as_ref() != Some(&audio) || fallback_changed {
            let summary = format!("Effective Windows audio plan: {:?}", audio.0);
            outcomes(Event::Diagnostic(summary.chars().take(1000).collect()));
            if let Some(reason) = audio.1.filter(|_| {
                if runtime_notice.is_some() { fallback_changed } else { self.effective.is_none() }
            }) {
                outcomes(Event::AudioDegraded { reason });
            }
            // The configured fixed mode is already published by the supervisor.
            // A merged microphone cannot be represented as a distinct TrackRole.
            let has_app_slots = replay["audio"]["recordingMode"] == "individual"
                && matches!(&audio.0, AudioPlan::Tracks(tracks) if tracks.iter()
                    .any(|track| matches!(track.role, TrackRole::Application(_))));
            let unexpected_fallback = fallback.is_some() && self.audio_caps.per_app;
            let changed = !modern || has_app_slots || unexpected_fallback || runtime_notice.is_some()
                || (fallback_changed && self.audio_fallback.is_some())
                || self.audio.as_ref().is_some_and(|old| old != &audio);
            if let Some(sink) = self.sink.as_ref().filter(|_| changed) {
                let notice = fallback.map(|code| {
                    runtime_notice.unwrap_or_else(|| {
                        if modern {
                            audio::mode_fallback_notice(code)
                        } else {
                            audio::fallback_notice(code).unwrap_or(code)
                        }
                    }).to_owned()
                });
                sink(Event::AudioPlanChanged {
                    plan: audio.0.clone(),
                    fallback: notice,
                });
            }
            self.audio_fallback = fallback.map(str::to_owned);
            self.audio = Some(audio);
        }
        if let Some(sink) = &self.sink {
            let mic = replay["preferredMicrophoneAvailable"].as_bool();
            if self.preferred_microphone_available != mic {
                if mic == Some(false) {
                    sink(Event::DynamicAudio(contracts::DynamicAudioEvent::Degraded {
                        reason: "PreferredMicrophoneUnavailable",
                    }));
                }
                self.preferred_microphone_available = mic;
            }
            let output_changes = replay["defaultOutputChanges"].as_u64().unwrap_or(0);
            if output_changes > self.default_output_changes {
                sink(Event::DynamicAudio(contracts::DynamicAudioEvent::Degraded {
                    reason: "DefaultOutputChanged",
                }));
            }
            self.default_output_changes = output_changes;
            if let Some(apps) = replay["audio"]["overflow"].as_array() {
                for app in apps.iter().skip(self.reported_audio_overflow) {
                    if let Some(name) = app.as_str() {
                        sink(Event::DynamicAudio(DynamicAudioEvent::Overflow { name: name.to_owned() }));
                    }
                }
                self.reported_audio_overflow = apps.len();
            }
            if self.audio_caps.catalog_changes {
                if let Some(revision) = reply["audioCatalogRevision"].as_u64() {
                    if self.audio_catalog_revision.replace(revision) != Some(revision) {
                        sink(Event::AudioCatalogChanged);
                    }
                }
            }
            if self.audio_caps.meters {
                if let Some(meters) = audio::meters(&replay["audioMeters"]) {
                    sink(Event::AudioMeters(meters));
                }
            }
        }
        Ok(())
    }

    fn report_pause(&mut self, paused: bool) {
        if self.paused != paused {
            self.paused = paused;
            if let Some(sink) = &self.sink {
                sink(Event::PauseChanged(paused));
            }
        }
    }

    fn observe_save(
        &mut self,
        replay: &Value,
        organize_by_game: bool,
        outcomes: &EventSink,
    ) -> io::Result<Option<Event>> {
        let Some(id) = self.pending else {
            return Ok(None);
        };
        let save = &replay["save"];
        if save["id"] != id {
            return Err(invalid("EngineHost status lost the accepted save record"));
        }
        let event = match save["state"].as_str() {
            Some("pending") => return Ok(None),
            Some("completed") => match finalized_path(save, organize_by_game, outcomes) {
                Ok(path) => Event::ClipSaved {
                    path,
                    ts: SystemTime::now(),
                },
                Err(error) => Event::Failed(BackendError::Transient(error.to_string())),
            },
            Some("failed") => Event::Failed(host_error(&save["error"])),
            Some("unknown-result") => {
                self.save_fenced = true;
                Event::Failed(BackendError::UnknownResult {
                    id,
                    reason: host_error(&save["error"]).to_string(),
                })
            }
            _ => return Err(invalid("Invalid EngineHost save result")),
        };
        self.pending = None;
        Ok(Some(event))
    }

    fn publish_recordings(&mut self, outcomes: &EventSink) {
        // Core drains accepted replay saves on quit. Deliver their results
        // before recording events that share the same publication path.
        if self.pending.is_none() {
            self.completed_recordings.drain(..).for_each(outcomes.as_ref());
        }
    }

    fn report_loss(&mut self, reason: &io::Error, outcomes: &EventSink) {
        if let Some(id) = self.pending.take() {
            outcomes(Event::Failed(unknown(id, reason)));
        }
        self.publish_recordings(outcomes);
        outcomes(Event::Diagnostic(format!("EngineHost: {reason}")));
    }
}

fn correlate(reply: &Value, id: i64, generation: i64) -> io::Result<()> {
    if reply["id"] != id || reply["generation"] != generation {
        return Err(invalid(format!(
            "EngineHost reply does not match request {id}, generation {generation}"
        )));
    }
    Ok(())
}

fn invalid(reason: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason.into())
}

fn unknown(id: i64, reason: &io::Error) -> BackendError {
    BackendError::UnknownResult {
        id,
        reason: reason.to_string(),
    }
}

fn host_error(reply: &Value) -> BackendError {
    let code = reply["code"].as_str().unwrap_or("engine-host-error");
    match code {
        "replay-disabled" => BackendError::NotRunning,
        "unsupported" => BackendError::Unsupported,
        _ => {
            let detail = reply["detail"].as_str();
            let message = if reply["stage"] == "source-ready" {
                format!("{code}: stage=source-ready {}", detail.unwrap_or_default())
            } else {
                detail.map_or_else(|| code.into(), |detail| format!("{code}: {detail}"))
            };
            BackendError::Transient(message)
        }
    }
}

fn apply_audio_plan(settings: &mut Value, audio: &AudioPlan) -> Result<(), BackendError> {
    let AudioPlan::Tracks(tracks) = audio else {
        return Ok(());
    };
    let mut system = false;
    let mut microphone = None;
    let mut applications = Vec::new();
    for track in tracks {
        let number = track.number.get();
        if number > 6 {
            return Err(BackendError::Transient(
                "Windows replay supports tracks 1 through 6".into(),
            ));
        }
        match &track.role {
            TrackRole::System => system = true,
            TrackRole::Microphone => microphone = Some(number),
            TrackRole::Application(app) => {
                applications.push(json!({"executable": app.0, "track": number}))
            }
        }
    }
    settings["audioRoutingMode"] = json!("advanced");
    settings["separateAudioTracks"] = json!(false);
    settings["captureSystemAudio"] = json!(system);
    settings["captureMicrophone"] = json!(microphone.is_some());
    settings["advancedMicrophoneTrack"] = json!(microphone.unwrap_or(1));
    settings["processAudioRoutes"] = json!(applications);
    Ok(())
}

fn effective_audio(replay: &Value) -> io::Result<(AudioPlan, Option<AudioDegradation>)> {
    let audio = &replay["audio"];
    let plan = match audio["mode"].as_str() {
        Some("mixed") => AudioPlan::Mixed,
        Some("tracks") => {
            let tracks = audio["tracks"]
                .as_array()
                .ok_or_else(|| invalid("Missing effective Windows audio tracks"))?;
            AudioPlan::Tracks(
                tracks
                    .iter()
                    .map(|track| {
                        let number = track["number"]
                            .as_u64()
                            .filter(|n| (1..=6).contains(n))
                            .and_then(|n| NonZeroU8::new(n as u8))
                            .ok_or_else(|| invalid("Invalid Windows audio track number"))?;
                        let role = match track["role"].as_str() {
                            Some("system") => TrackRole::System,
                            Some("microphone") => TrackRole::Microphone,
                            Some(category @ ("game" | "chat" | "music")) => {
                                TrackRole::Application(AppIdentity(category.into()))
                            }
                            Some("application") => TrackRole::Application(AppIdentity(
                                track["executable"]
                                    .as_str()
                                    .ok_or_else(|| invalid("Missing Windows app audio identity"))?
                                    .into(),
                            )),
                            _ => return Err(invalid("Invalid Windows audio track role")),
                        };
                        Ok(AudioTrack { number, role })
                    })
                    .collect::<io::Result<Vec<_>>>()?,
            )
        }
        _ => return Err(invalid("Missing effective Windows audio plan")),
    };
    let reason = match replay["audioFallback"].as_str() {
        Some("NoFreeSystemTrack") => Some(AudioDegradation::TrackLimit { max: 6 }),
        Some("UnsupportedWindowsVersion" | "SourceUnavailable") => {
            Some(AudioDegradation::PerAppUnavailable)
        }
        Some(code) if audio::runtime_fallback_notice(code).is_some() => {
            Some(AudioDegradation::PerAppUnavailable)
        }
        _ => None,
    };
    Ok((plan, reason))
}

fn finalized_path(
    save: &Value,
    organize_by_game: bool,
    outcomes: &EventSink,
) -> io::Result<PathBuf> {
    let source = PathBuf::from(
        save["path"]
            .as_str()
            .ok_or_else(|| invalid("Missing finalized capture path"))?,
    );
    if !source.is_absolute()
        || !source
            .metadata()
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0)
    {
        return Err(invalid(format!(
            "Finalized capture is unavailable: {}",
            source.display()
        )));
    }
    if let Err(error) = audio::finalize_tracks(&source, &save["audioTitles"]) {
        outcomes(Event::Diagnostic(format!("Windows audio track metadata could not be saved: {error}")));
    }
    if organize_by_game {
        if let Some(folder) = save["gameExecutable"].as_str().and_then(game_folder) {
            match route_clip(&source, &folder) {
                Ok(path) => return Ok(path),
                Err(error) => {
                    outcomes(Event::Diagnostic(format!("Replay routing failed: {error}")))
                }
            }
        }
    }
    Ok(source)
}

fn game_folder(executable: &str) -> Option<String> {
    let filename = executable.rsplit(['/', '\\']).next()?;
    let name = Path::new(filename).file_stem()?.to_str()?;
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(80)
        .collect();
    let safe = safe.trim_matches([' ', '.']);
    let device = safe.split('.').next()?.to_ascii_uppercase();
    let numbered_device = ["COM", "LPT"].iter().any(|prefix| {
        device.strip_prefix(prefix).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    if safe.is_empty()
        || numbered_device
        || matches!(device.as_str(), "CON" | "NUL" | "AUX" | "PRN")
    {
        Some("Game".into())
    } else {
        Some(safe.into())
    }
}

fn route_clip(source: &Path, folder: &str) -> io::Result<PathBuf> {
    let parent = source
        .parent()
        .ok_or_else(|| invalid("Missing replay directory"))?;
    let file = source
        .file_name()
        .ok_or_else(|| invalid("Missing replay file name"))?;
    let directory = parent.join(folder);
    std::fs::create_dir_all(&directory)?;
    for index in 1..=100 {
        let destination = if index == 1 {
            directory.join(file)
        } else {
            let mut name = source.file_stem().unwrap_or(file).to_os_string();
            name.push(format!("_{index}"));
            if let Some(extension) = source.extension() {
                name.push(".");
                name.push(extension);
            }
            directory.join(name)
        };
        match move_clip(source, &destination) {
            Ok(()) => return Ok(destination),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "No available replay destination",
    ))
}

#[cfg(windows)]
fn move_clip(source: &Path, destination: &Path) -> io::Result<()> {
    use crate::win_security::wide;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let source = wide(source.as_os_str())?;
    let destination = wide(destination.as_os_str())?;
    // SAFETY: both paths are nul-terminated. Zero flags prohibit replacing
    // an existing file or emulating a cross-volume move with copy and delete.
    if unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
fn move_clip(source: &Path, destination: &Path) -> io::Result<()> {
    // The production adapter runs on Windows. Exercise non-replacing moves
    // over real fixture files on Unix.
    std::fs::hard_link(source, destination)?;
    if let Err(error) = std::fs::remove_file(source) {
        let _ = std::fs::remove_file(destination);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
