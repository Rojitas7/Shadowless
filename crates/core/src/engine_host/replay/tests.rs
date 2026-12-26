use super::*;
use contracts::{AudioMode, RecoveryPolicy, Separation, State, Supervisor};
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

const WAIT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Pipe {
    launches: u32,
    requests: Vec<(u32, Value)>,
    dropped: Vec<u32>,
    broken: bool,
    lose_save_reply: bool,
    wrong_generation: bool,
    save_result: Option<Value>,
    fail_stop: bool,
    active_codec: Option<String>,
    audio_extensions: bool,
    old_windows: bool,
    process_source_missing: bool,
    audio_readback: Option<Value>,
    audio_fallback: Option<&'static str>,
    start_stage: Option<&'static str>,
    capture_fault: Option<&'static str>,
    recording_path: Option<PathBuf>,
    fail_recording_stop: bool,
    omit_recording_receipt: bool,
    lose_recording_stop_reply: bool,
    reject_pause: bool,
    pause_unavailable: bool,
    replay_on_stop: Option<PathBuf>,
}

struct FakeSpawner(Arc<Mutex<Pipe>>);

struct FakeChild {
    pipe: Arc<Mutex<Pipe>>,
    pid: u32,
    generation: i64,
    last_mutation: i64,
    active: bool,
    save: Option<i64>,
    recording: bool,
    paused: bool,
    recording_stop: Option<Value>,
}

impl ProcessSpawner for FakeSpawner {
    type Process = FakeChild;

    fn spawn(&mut self) -> io::Result<FakeChild> {
        let mut pipe = self.0.lock().unwrap();
        pipe.launches += 1;
        pipe.broken = false;
        pipe.save_result = None;
        Ok(FakeChild {
            pipe: self.0.clone(),
            pid: pipe.launches,
            generation: 0,
            last_mutation: 0,
            active: false,
            save: None,
            recording: false,
            paused: false,
            recording_stop: None,
        })
    }
}

impl HostProcess for FakeChild {
    fn identity(&self) -> (u32, &str) {
        (self.pid, "fake")
    }

    fn check(&mut self) -> io::Result<()> {
        if self.pipe.lock().unwrap().broken {
            Err(io::ErrorKind::BrokenPipe.into())
        } else {
            Ok(())
        }
    }

    fn exchange(&mut self, request: &Value) -> io::Result<Value> {
        self.check()?;
        let mut pipe = self.pipe.lock().unwrap();
        pipe.requests.push((self.pid, request.clone()));
        let cmd = request["cmd"].as_str().unwrap();
        if cmd == "caps" {
            let process_audio = !pipe.old_windows && !pipe.process_source_missing;
            return Ok(json!({"ev": "caps", "caps": {
                "processAudio": process_audio, "tracks": 6, "gameCapture": true,
                "processAudioAvailability": if pipe.old_windows { "UnsupportedWindowsVersion" }
                    else if pipe.process_source_missing { "SourceUnavailable" } else { "Available" },
                "separateMic": true, "replay": true, "recording": true,
                "recordingProtocol": pipe.recording_path.as_ref().map(|_| 1),
                "pause": pipe.recording_path.is_some() && !pipe.pause_unavailable,
                "monitorCaptureMethod": "wgc",
                "audioRouting": if pipe.audio_extensions {
                    json!({"endpoints": true, "applications": true, "catalogChanges": true,
                        "meters": true, "liveLevels": true, "liveDevices": true})
                } else { Value::Null },
            }}));
        }

        let id = request["id"].as_i64().unwrap();
        if cmd == "audio-catalog" {
            assert!(pipe.audio_extensions);
            return Ok(json!({
                "ev": cmd, "id": id, "generation": self.generation, "entries": [
                    {"kind": "output", "id": "speaker", "label": "Speaker", "default": true},
                    {"kind": "application", "id": "first.exe", "label": "First", "default": false}
                ]
            }));
        }
        if cmd == "status" {
            let save = self.save.map(|id| {
                let mut save = pipe
                    .save_result
                    .clone()
                    .unwrap_or_else(|| json!({"state": "pending"}));
                save["id"] = json!(id);
                save
            });
            return Ok(json!({
                "ev": cmd, "id": id, "pid": self.pid, "generation": self.generation,
                "lastRequestId": self.last_mutation, "audioCatalogRevision": 1, "replay": {
                    "state": if !self.active { "stopped" } else if pipe.capture_fault.is_some() { "faulted" } else if self.paused { "paused" } else { "active" },
                    "recordingActive": self.recording,
                    "recording": self.recording_stop,
                    "fault": pipe.capture_fault,
                    "save": save, "audioFallback": pipe.audio_fallback.or_else(|| pipe.audio_readback.is_none().then_some("NoFreeSystemTrack")),
                    "codec": pipe.active_codec,
                    "audio": pipe.audio_readback.clone().unwrap_or_else(|| json!({"mode": "tracks", "tracks": [
                        {"number": 1, "role": "application", "executable": "first.exe"},
                        {"number": 6, "role": "microphone"}
                    ]})),
                    "audioMeters": [{"kind": "application", "id": "first.exe", "peak": 617}]
                }
            }));
        }

        assert_eq!(request["generation"], self.generation);
        assert!(id > self.last_mutation);
        self.last_mutation = id;
        if (cmd == "replay-stop" || cmd == "recording-set" && request["on"] == false) && self.recording {
            self.recording = false;
            self.paused = false;
            self.recording_stop = if pipe.omit_recording_receipt {
                None
            } else if pipe.fail_recording_stop {
                Some(json!({"id": id, "state": "failed", "error": {"code": "recording-stop-failed"}}))
            } else {
                Some(json!({"id": id, "state": "completed", "path": pipe.recording_path}))
            };
            if pipe.lose_recording_stop_reply {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }
        match cmd {
            "replay-start" => {
                assert!(!self.active);
                self.generation += 1;
                self.active = true;
                if request["mode"] == "recording" {
                    assert!(pipe.recording_path.is_some());
                    self.recording = true;
                }
                self.recording_stop = None;
            }
            "replay-save" => {
                assert!(self.active);
                self.save = Some(id);
                pipe.save_result = None;
                if pipe.lose_save_reply {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
            }
            "replay-audio-update" => {
                assert!(self.active && pipe.audio_extensions);
            }
            "capture-overlays" => assert!(self.active),
            "recording-set" => {
                assert!(self.active && pipe.recording_path.is_some());
                self.recording = request["on"].as_bool().unwrap();
                if self.recording {
                    self.recording_stop = None;
                }
            }
            "recording-pause" => {
                assert!(self.active && self.recording);
                if pipe.reject_pause {
                    return Ok(json!({"ev": "error", "id": id, "generation": self.generation,
                        "code": "recording-pause-failed"}));
                }
                self.paused = request["paused"].as_bool().unwrap();
            }
            "replay-stop" => {
                self.active = false;
                if let Some(path) = pipe.replay_on_stop.take() {
                    pipe.save_result = Some(json!({"state": "completed", "path": path}));
                }
                if pipe.save_result.is_none() {
                    pipe.save_result =
                        Some(json!({"state": "failed", "error": {"code": "replay-stopped"}}));
                }
                if pipe.fail_stop {
                    return Ok(
                        json!({"ev": "error", "id": id, "generation": self.generation, "code": "replay-stop-failed"}),
                    );
                }
            }
            _ => panic!("Unexpected command {cmd}"),
        }
        let generation = self.generation + i64::from(pipe.wrong_generation);
        let mut reply = json!({"ev": cmd, "id": id, "generation": generation});
        if cmd == "replay-start" && pipe.start_stage.is_some() {
            reply["capture_stage"] = json!(pipe.start_stage);
        }
        Ok(reply)
    }

    fn shutdown(&mut self) {}
}

#[test]
fn capture_overlay_launch_and_live_edit_reach_engine_host_in_one_generation() {
    let mut fixture = Fixture::new(false);
    let mut scene = contracts::OverlayScene {
        enabled: true,
        layers: vec![contracts::OverlayLayer {
            id: "logo".into(), path: fixture.dir.join("team logo.gif").to_string_lossy().into(),
            enabled: true, x: 0.1, y: 0.15, width: 0.3, height: 0.25, opacity: 80,
        }],
        ..Default::default()
    };
    let config = CaptureConfig { overlays: Some(scene.clone()), ..Default::default() };
    fixture.backend.start_configured(CaptureMode::Replay, &AudioPlan::Mixed, &config).unwrap();
    scene.enabled = false;
    fixture.backend.update_overlays(&scene).unwrap();
    let pipe = fixture.wire.lock().unwrap();
    let start = &pipe.requests.iter().find(|(_, row)| row["cmd"] == "replay-start").unwrap().1["settings"];
    assert_eq!(start["captureOverlaysEnabled"], true);
    assert_eq!(start["captureOverlays"][0]["filePath"], scene.layers[0].path);
    assert_eq!(start["captureOverlays"][0]["width"], 0.3);
    let update = &pipe.requests.iter().find(|(_, row)| row["cmd"] == "capture-overlays").unwrap().1;
    assert_eq!(update["generation"], 1);
    assert_eq!(update["enabled"], false);
    assert_eq!(update["layers"], start["captureOverlays"]);
}

#[test]
fn configured_windows_mic_keeps_simple_audio_and_sends_every_control() {
    let mut fixture = Fixture::new(false);
    let mut settings = crate::Settings::default();
    for (key, value) in [
        ("system_audio", "off"), ("mic", "on"),
        ("output_device", "speakers"), ("input_device", "headset"),
        ("system_gain", "81"), ("system_mute", "on"),
        ("mic_gain", "62"), ("mic_mute", "on"), ("mic_boost_db", "7"),
        ("audio_codec", "opus"), ("audio_bitrate_kbps", "128"),
    ] {
        settings.set(key, value).unwrap();
    }
    let requested = AudioConfig { mode: AudioMode::Single, ..settings.requested_audio(&AudioPlan::Mixed) };
    let effective = fixture.backend.resolve_audio(&requested, &fixture.backend.capabilities());
    assert_eq!(effective.config.plan, AudioPlan::Mixed);
    let capture = CaptureConfig { audio: Some(effective.config), ..Default::default() };
    fixture.backend.start_configured(CaptureMode::Replay, &AudioPlan::Mixed, &capture).unwrap();
    let pipe = fixture.wire.lock().unwrap();
    let start = &pipe.requests.iter().find(|(_, row)| row["cmd"] == "replay-start").unwrap().1["settings"];
    let expected = json!({
        "audioRoutingMode": "simple", "separateAudioTracks": false,
        "captureSystemAudio": false, "captureMicrophone": true,
        "systemAudioDeviceId": "speakers", "microphoneDeviceId": "headset",
        "systemAudioVolume": 81, "systemAudioMuted": true,
        "microphoneVolume": 62, "microphoneMuted": true, "microphoneBoostDb": 7,
        "audioCodec": "opus", "audioBitrateKbps": 128,
    });
    for (key, value) in expected.as_object().unwrap() {
        assert_eq!(&start[key], value, "{key}");
    }
}

#[test]
fn configured_mode_launches_the_same_audio_policy_for_all_capture_outputs() {
    for (old_windows, source_missing) in [(false, false), (true, false), (false, true)] {
        let per_app = !old_windows && !source_missing;
        for mode in AudioMode::ALL {
            for mic in [false, true] {
                let mut fixture = Fixture::new(false);
                fixture.recording_fixture();
                {
                    let mut wire = fixture.wire.lock().unwrap();
                    wire.old_windows = old_windows;
                    wire.process_source_missing = source_missing;
                }
                // A conflicting compatibility view cannot override the mode or separation.
                let requested = AudioConfig {
                    mode,
                    system_enabled: Some(true),
                    mic_enabled: Some(mic),
                    explicit_routes: true,
                    windows_routing: Some(contracts::WindowsAudioRouting {
                        advanced: true, separate_game: true, microphone_track: 6, ..Default::default()
                    }),
                    ..AudioConfig::default()
                };
                let title_list = |fallback| {
                    let mut titles = match (mode, fallback) {
                        (AudioMode::Single, _) => vec!["Mixed audio"],
                        (AudioMode::Groups, false) => vec!["PC", "Game", "Chat", "Music"],
                        (AudioMode::Individual, false) => vec!["PC (other)"],
                        _ => vec!["PC"],
                    };
                    if mic && mode != AudioMode::Single {
                        titles.push("Microphone");
                    }
                    titles
                };
                let caps = fixture.backend.capabilities();
                assert!(caps.separate_mic);
                let effective = fixture.backend.resolve_audio(&requested, &caps);
                assert_eq!(effective.config.mode, mode);
                assert_eq!(effective.config.track_names.iter().map(|(_, title)| title.as_str()).collect::<Vec<_>>(),
                    title_list(!per_app));
                let requires_source = matches!(mode, AudioMode::Groups | AudioMode::Individual);
                assert_eq!(!effective.fallback.is_empty(), !per_app && requires_source);
                // The player is excluded by default, so every mode uses the per-app complement where available.
                assert_eq!(effective.config.isolate_apps, per_app);
                let capture = CaptureConfig { audio: Some(effective.config.clone()), ..Default::default() };
                for (capture_mode, wire_mode) in [(CaptureMode::Replay, Value::Null),
                    (CaptureMode::Recording, json!("recording")), (CaptureMode::RecordingWithReplay, json!("both"))]
                {
                    fixture.backend.start_configured(capture_mode, &effective.config.plan, &capture).unwrap();
                    {
                        let wire = fixture.wire.lock().unwrap();
                        let launch = &wire.requests.iter().rev().find(|(_, row)| row["cmd"] == "replay-start").unwrap().1;
                        assert_eq!(launch["mode"], wire_mode);
                        let settings = &launch["settings"];
                        assert_eq!(settings["audioRoutingMode"], "simple");
                        assert_eq!(settings["separateAudioTracks"], false);
                        assert_eq!(settings["captureSystemAudio"], true);
                        assert_eq!(settings["captureMicrophone"], mic);
                        assert!(settings["processAudioRoutes"].is_null());
                        let audio = &launch["recordingAudio"];
                        assert_eq!(audio["needsProcessAudio"], true);
                        assert_eq!(audio["requested"]["mode"], mode.as_str());
                        assert_eq!(audio["fallback"]["mode"], if mode == AudioMode::Individual { "dual" } else { mode.as_str() });
                        for (key, fallback) in [("requested", false), ("fallback", true)] {
                            assert_eq!(audio[key]["tracks"].as_array().unwrap().iter()
                                .map(|track| track["title"].as_str().unwrap()).collect::<Vec<_>>(), title_list(fallback));
                        }
                    }
                    fixture.backend.stop_with_events().unwrap();
                }
            }
        }
    }
}

#[test]
fn groups_launch_only_allocates_separated_buses_and_carries_migration_classification() {
    let mut fixture = Fixture::new(false);
    let config = AudioConfig {
        mode: AudioMode::Groups,
        system_enabled: Some(true),
        mic_enabled: Some(true),
        separate: Separation { game: true, chat: false, music: true, mic: false },
        apps: contracts::AppAudioPreferences {
            selected_game: Some("Racing".into()),
            rules: vec![contracts::AudioRule { pattern: "Custom".into(), exact: true, group: contracts::AppAudioGroup::Music }],
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(config.apps.classify("discord").0, contracts::AppAudioGroup::Chat);
    assert_eq!(config.apps.classify("Racing").0, contracts::AppAudioGroup::Game);
    assert_eq!(config.apps.classify("unrecognized").0, contracts::AppAudioGroup::Pc);
    fixture.backend.start_configured(CaptureMode::Replay, &config.plan, &CaptureConfig {
        audio: Some(config.clone()), ..Default::default()
    }).unwrap();
    let wire = fixture.wire.lock().unwrap();
    let launch = &wire.requests.iter().find(|(_, row)| row["cmd"] == "replay-start").unwrap().1;
    let policy = &launch["recordingAudio"];
    assert_eq!(policy["requested"]["tracks"], json!([
        {"kind":"system", "title":"PC"}, {"kind":"game", "title":"Game"}, {"kind":"music", "title":"Music"}
    ]));
    assert_eq!(policy["fallback"]["tracks"], json!([{"kind":"system", "title":"PC"}]));
    assert_eq!(policy["rules"], json!([{"pattern":"Custom", "exact":true, "group":"music"}]));
    assert_eq!(policy["selectedGame"], "Racing");
    assert_eq!(launch["settings"]["captureMicrophone"], true);
}

#[test]
fn desktop_off_disables_app_mixers_and_keeps_a_merged_microphone() {
    let fixture = Fixture::new(false);
    for mode in AudioMode::ALL {
        let requested = AudioConfig {
            mode, system_enabled: Some(false), mic_enabled: Some(true),
            separate: Separation { mic: false, ..Default::default() }, ..Default::default()
        };
        let effective = fixture.backend.resolve_audio(&requested, &fixture.backend.capabilities());
        assert!(!effective.config.isolate_apps);
        let title = match mode {
            AudioMode::Single => "Mixed audio",
            AudioMode::Groups => "PC",
            _ => "Microphone",
        };
        assert_eq!(effective.config.track_names, vec![(NonZeroU8::MIN, title.into())]);
    }
}

#[test]
fn individual_readback_retains_slots_and_forwards_overflow_once() {
    let mut fixture = Fixture::new(false);
    let (sink, events) = mpsc::channel();
    fixture.backend.events(Arc::new(move |event| { let _ = sink.send(event); }));
    let mut readback = json!({"mode": "tracks", "recordingMode": "individual", "tracks": [
        {"number": 1, "role": "system", "title": "PC (other)"},
        {"number": 2, "role": "microphone", "title": "Microphone"}
    ]});
    fixture.wire.lock().unwrap().audio_readback = Some(readback.clone());
    let config = AudioConfig { mode: AudioMode::Individual, mic_enabled: Some(true), ..Default::default() };
    fixture.backend.start_configured(CaptureMode::Replay, &config.plan, &CaptureConfig {
        audio: Some(config.clone()), ..Default::default()
    }).unwrap();

    // Let the configured fixed layout reach the worker before any app joins.
    event_matching(&fixture.events, |event| matches!(event, Event::Diagnostic(message)
        if message.starts_with("Effective Windows audio plan")));
    for (index, name) in ["first", "second", "third", "fourth"].iter().enumerate() {
        readback["tracks"].as_array_mut().unwrap().push(json!({
            "number": index + 3, "role": "application", "executable": format!("{name}.exe"), "title": name
        }));
    }
    fixture.wire.lock().unwrap().audio_readback = Some(readback.clone());
    event_matching(&events, |event| matches!(event, Event::AudioPlanChanged { plan: AudioPlan::Tracks(tracks), fallback: None }
        if tracks.len() == 6 && tracks[2].role == TrackRole::Application(AppIdentity("first.exe".into()))));

    // First has exited. Its slot is preserved and further apps stay on PC.
    readback["overflow"] = json!(["Fifth"]);
    fixture.wire.lock().unwrap().audio_readback = Some(readback.clone());
    event_matching(&events, |event| *event == Event::DynamicAudio(DynamicAudioEvent::Overflow { name: "Fifth".into() }));
    readback["overflow"] = json!(["Fifth", "Sixth"]);
    fixture.wire.lock().unwrap().audio_readback = Some(readback);
    assert_eq!(events.recv_timeout(WAIT).unwrap(),
        Event::DynamicAudio(DynamicAudioEvent::Overflow { name: "Sixth".into() }));
}

#[test]
fn runtime_audio_fallback_changes_and_clears_on_a_configured_session() {
    let dir = tempfile::tempdir().unwrap();
    let wire = Arc::new(Mutex::new(Pipe {
        audio_readback: Some(json!({"mode": "tracks", "recordingMode": "groups", "tracks": [
            {"number": 1, "role": "system"}
        ]})),
        audio_fallback: Some("PcDeviceMix"),
        ..Pipe::default()
    }));
    let (send, outcomes) = mpsc::channel();
    let backend = ReplayBackend::new(
        FakeSpawner(wire.clone()),
        json!({"outputDirectory": dir.path()}),
        false,
        Arc::new(move |event| { let _ = send.send(event); }),
    ).unwrap();
    let supervisor = Supervisor::new(backend, RecoveryPolicy {
        max_attempts: 1, initial_delay: Duration::ZERO, max_delay: Duration::ZERO,
    });
    let events = supervisor.subscribe();
    supervisor.start_configured(CaptureMode::Replay, AudioPlan::Mixed, CaptureConfig {
        audio: Some(AudioConfig { mode: AudioMode::Groups, ..Default::default() }),
        ..Default::default()
    }).unwrap();

    let device_mix = "PC is recording the full device mix while Windows audio isolation recovers.";
    let exclusion = "PC audio is muted to keep an excluded application out while Windows audio isolation recovers.";
    for (code, notice) in [
        (Some("PcDeviceMix"), Some(device_mix)),
        (Some("PcMutedForExclusion"), Some(exclusion)),
        (None, None),
    ] {
        wire.lock().unwrap().audio_fallback = code;
        if code.is_some() {
            event_matching(&outcomes, |event| matches!(event,
                Event::AudioDegraded { reason: AudioDegradation::PerAppUnavailable }));
        }
        let has_expected_notice = |fallback: &[String]| {
            fallback.iter().any(|reason| reason == device_mix) == (notice == Some(device_mix))
                && fallback.iter().any(|reason| reason == exclusion) == (notice == Some(exclusion))
        };
        event_matching(&events, |event| matches!(event, Event::AudioEffective(Some(audio))
            if has_expected_notice(&audio.fallback)));
        assert!(has_expected_notice(&supervisor.audio_status().unwrap().effective.unwrap().fallback));
    }
    assert!(!outcomes.try_iter().any(|event| matches!(event, Event::AudioDegraded { .. })));
}

#[test]
fn engine_host_audio_extensions_are_capability_gated() {
    let mut fixture = Fixture::new(false);
    let caps = fixture.backend.audio_capabilities().unwrap();
    assert_eq!(caps.bitrate_kbps, Some(contracts::Range { min: 64, max: 512 }));
    assert!(!caps.endpoints && !caps.live_levels && !caps.meters);
    assert_eq!(fixture.backend.audio_catalog(), Err(BackendError::Unsupported));

    fixture.wire.lock().unwrap().old_windows = true;
    let requested = AudioConfig {
        mode: AudioMode::Groups,
        mic_enabled: Some(true),
        explicit_routes: true,
        plan: AudioPlan::Tracks(vec![
            AudioTrack { number: 1.try_into().unwrap(), role: TrackRole::System },
            AudioTrack { number: 2.try_into().unwrap(), role: TrackRole::Application(AppIdentity("game.exe".into())) },
            AudioTrack { number: 3.try_into().unwrap(), role: TrackRole::Microphone },
        ]),
        codec: Some("opus".into()),
        bitrate_kbps: Some(128),
        ..AudioConfig::default()
    };
    let base = fixture.backend.capabilities();
    let fallback = fixture.backend.resolve_audio(&requested, &base);
    assert!(matches!(fallback.config.plan, AudioPlan::Tracks(ref tracks) if tracks.len() == 2));
    assert_eq!(fallback.config.system_enabled, Some(true));
    assert_eq!(fallback.config.mic_enabled, Some(true));
    assert_eq!(fallback.fallback[0], "UnsupportedWindowsVersion");
    assert!(fallback.fallback[1].contains("Application audio is merged into PC"));

    let (sink, events) = mpsc::channel();
    fixture.backend.events(Arc::new(move |event| { let _ = sink.send(event); }));
    {
        let mut pipe = fixture.wire.lock().unwrap();
        pipe.old_windows = false;
        pipe.audio_extensions = true;
    }
    let caps = fixture.backend.audio_capabilities().unwrap();
    assert!(caps.endpoints && caps.applications && caps.live_levels && caps.live_devices && caps.meters);
    let rows = fixture.backend.audio_catalog().unwrap();
    assert_eq!((&*rows[0].id, rows[0].is_default, &*rows[1].id), ("speaker", true, "first.exe"));
    let effective = fixture.backend.resolve_audio(&requested, &fixture.backend.capabilities()).config;
    let capture = CaptureConfig { audio: Some(effective.clone()), ..Default::default() };
    let video = fixture.backend.start_configured(CaptureMode::Replay, &effective.plan, &capture)
        .unwrap().unwrap();
    assert_eq!(video.config.container.as_deref(), Some("mkv"));
    let mut after = effective.clone();
    after.output_device = Some("speaker".into());
    after.levels.mic_mute = Some(true);
    fixture.backend.update_audio(&effective, &after).unwrap();
    {
        let pipe = fixture.wire.lock().unwrap();
        let request = |cmd: &str| &pipe.requests.iter().find(|(_, row)| row["cmd"] == cmd).unwrap().1;
        let settings = &request("replay-start")["settings"];
        assert_eq!(settings["audioCodec"], "opus");
        assert_eq!(settings["audioBitrateKbps"], 128);
        assert_eq!(request("replay-start")["recordingAudio"]["requested"]["tracks"][4]["kind"], "microphone");
        let update = request("replay-audio-update");
        assert_eq!(update["generation"], 1);
        assert_eq!(update["settings"], json!({"systemAudioDeviceId": "speaker", "microphoneMuted": true}));
    }
    event_matching(&events, |event| matches!(event, Event::AudioPlanChanged { fallback: Some(notice), .. }
        if notice.contains("System audio is omitted because all six tracks are assigned")));
    event_matching(&events, |event| *event == Event::AudioCatalogChanged);
    event_matching(&events, |event| matches!(event, Event::AudioMeters(rows) if rows.len() == 1 && rows[0].peak == 617));
}

impl Drop for FakeChild {
    fn drop(&mut self) {
        self.pipe.lock().unwrap().dropped.push(self.pid);
    }
}

struct Fixture {
    dir: PathBuf,
    wire: Arc<Mutex<Pipe>>,
    backend: ReplayBackend,
    events: Receiver<Event>,
}

impl Fixture {
    fn new(organize: bool) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "shadowless-replay-{}-{id}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let wire = Arc::new(Mutex::new(Pipe::default()));
        let (outcomes, events) = mpsc::channel();
        let backend = ReplayBackend::new(
            FakeSpawner(wire.clone()),
            json!({"outputDirectory": dir}),
            organize,
            Arc::new(move |event| {
                let _ = outcomes.send(event);
            }),
        )
        .unwrap();
        Self {
            dir,
            wire,
            backend,
            events,
        }
    }

    fn complete(&self) -> PathBuf {
        std::fs::create_dir_all(&self.dir).unwrap();
        let path = self.dir.join("capture.mp4");
        std::fs::write(&path, b"fixture").unwrap();
        self.wire.lock().unwrap().save_result = Some(json!({
            "state": "completed", "gameExecutable": "C:\\Games\\Game.exe", "path": path
        }));
        path
    }

    fn recording_fixture(&self) -> PathBuf {
        std::fs::create_dir_all(&self.dir).unwrap();
        let path = self.dir.join("Recording_fixture.mp4");
        std::fs::write(&path, b"recording fixture").unwrap();
        self.wire.lock().unwrap().recording_path = Some(path.clone());
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.backend.stop();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn event_matching(events: &Receiver<Event>, matches: impl Fn(&Event) -> bool) -> Event {
    let deadline = Instant::now() + WAIT;
    loop {
        let event = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        if matches(&event) {
            return event;
        }
    }
}

#[test]
fn host_start_must_be_ready_when_it_reports_a_capture_stage() {
    let mut fixture = Fixture::new(false);
    fixture.wire.lock().unwrap().start_stage = Some("configured");
    let error = fixture.backend.start(CaptureMode::Replay, &AudioPlan::Mixed).unwrap_err();
    let health = crate::health::classify(&error);
    assert_eq!(health.kind, crate::health::Kind::CaptureInit);
    assert_eq!(health.stage, Some("source-ready"));
    assert_eq!(fixture.backend.save_clip(), Err(BackendError::NotRunning));
    fixture.backend.stop();

    fixture.wire.lock().unwrap().start_stage = Some("recording");
    fixture.backend.start(CaptureMode::Replay, &AudioPlan::Mixed).unwrap();
    fixture.backend.save_clip().unwrap();
}

#[test]
#[cfg(unix)]
fn core_replies_negotiate_recording_capabilities_from_the_host() {
    for (extension, pause, expected) in [
        (false, false, [false, false, false]),
        (true, false, [true, false, true]),
        (true, true, [true, true, true]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let pipe = Pipe {
            recording_path: extension.then(|| dir.path().join("recording.mp4")),
            pause_unavailable: !pause,
            ..Pipe::default()
        };
        let backend = ReplayBackend::new(
            FakeSpawner(Arc::new(Mutex::new(pipe))),
            json!({"outputDirectory": dir.path()}),
            false,
            Arc::new(drop),
        ).unwrap();
        crate::ipc::assert_recording_capability_replies(Box::new(backend), expected);
    }
}

#[test]
fn windows_standalone_recording_pauses_resumes_and_finalizes_on_stop() {
    let mut fixture = Fixture::new(false);
    let path = fixture.recording_fixture();
    let (send, events) = mpsc::channel();
    fixture.backend.events(Arc::new(move |event| { let _ = send.send(event); }));
    fixture.backend.start_configured(CaptureMode::Recording, &AudioPlan::Mixed, &Default::default()).unwrap();
    assert_eq!(fixture.backend.save_clip(), Err(BackendError::Unsupported));
    fixture.backend.set_paused(true).unwrap();
    event_matching(&events, |event| *event == Event::PauseChanged(true));
    fixture.backend.set_paused(false).unwrap();
    event_matching(&events, |event| *event == Event::PauseChanged(false));
    fixture.backend.set_paused(true).unwrap();

    let terminal = fixture.backend.stop_with_events().unwrap();
    assert!(matches!(&terminal[..], [Event::ClipSaved { path: saved, .. }] if *saved == path));
    assert!(fixture.backend.stop_with_events().unwrap().is_empty());
    assert!(!fixture.events.try_iter().any(|event| matches!(event, Event::ClipSaved { .. })));
}

#[test]
fn windows_combined_session_saves_replays_and_detaches_recording_independently() {
    let mut fixture = Fixture::new(false);
    let path = fixture.recording_fixture();
    let (send, events) = mpsc::channel();
    fixture.backend.events(Arc::new(move |event| { let _ = send.send(event); }));
    assert!(fixture.backend.capabilities().simultaneous_record_and_replay);
    fixture.backend.start(CaptureMode::RecordingWithReplay, &AudioPlan::Mixed).unwrap();
    fixture.backend.set_recording(true).unwrap();
    event_matching(&events, |event| *event == Event::RecordingChanged(true));
    assert_eq!(fixture.backend.set_paused(true), Err(BackendError::Unsupported));
    fixture.backend.save_clip().unwrap();
    let replay = fixture.complete();
    event_matching(&fixture.events, |event| matches!(event, Event::ClipSaved { path, .. } if *path == replay));

    fixture.backend.set_recording(false).unwrap();
    event_matching(&events, |event| *event == Event::RecordingChanged(false));
    event_matching(&fixture.events, |event| matches!(event, Event::ClipSaved { path: saved, .. } if *saved == path));
    fixture.backend.set_recording(false).unwrap();
    fixture.backend.save_clip().unwrap();
    assert!(fixture.backend.stop_with_events().unwrap().is_empty());
    assert!(!fixture.events.try_iter().any(|event| matches!(event, Event::ClipSaved { .. })));
}

#[test]
fn windows_old_host_rejects_recording_without_an_unsupported_wire_mutation() {
    let mut fixture = Fixture::new(false);
    assert!(!fixture.backend.capabilities().simultaneous_record_and_replay);
    for mode in [CaptureMode::Recording, CaptureMode::RecordingWithReplay] {
        assert_eq!(
            fixture.backend.start_configured(mode, &AudioPlan::Mixed, &Default::default()),
            Err(BackendError::Unsupported),
        );
    }
    assert!(!fixture.wire.lock().unwrap().requests.iter().any(|(_, request)| request["cmd"] == "replay-start"));
    fixture.backend.start(CaptureMode::Replay, &AudioPlan::Mixed).unwrap();
    assert_eq!(fixture.backend.set_paused(true), Err(BackendError::Unsupported));
    fixture.backend.save_clip().unwrap();
}

#[test]
fn windows_missing_or_failed_recording_receipt_fails_stop_without_publishing() {
    for missing in [false, true] {
        let mut fixture = Fixture::new(false);
        fixture.recording_fixture();
        {
            let mut pipe = fixture.wire.lock().unwrap();
            pipe.fail_recording_stop = !missing;
            pipe.omit_recording_receipt = missing;
        }
        fixture.backend.start(CaptureMode::Recording, &AudioPlan::Mixed).unwrap();
        let error = fixture.backend.stop_with_events().unwrap_err();
        if missing {
            assert!(matches!(error, BackendError::UnknownResult { .. }));
        } else {
            assert!(matches!(error, BackendError::Transient(reason) if reason == "recording-stop-failed"));
        }
        assert!(!fixture.events.try_iter().any(|event| matches!(event, Event::ClipSaved { .. })));
        assert_eq!(fixture.wire.lock().unwrap().dropped, [1]);
    }
}

#[test]
fn windows_rejected_pause_keeps_recording_running() {
    let mut fixture = Fixture::new(false);
    let path = fixture.recording_fixture();
    let (send, events) = mpsc::channel();
    fixture.backend.events(Arc::new(move |event| { let _ = send.send(event); }));
    fixture.backend.start(CaptureMode::Recording, &AudioPlan::Mixed).unwrap();
    fixture.wire.lock().unwrap().reject_pause = true;
    assert!(matches!(fixture.backend.set_paused(true), Err(BackendError::Transient(_))));
    assert!(!events.try_iter().any(|event| matches!(event, Event::PauseChanged(_))));
    let terminal = fixture.backend.stop_with_events().unwrap();
    assert!(matches!(&terminal[..], [Event::ClipSaved { path: saved, .. }] if *saved == path));
}

#[test]
fn windows_recording_can_work_without_the_pause_capability() {
    let mut fixture = Fixture::new(false);
    fixture.recording_fixture();
    fixture.wire.lock().unwrap().pause_unavailable = true;
    fixture.backend.start(CaptureMode::Recording, &AudioPlan::Mixed).unwrap();
    assert_eq!(fixture.backend.set_paused(true), Err(BackendError::Unsupported));
    assert!(!fixture.wire.lock().unwrap().requests.iter()
        .any(|(_, request)| request["cmd"] == "recording-pause"));
    assert_eq!(fixture.backend.stop_with_events().unwrap().len(), 1);
}

#[test]
fn windows_failed_detach_clears_recording_but_keeps_replay_running() {
    let mut fixture = Fixture::new(false);
    fixture.recording_fixture();
    let (send, events) = mpsc::channel();
    fixture.backend.events(Arc::new(move |event| { let _ = send.send(event); }));
    fixture.backend.start(CaptureMode::RecordingWithReplay, &AudioPlan::Mixed).unwrap();
    fixture.backend.set_recording(true).unwrap();
    fixture.wire.lock().unwrap().fail_recording_stop = true;
    assert!(matches!(fixture.backend.set_recording(false), Err(BackendError::Transient(_))));
    event_matching(&events, |event| *event == Event::RecordingChanged(false));
    fixture.backend.save_clip().unwrap();
    let replay = fixture.complete();
    // A still-pending replay completion may arrive during session shutdown.
    assert!(fixture.backend.stop_with_events().unwrap().is_empty());
    let published: Vec<_> = fixture.events.try_iter().filter_map(|event| match event {
        Event::ClipSaved { path, .. } => Some(path),
        _ => None,
    }).collect();
    assert_eq!(published, [replay]);
}

#[test]
fn windows_combined_stop_returns_the_replay_and_recording_settled_during_stop() {
    let mut fixture = Fixture::new(false);
    let recording = fixture.recording_fixture();
    fixture.backend.start(CaptureMode::RecordingWithReplay, &AudioPlan::Mixed).unwrap();
    fixture.backend.set_recording(true).unwrap();
    fixture.backend.save_clip().unwrap();
    let replay = fixture.dir.join("replay-on-stop.mp4");
    std::fs::write(&replay, b"fixture").unwrap();
    fixture.wire.lock().unwrap().replay_on_stop = Some(replay.clone());
    let terminal = fixture.backend.stop_with_events().unwrap();
    let clips: Vec<_> = terminal.into_iter().filter_map(|event| match event {
        Event::ClipSaved { path, .. } => Some(path),
        _ => None,
    }).collect();
    assert_eq!(clips, [replay, recording]);
    assert!(!fixture.events.try_iter().any(|event| matches!(event, Event::ClipSaved { .. })));
}

#[test]
fn windows_detach_publishes_an_already_accepted_replay_before_the_recording() {
    let mut fixture = Fixture::new(false);
    let recording = fixture.recording_fixture();
    fixture.backend.start(CaptureMode::RecordingWithReplay, &AudioPlan::Mixed).unwrap();
    fixture.backend.set_recording(true).unwrap();
    fixture.backend.save_clip().unwrap();
    fixture.backend.set_recording(false).unwrap();
    assert!(!fixture.events.try_iter().any(|event| matches!(event, Event::ClipSaved { .. })));
    let replay = fixture.complete();
    for expected in [replay, recording] {
        let event = event_matching(&fixture.events, |event| matches!(event, Event::ClipSaved { .. }));
        assert!(matches!(event, Event::ClipSaved { path, .. } if path == expected));
    }
}

#[test]
fn windows_lost_detach_reply_fences_the_child_and_leaves_the_file_unannounced() {
    let mut fixture = Fixture::new(false);
    let path = fixture.recording_fixture();
    fixture.backend.start(CaptureMode::RecordingWithReplay, &AudioPlan::Mixed).unwrap();
    fixture.backend.set_recording(true).unwrap();
    fixture.wire.lock().unwrap().lose_recording_stop_reply = true;
    assert!(matches!(fixture.backend.set_recording(false), Err(BackendError::UnknownResult { .. })));
    assert_eq!(fixture.backend.save_clip(), Err(BackendError::NotRunning));
    assert!(fixture.backend.stop_with_events().unwrap().is_empty());
    assert_eq!(fixture.wire.lock().unwrap().dropped, [1]);
    assert!(path.is_file());
    assert!(!fixture.events.try_iter().any(|event| matches!(event, Event::ClipSaved { .. })));
}

#[test]
fn typed_source_loss_reaches_capture_health_as_a_stall() {
    let mut fixture = Fixture::new(false);
    let (sender, receiver) = mpsc::channel();
    fixture.backend.events(Arc::new(move |event| { let _ = sender.send(event); }));
    fixture.backend.start(CaptureMode::Replay, &AudioPlan::Mixed).unwrap();
    fixture.wire.lock().unwrap().capture_fault = Some("capture-source-lost: stage=source-ready Display Capture stopped.");
    let event = event_matching(&receiver, |event| matches!(event, Event::Failed(_)));
    let Event::Failed(error) = event else { unreachable!() };
    let health = crate::health::classify(&error);
    assert_eq!(health.kind, crate::health::Kind::FramesStalled);
    assert_eq!(health.stage, Some("source-ready"));
}

#[test]
fn explicit_source_ready_error_survives_the_host_wire() {
    let error = host_error(&json!({"code": "capture-method-init-failed", "stage": "source-ready", "detail": "DXGI failed."}));
    let health = crate::health::classify(&error);
    assert_eq!(health.kind, crate::health::Kind::CaptureMethod);
    assert_eq!(health.stage, Some("source-ready"));
    assert!(health.detail.ends_with("DXGI failed."));
}

#[test]
fn acceptance_and_completion_are_distinct_and_route_once() {
    let mut fixture = Fixture::new(true);
    let caps = fixture.backend.capabilities();
    assert!(caps.game_capture && caps.per_app_audio && caps.separate_mic && caps.replay_in_ram);
    assert_eq!(caps.dynamic_audio_tracks, Some(6));
    assert!(!caps.simultaneous_record_and_replay);

    fixture
        .backend
        .start(CaptureMode::Replay, &AudioPlan::Mixed)
        .unwrap();
    fixture.backend.save_clip().unwrap();
    assert_eq!(
        fixture.backend.save_clip(),
        Err(BackendError::Transient("save-pending".into()))
    );
    event_matching(&fixture.events, |event| {
        matches!(
            event,
            Event::AudioDegraded {
                reason: AudioDegradation::TrackLimit { max: 6 }
            }
        )
    });
    // Keep the existing capture intact and publish the collision-free path once.
    let game = fixture.dir.join("Game");
    std::fs::create_dir_all(&game).unwrap();
    std::fs::write(game.join("capture.mp4"), b"existing").unwrap();
    let source = fixture.complete();
    let final_path = game.join("capture_2.mp4");
    let finished = event_matching(&fixture.events, |event| {
        matches!(event, Event::ClipSaved { .. })
    });
    assert!(matches!(finished, Event::ClipSaved { path, .. } if path == final_path));
    assert!(!source.exists());
    assert_eq!(std::fs::read(&final_path).unwrap(), b"fixture");
    assert_eq!(
        std::fs::read(game.join("capture.mp4")).unwrap(),
        b"existing"
    );
    fixture.backend.stop();
    assert!(!fixture
        .events
        .try_iter()
        .any(|event| matches!(event, Event::ClipSaved { .. })));
    let wire = fixture.wire.lock().unwrap();
    let mutations: Vec<_> = wire
        .requests
        .iter()
        .filter(|(_, request)| request["cmd"].as_str().unwrap().starts_with("replay-"))
        .map(|(_, request)| request["cmd"].as_str().unwrap())
        .collect();
    assert_eq!(mutations, ["replay-start", "replay-save", "replay-stop"]);
    assert_eq!(wire.dropped, [1]);
}

#[test]
fn stop_reports_finalization_errors_and_preserves_a_completed_clip() {
    let mut fixture = Fixture::new(true);
    fixture
        .backend
        .start(CaptureMode::Replay, &AudioPlan::Mixed)
        .unwrap();
    fixture.backend.save_clip().unwrap();
    // Routing is best effort. A file occupying the destination directory
    // must leave us with the original usable path.
    std::fs::create_dir_all(&fixture.dir).unwrap();
    std::fs::write(fixture.dir.join("Game"), b"obstruction").unwrap();
    fixture.wire.lock().unwrap().fail_stop = true;
    let source = fixture.complete();
    fixture.backend.stop();
    let mut clips = Vec::new();
    let mut failed = false;
    for event in fixture.events.try_iter() {
        match event {
            Event::ClipSaved { path, .. } => clips.push(path),
            Event::Failed(BackendError::Transient(reason)) => {
                failed |= reason == "replay-stop-failed"
            }
            _ => {}
        }
    }
    assert!(failed);
    assert_eq!(clips, [source]);
}

#[test]
fn malformed_mutation_reply_and_save_timeout_are_fenced() {
    let mut fixture = Fixture::new(false);
    fixture
        .backend
        .start(CaptureMode::Replay, &AudioPlan::Mixed)
        .unwrap();
    fixture.backend.save_clip().unwrap();
    fixture.wire.lock().unwrap().save_result =
        Some(json!({"state": "unknown-result", "error": {"code": "save-timeout"}}));
    event_matching(&fixture.events, |event| {
        matches!(event, Event::Failed(BackendError::UnknownResult { .. }))
    });
    assert!(fixture.backend.save_clip().is_err());
    fixture.backend.stop();
    fixture.wire.lock().unwrap().wrong_generation = true;
    assert!(matches!(
        fixture
            .backend
            .start(CaptureMode::Replay, &AudioPlan::Mixed),
        Err(BackendError::UnknownResult { .. })
    ));
    assert_eq!(fixture.wire.lock().unwrap().dropped, [1, 2]);
}

#[test]
fn effective_audio_keeps_app_and_microphone_when_only_system_is_dropped() {
    let replay = json!({
        "audioFallback": "NoFreeSystemTrack",
        "audio": {"mode": "tracks", "tracks": [
            {"number": 2, "role": "application", "executable": "game.exe"},
            {"number": 6, "role": "microphone"}
        ]}
    });
    let (plan, reason) = effective_audio(&replay).unwrap();
    let AudioPlan::Tracks(tracks) = plan else {
        panic!("expected tracks")
    };
    assert_eq!(tracks.len(), 2);
    assert_eq!(
        tracks[0].role,
        TrackRole::Application(AppIdentity("game.exe".into()))
    );
    assert_eq!(tracks[0].number.get(), 2);
    assert_eq!(tracks[1].role, TrackRole::Microphone);
    assert_eq!(tracks[1].number.get(), 6);
    assert_eq!(reason, Some(AudioDegradation::TrackLimit { max: 6 }));
    assert_eq!(
        effective_audio(
            &json!({"audio": {"mode": "mixed"}, "audioFallback": "UnsupportedWindowsVersion"})
        )
        .unwrap(),
        (AudioPlan::Mixed, Some(AudioDegradation::PerAppUnavailable))
    );
}

#[test]
fn loss_before_reply_or_after_acceptance_recovers_without_resubmitting() {
    for lost_reply in [true, false] {
        let wire = Arc::new(Mutex::new(Pipe {
            lose_save_reply: lost_reply,
            ..Pipe::default()
        }));
        let (outcomes, raw_events) = mpsc::channel();
        let settings = json!({
            "outputDirectory": std::env::temp_dir(),
            "captureSystemAudio": true, "audioRoutingMode": "advanced"
        });
        let backend = ReplayBackend::new(
            FakeSpawner(wire.clone()),
            settings.clone(),
            false,
            Arc::new(move |event| {
                let _ = outcomes.send(event);
            }),
        )
        .unwrap();
        let supervisor = Supervisor::new(
            backend,
            RecoveryPolicy {
                max_attempts: 1,
                initial_delay: Duration::from_millis(10),
                max_delay: Duration::from_millis(10),
            },
        );
        let events = supervisor.subscribe();
        supervisor
            .start(CaptureMode::Replay, AudioPlan::Mixed)
            .unwrap();
        event_matching(&events, |event| {
            *event == Event::StateChanged(State::Replaying)
        });
        if lost_reply {
            assert!(matches!(
                supervisor.save_clip(),
                Err(BackendError::UnknownResult { .. })
            ));
        } else {
            supervisor.save_clip().unwrap();
            wire.lock().unwrap().broken = true;
            event_matching(&raw_events, |event| {
                matches!(event, Event::Failed(BackendError::UnknownResult { .. }))
            });
        }

        event_matching(&events, |event| {
            *event == Event::StateChanged(State::Recovering)
        });
        event_matching(&events, |event| {
            *event == Event::StateChanged(State::Replaying)
        });
        {
            let mut wire = wire.lock().unwrap();
            assert_eq!(wire.dropped, [1]);
            assert_eq!(wire.launches, 2);
            let starts: Vec<_> = wire
                .requests
                .iter()
                .filter(|(_, request)| request["cmd"] == "replay-start")
                .collect();
            assert_eq!(starts.len(), 2);
            assert!(starts
                .iter()
                .all(|(_, request)| request["settings"] == settings));
            let saves: Vec<_> = wire
                .requests
                .iter()
                .filter(|(_, request)| request["cmd"] == "replay-save")
                .collect();
            assert_eq!(saves.len(), 1);
            assert_eq!(saves[0].0, 1);
            wire.broken = true;
        }
        event_matching(&events, |event| {
            *event == Event::StateChanged(State::Failed)
        });
        drop(supervisor);
        assert_eq!(wire.lock().unwrap().dropped, [1, 2]);
        assert!(!raw_events
            .try_iter()
            .any(|event| matches!(event, Event::ClipSaved { .. })));
    }
}

#[test]
fn configured_replay_passes_explicit_gpu_and_capture_method_to_the_host_untouched() {
    let id = format!("pci:8086:1234:abcd8086:{}", "ab".repeat(32));
    for (gpu, method) in [(Some(id.clone()), Some("dxgi")), (None, None)] {
        let mut fixture = Fixture::new(false);
        let requested = CaptureConfig { gpu: gpu.clone(), capture_method: method.map(str::to_owned), ..Default::default() };
        let effective = fixture.backend.start_configured(CaptureMode::Replay, &AudioPlan::Mixed, &requested)
            .unwrap().unwrap();
        assert_eq!((effective.config.gpu.clone(), effective.config.capture_method.as_deref()), (gpu.clone(), method));
        assert!(!effective.adjusted.contains(&"capture_gpu"), "an explicit choice is never adjusted away");
        let wire = fixture.wire.lock().unwrap();
        let request = wire.requests.iter().find(|(_, value)| value["cmd"] == "replay-start").unwrap();
        let settings = &request.1["settings"];
        // Absent choices leave the host keys alone so Automatic (or the launch options) stays in force.
        assert_eq!(settings.get("gpu").and_then(|v| v.as_str()).map(str::to_owned), gpu);
        assert_eq!(settings.get("desktopCaptureMethod").and_then(|v| v.as_str()), method);
    }
}

#[test]
fn configured_replay_maps_host_settings_and_reports_status_codec() {
    let mut fixture = Fixture::new(false);
    let caps = fixture.backend.capture_capabilities();
    assert_eq!(caps.sources, ["desktop", "game"]);
    assert_eq!(caps.fps_values, [30, 60, 120, 144, 240]);
    assert!(caps.monitors.is_empty() && caps.gpus.is_empty() && caps.encoders.is_empty());
    fixture.wire.lock().unwrap().active_codec = Some("h264".into());
    let (sink, events) = mpsc::channel();
    fixture.backend.events(Arc::new(move |event| { let _ = sink.send(event); }));
    let output_root = fixture.dir.join("overridden path");
    let requested = CaptureConfig {
        source: Some("game".into()),
        codec: Some("av1".into()),
        container: Some("mkv".into()),
        fps: Some(48),
        resolution: contracts::Resolution::parse("2560x1440"),
        video_bitrate_kbps: Some(12_600),
        replay_secs: Some(70),
        size_limit_mb: Some(500),
        output_root: Some(output_root.clone()),
        ..Default::default()
    };
    let effective = fixture.backend.start_configured(CaptureMode::Replay, &AudioPlan::Mixed, &requested)
        .unwrap().unwrap();
    assert_eq!(effective.config.fps, Some(60));
    assert_eq!(effective.config.replay_secs, Some(60));
    assert_eq!(effective.config.container.as_deref(), Some("mp4"));
    assert_eq!(effective.config.codec, None);
    {
        let wire = fixture.wire.lock().unwrap();
        let request = wire.requests.iter().find(|(_, value)| value["cmd"] == "replay-start").unwrap();
        let settings = &request.1["settings"];
        assert_eq!(settings["captureSource"], "game");
        assert_eq!(settings["codec"], "av1");
        assert_eq!(settings["frameRate"], 60);
        assert_eq!(settings["bitrateMbps"], 13);
        assert_eq!(settings["recordingResolution"], "1440p");
        assert_eq!(settings["maxReplaySizeMb"], 500);
        assert_eq!(settings["outputDirectory"], json!(output_root));
        assert!(settings.get("container").is_none());
    }
    let Event::CaptureEffective(Some(effective)) = event_matching(&events, |event| {
        matches!(event, Event::CaptureEffective(Some(_)))
    }) else { panic!("expected effective capture update") };
    assert_eq!(effective.config.codec.as_deref(), Some("h264"));
    assert!(effective.adjusted.contains(&"codec"));
}
