use crate::{wire, Adapter, BackendError, CaptureMode, Event, GsrBackend, Request};
use contracts::{AudioPlan, Capabilities, CaptureBackend};
use std::{
    env,
    fs::{self, DirBuilder, File},
    io::{self, Read},
    os::unix::{
        fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc, Arc, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

#[path = "../tests/support/fake_gsr.rs"]
mod fake;

const FULL_SAVE: Request = Request::SaveReplay {
    seconds: None,
    restart_replay: None,
};
const TIMEOUT: Duration = Duration::from_secs(3);

#[test]
fn engine_info_requires_the_versioned_dynamic_contract() {
    use crate::parse_engine_info;
    let info = fake::info("dynamic");
    let caps = parse_engine_info(Some(info));
    assert_eq!(caps.dynamic_tracks(), Some(17));
    assert!(caps.recording_position);
    assert_eq!(parse_engine_info(Some(&info.replace("shadowless_audio_manifest|1", ""))).dynamic_problem(),
        Some("DynamicAudioManifestUnavailable"));
    assert_eq!(parse_engine_info(Some(&info.replace("shadowless_audio_overflow|1", ""))).dynamic_problem(),
        Some("DynamicAudioOverflowUnavailable"));
    assert_eq!(parse_engine_info(Some(fake::info("stock"))).dynamic_tracks(), None);
    assert_eq!(parse_engine_info(Some(&info.replace("contract|1", "contract|2"))).dynamic_tracks(), None);
    assert_eq!(parse_engine_info(Some(&info.replace("audio|1", "audio|0"))).dynamic_tracks(), None);
    assert_eq!(parse_engine_info(Some(&info.replace("max_apps|17", "max_apps|0"))).dynamic_tracks(), None);
    assert_eq!(parse_engine_info(None).dynamic_tracks(), None);
}

#[cfg(target_os = "linux")]
#[test]
/// The path is retargeted to a stock engine right after the patched one was probed: that start is refused (its plan
/// came from the patched caps); the next start probes and runs the stock engine with the stock capabilities (never patched caps with stock bytes,
/// never the old engine after an update). Probe/exec of one open inode is covered by `pinning_tests`.
fn a_recorder_replaced_after_probing_is_reprobed_and_engines_never_mix() {
    use contracts::{AudioConfig, AudioRouting, CaptureConfig, RecoveryPolicy, Supervisor};
    use std::os::unix::fs::symlink;

    let dir = TestDir::new();
    let launch = dir.0.join("recorder");
    let patched = dir.0.join("patched");
    let stock = dir.0.join("stock");
    let install = |path: &Path, flavor| {
        let info = fake::info(flavor);
        fs::write(path, format!(r#"#!/bin/sh
if [ "$1" = "--info" ]; then
cat <<'INFO'
{info}INFO
exit 0
fi
echo "{flavor}:$SHADOWLESS_DYNAMIC_AUDIO" >> "$GSR_TEST_OUTPUT/launched"
exec "$GSR_TEST_BINARY" "$@"
"#)).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    };
    install(&patched, "dynamic");
    install(&stock, "stock");
    symlink(&patched, &launch).unwrap();
    let output = dir.file("");
    let command_path = launch.clone();
    let probe_path = launch.clone();
    let launch_output = output.clone();
    let socket = can_use_unix_socket(&dir.0);
    let mut backend = GsrBackend::configured(move |_, _, _| {
        let fake = fake_command("core-serve", &launch_output, socket);
        let mut command = Command::new(&command_path);
        command.args(fake.get_args()).envs(fake.get_envs().filter_map(|(key, value)| value.map(|value| (key, value))));
        command.env("GSR_TEST_BINARY", fake.get_program()).env("GSR_TEST_READY_MODE", "replay");
        Ok(command)
    }, Capabilities {
        engine_info: Some(Default::default()), separate_mic: true, dynamic_audio_tracks: Some(6),
        ..Default::default()
    }, output.clone(), TIMEOUT, TIMEOUT, Default::default, None)
        .with_group_routing(true)
        .with_dynamic_audio_default(true)
        .with_engine_probe(launch, move |executable| {
            let output = Command::new(executable).arg("--info").output().unwrap();
            let info = crate::parse_engine_info(std::str::from_utf8(&output.stdout).ok());
            if info.dynamic_problem().is_none() {
                let replacement = probe_path.with_extension("new");
                symlink(&stock, &replacement).unwrap();
                fs::rename(replacement, &probe_path).unwrap();
            }
            info
        });
    if !socket {
        backend.test_transport = Some(output.join(".ipc"));
    }
    let supervisor = Supervisor::with_capture_launch(backend, RecoveryPolicy {
        max_attempts: 0, initial_delay: Duration::ZERO, max_delay: Duration::ZERO,
    }, Some(Box::new(TestLease(output.clone()))));
    let config = |routing| CaptureConfig {
        audio: Some(AudioConfig { routing, ..Default::default() }), ..Default::default()
    };
    let stale = supervisor.start_configured(CaptureMode::Replay, AudioPlan::Mixed, config(AudioRouting::Auto)).unwrap_err();
    assert!(stale.to_string().contains("recorder was updated"), "{stale}");
    assert!(!dir.file("launched").exists(), "nothing ran on the stale plan");
    assert!(supervisor.start_configured(CaptureMode::Replay, AudioPlan::Mixed, config(AudioRouting::Dynamic))
        .unwrap_err().to_string().contains("DynamicAudioContractMissing"), "fresh probe: the stock engine has no contract");
    supervisor.start_configured(CaptureMode::Replay, AudioPlan::Mixed, config(AudioRouting::Auto)).unwrap();
    let effective = supervisor.audio_status().unwrap().effective.unwrap();
    assert_eq!(effective.config.routing, AudioRouting::Static, "stock engine: static audio");
    assert!(effective.fallback.iter().any(|reason| reason == "DynamicAudioContractMissing"));
    assert_eq!(fs::read_to_string(dir.file("launched")).unwrap(), "stock:
", "the stale patched snapshot never runs");
    supervisor.save_clip().unwrap();
    supervisor.stop().unwrap();
}

#[test]
fn dynamic_recording_exports_the_session_contract_and_updates_choices_and_levels() {
    use contracts::{AppAudioChoice, AppAudioSupport, AudioConfig, AudioRouting, CaptureConfig, DynamicAudioEvent};
    let dir = TestDir::new();
    let output = dir.0.join("clips");
    let socket = can_use_unix_socket(&dir.0);
    let engine_info = crate::parse_engine_info(Some(fake::info("dynamic")));
    let caps = Capabilities {
        engine_info: Some(engine_info.clone()),
        dynamic_audio_tracks: engine_info.dynamic_tracks(),
        separate_mic: true,
        ..Default::default()
    };
    let launch_output = output.clone();
    let mut backend = GsrBackend::configured(
        move |_, _, _| Ok(fake_command("dynamic", &launch_output, socket)),
        caps.clone(), output.clone(), TIMEOUT, TIMEOUT, Default::default, None,
    ).with_group_routing(true).with_dynamic_audio_default(true).with_audio_discovery(
        |_| Ok(vec![contracts::AudioEntry { kind: contracts::AudioEntryKind::Input, id: "default_input".into(), label: "Mic".into(), is_default: true }]),
        || AppAudioSupport::Supported,
    );
    if !socket {
        backend.test_transport = Some(output.join(".ipc"));
    }
    let (sink, events) = mpsc::channel();
    backend.events(Arc::new(move |event| { let _ = sink.send(event); }));
    let mut requested = AudioConfig { mic_enabled: Some(true), ..Default::default() };
    requested.apps.selected_game = Some("Selected Game".into());
    let effective = backend.resolve_audio(&requested, &caps).config;
    assert_eq!(effective.routing, AudioRouting::Dynamic);
    assert_eq!(effective.track_names.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>(), ["Microphone", "PC (other)"]);
    let lease = TestLease(output.clone()).lease();
    contracts::with_launch_audio_spool(lease, || backend.start_configured(CaptureMode::Recording, &effective.plan, &CaptureConfig {
        audio: Some(effective.clone()), ..Default::default()
    })).unwrap();
    assert!(matches!(events.recv_timeout(TIMEOUT).unwrap(), Event::DynamicAudio(DynamicAudioEvent::SpoolOpened(_))));
    assert!(matches!(events.recv_timeout(TIMEOUT).unwrap(), Event::DynamicAudio(DynamicAudioEvent::Ready { mode: contracts::ReadyMode::Recording, .. })));
    assert_eq!(events.recv_timeout(TIMEOUT).unwrap(), Event::DynamicAudio(DynamicAudioEvent::App { name: "Discord \"🚀\"".into(), game: false }));
    assert!(matches!(events.recv_timeout(TIMEOUT).unwrap(), Event::DynamicAudio(DynamicAudioEvent::AppFailed { .. })));
    assert_eq!(events.recv_timeout(TIMEOUT).unwrap(), Event::DynamicAudio(DynamicAudioEvent::Overflow { name: "Overflow".into() }));
    assert_eq!(events.recv_timeout(TIMEOUT).unwrap(), Event::DynamicAudio(DynamicAudioEvent::Degraded { reason: "InvalidRecorderAudioEvent" }));
    let mut candidate = effective.clone();
    candidate.apps.choices.insert("discord \"🚀\"".into(), AppAudioChoice { game: true, included: false });
    candidate.levels.system_gain = Some(40);
    candidate.levels.mic_gain = Some(50);
    candidate.levels.mic_boost_db = Some(20);
    candidate.levels.game_gain = Some(90);
    candidate.levels.music_mute = Some(true);
    assert!(backend.update_audio(&effective, &candidate).unwrap_err().to_string().contains("music_mute"));
    let levels = fs::read_to_string(dir.file("levels-path")).unwrap();
    assert_eq!(fs::read_to_string(&levels).unwrap(), "1.000000 1.000000 1.000000 1.000000\nmic_dsp 0 1 -45\n");
    candidate.levels.music_mute = None;
    backend.update_audio(&effective, &candidate).unwrap();
    let apps = fs::read_to_string(dir.file("apps-path")).unwrap();
    let choices = fs::read_to_string(apps).unwrap();
    assert!(choices.contains(r#""Discord \"🚀\"":{"game":true,"included":false}"#));
    assert!(!choices.contains(r#""discord"#));
    let levels = fs::read_to_string(dir.file("levels-path")).unwrap();
    assert_eq!(fs::read_to_string(levels).unwrap(), "0.400000 5.000000 0.900000 1.000000\nmic_dsp 0 1 -45\n");
    let terminal = backend.stop_with_events().unwrap();
    assert!(terminal.contains(&Event::FinalizationProgress));
    assert!(matches!(terminal.iter().find(|event| matches!(event, Event::DynamicAudio(_))),
        Some(Event::DynamicAudio(DynamicAudioEvent::Finalized { streams: 3, .. }))));
    assert!(has_clip(&terminal));
}

#[test]
fn stock_uses_named_static_tracks_and_rejects_explicit_dynamic_before_launch() {
    use contracts::{AudioConfig, AudioRouting, CaptureConfig};
    let dir = TestDir::new();
    let caps = Capabilities {
        engine_info: Some(crate::parse_engine_info(Some(fake::info("stock")))),
        separate_mic: true,
        ..Default::default()
    };
    let mut backend = GsrBackend::configured(
        |_, _, _| panic!("must reject the request before launching an engine"),
        caps.clone(), dir.0.clone(), TIMEOUT, TIMEOUT, Default::default, None,
    ).with_group_routing(true).with_dynamic_audio_default(true);
    let mut requested = AudioConfig { mic_enabled: Some(true), ..Default::default() };
    let static_audio = backend.resolve_audio(&requested, &caps);
    assert_eq!(static_audio.config.routing, AudioRouting::Static);
    assert_eq!(static_audio.config.track_names.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>(), ["Microphone", "PC"]);
    assert_eq!(static_audio.fallback, ["ReducedCapabilityStaticAudio", "DynamicAudioContractMissing"]);
    requested.routing = AudioRouting::Dynamic;
    let effective = backend.resolve_audio(&requested, &caps).config;
    let error = backend.start_configured(CaptureMode::Replay, &effective.plan, &CaptureConfig {
        audio: Some(effective.clone()), ..Default::default()
    }).unwrap_err();
    assert!(error.to_string().contains("DynamicAudioContractMissing"));
}

/// A Core spool lease for adapter tests: a fresh private directory under the clips folder per launch.
struct TestLease(PathBuf);

impl TestLease {
    fn lease(&self) -> Option<contracts::AudioSpoolLaunch> {
        let spool = self.0.join("session");
        let _ = DirBuilder::new().mode(0o700).create(&spool);
        Some(contracts::AudioSpoolLaunch {
            directory: spool,
            finalizing: Arc::new(|| {}),
            recording_stopped: Arc::new(|_, _, _| {}),
        })
    }
}

impl contracts::CaptureLaunch for TestLease {
    fn prepare(&mut self, _: CaptureMode, _: &Capabilities, _: &contracts::CaptureConfig)
        -> Result<Option<contracts::AudioSpoolLaunch>, contracts::BackendError> {
        Ok(self.lease())
    }
    fn started(&mut self) {}
    fn aborted(&mut self) {}
}

#[test]
fn a_dynamic_launch_without_core_lease_never_reaches_the_engine() {
    use contracts::{AudioConfig, CaptureConfig};
    let dir = TestDir::new();
    let caps = Capabilities {
        engine_info: Some(crate::parse_engine_info(Some(fake::info("dynamic")))),
        separate_mic: true,
        dynamic_audio_tracks: Some(6),
        ..Default::default()
    };
    let mut backend = GsrBackend::configured(
        |_, _, _| Ok(Command::new("/nonexistent/engine-must-not-start")),
        caps.clone(), dir.0.clone(), TIMEOUT, TIMEOUT, Default::default, None,
    ).with_group_routing(true).with_dynamic_audio_default(true)
        .with_audio_discovery(|_| Ok(Vec::new()), || contracts::AppAudioSupport::Supported);
    let effective = backend.resolve_audio(&AudioConfig::default(), &caps).config;
    assert_eq!(effective.routing, contracts::AudioRouting::Dynamic);
    let error = backend.start_configured(CaptureMode::Replay, &effective.plan, &CaptureConfig {
        audio: Some(effective.clone()), ..Default::default()
    }).unwrap_err();
    assert!(error.to_string().contains("DynamicAudioLeaseMissing"), "{error}");
}

#[test]
fn an_engine_without_ready_ack_or_inventory_is_never_admitted_as_dynamic() {
    use contracts::{AudioConfig, AudioRouting, CaptureConfig};
    let full = fake::info("dynamic");
    let cases = [
        (full.replace("shadowless_audio_ready|1\n", ""), "DynamicAudioReadyUnavailable"),
        (full.replace("shadowless_audio_terminal_inventory|1\n", ""), "DynamicAudioInventoryUnavailable"),
        (fake::info("dynamic-old").to_owned(), "DynamicAudioReadyUnavailable"),
    ];
    for (info, missing) in cases {
        let dir = TestDir::new();
        let caps = Capabilities {
            engine_info: Some(crate::parse_engine_info(Some(&info))),
            separate_mic: true,
            dynamic_audio_tracks: Some(6),
            ..Default::default()
        };
        assert_eq!(caps.engine_info.as_ref().unwrap().dynamic_tracks(), None, "{missing}");
        let mut backend = GsrBackend::configured(
            |_, _, _| panic!("must reject the request before launching an engine"),
            caps.clone(), dir.0.clone(), TIMEOUT, TIMEOUT, Default::default, None,
        ).with_group_routing(true).with_dynamic_audio_default(true);
        // Automatic routing falls back to static audio and names the missing capability.
        let mut requested = AudioConfig { mic_enabled: Some(true), ..Default::default() };
        let auto = backend.resolve_audio(&requested, &caps);
        assert_eq!(auto.config.routing, AudioRouting::Static, "{missing}");
        assert!(auto.fallback.iter().any(|reason| reason == missing), "{missing}: {:?}", auto.fallback);
        // An explicit dynamic request is refused before any engine starts.
        requested.routing = AudioRouting::Dynamic;
        let effective = backend.resolve_audio(&requested, &caps).config;
        let error = backend.start_configured(CaptureMode::Replay, &effective.plan, &CaptureConfig {
            audio: Some(effective.clone()), ..Default::default()
        }).unwrap_err();
        assert!(error.to_string().contains(missing), "{missing}: {error}");
    }
}

#[test]
fn finalize_progress_extends_the_stop_deadline() {
    let dir = TestDir::new();
    let mut adapter = dir.launch("long-finalize", CaptureMode::Recording, Duration::from_millis(190));
    adapter.send(Request::Stop).unwrap();
    assert!(adapter.poll_events().unwrap().contains(&Event::FinalizationProgress));
}

#[test]
fn uncertain_record_off_allows_one_independent_stop_without_publishing() {
    let dir = TestDir::new();
    let mut adapter = dir.launch("record-off-timeout", CaptureMode::RecordingWithReplay, Duration::from_millis(100));
    adapter.send(Request::StartReplayRecording).unwrap();
    assert!(matches!(adapter.send(Request::StopReplayRecording), Err(BackendError::UnknownResult { id: 2, .. })));
    assert!(matches!(adapter.stop_session(), Err(BackendError::UnknownResult { id: 2, .. })));
    // The fake is still sleeping on request 2 when the adapter gives up, so it may count the stop slightly later.
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while fs::read_to_string(dir.file("requests")).unwrap_or_default() != "3" && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(fs::read_to_string(dir.file("requests")).unwrap(), "3");
    assert!(!has_clip(&adapter.poll_events().unwrap()));
}

#[test]
fn managed_spool_reports_correlated_stop_and_log_evidence() {
    for scenario in ["spool-normal", "spool-no-event", "spool-reject"] {
        let dir = TestDir::new();
        let output = dir.0.join("clips");
        let spool = output.join("session");
        DirBuilder::new().mode(0o700).create(&spool).unwrap();
        for name in ["base.mkv", "stem.mkv", "final.mkv"] {
            fs::write(output.join(name), b"synthetic test file").unwrap();
        }
        let use_socket = can_use_unix_socket(&dir.0);
        let mut command = fake_command(scenario, &output, use_socket);
        command.env("SHADOWLESS_AUDIO_SPOOL_DIR", &spool);
        let mut adapter = Adapter::spawn(command, CaptureMode::Recording, output.clone(), TIMEOUT).unwrap();
        if !use_socket {
            adapter.test_transport = Some(output.join(".ipc"));
        }
        let progress = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let observed = progress.clone();
        adapter.managed_spool = Some(contracts::AudioSpoolLaunch {
            directory: spool.clone(),
            finalizing: Arc::new(move || observed.store(true, Ordering::Release)),
            recording_stopped: Arc::new(|_, _, _| {}),
        });
        adapter.wait_for_ready(TIMEOUT).unwrap();
        let stopped = adapter.send(Request::Stop);
        let events = adapter.poll_events().unwrap();
        let evidence = events.iter().find_map(|event| match event {
            Event::AudioRecordingCommitted { spool: reported, path, streams, .. } => {
                assert_eq!(reported, &spool);
                assert_eq!(path, &output.join("session.mkv"));
                Some(*streams)
            }
            _ => None,
        });
        match scenario {
            "spool-normal" => assert_eq!(evidence, Some(Some(2))),
            _ => assert_eq!(evidence, None),
        }
        assert_eq!(stopped.is_err(), scenario != "spool-normal");
        assert_eq!(has_clip(&events), scenario == "spool-normal");
        if stopped.is_ok() {
            assert!(progress.load(Ordering::Acquire));
        }
    }
}

#[test]
fn supervisor_stop_returns_a_committed_simultaneous_recording() {
    let dir = TestDir::new();
    let output = dir.0.join("clips");
    let socket = can_use_unix_socket(&dir.0);
    let launch_output = output.clone();
    let mut backend = GsrBackend::new(
        move |_, _| Ok(fake_command("simultaneous-stop", &launch_output, socket)),
        Capabilities { simultaneous_record_and_replay: true, ..Default::default() },
        output.clone(), TIMEOUT, TIMEOUT,
    );
    if !socket {
        backend.test_transport = Some(output.join(".ipc"));
    }
    let supervisor = contracts::Supervisor::new(backend, contracts::RecoveryPolicy {
        max_attempts: 0, initial_delay: Duration::ZERO, max_delay: Duration::ZERO,
    });
    supervisor.start(CaptureMode::RecordingWithReplay, AudioPlan::Mixed).unwrap();
    supervisor.set_recording(true).unwrap();
    let terminal = supervisor.stop_with_events().unwrap();
    assert!(matches!(terminal.iter().find(|event| matches!(event, Event::ClipSaved { .. })),
        Some(Event::ClipSaved { path, .. }) if *path == dir.file("clip \"🚀\".mp4")));
    assert_eq!(supervisor.state(), crate::State::Stopped);
}

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = Path::new("/tmp").join(format!(
            "gsr-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        DirBuilder::new().mode(0o700).create(&dir).unwrap();
        fs::create_dir(dir.join("clips")).unwrap();
        Self(dir)
    }

    fn launch(&self, scenario: &str, mode: CaptureMode, timeout: Duration) -> Adapter {
        let output = self.0.join("clips");
        let use_socket = can_use_unix_socket(&self.0);
        let fake = fake_command(scenario, &output, use_socket);
        let transport = output.join(".ipc");
        let mut adapter = Adapter::spawn(fake, mode, output, timeout).unwrap();
        if use_socket {
            adapter.wait_for_listener(TIMEOUT).unwrap();
        } else {
            wait_until(|| transport.is_dir());
            adapter.test_transport = Some(transport);
        }
        adapter
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join("clips").join(name)
    }
}

fn fake_command(scenario: &str, output: &Path, use_socket: bool) -> Command {
    let mut fake = Command::new(env::current_exe().unwrap());
    fake.args([
        "--quiet",
        "--exact",
        "tests::fake_child",
        "--nocapture",
        "--",
    ])
    .env("GSR_TEST_SCENARIO", scenario)
    .env("GSR_TEST_OUTPUT", output)
    .env(
        "GSR_TEST_TRANSPORT",
        if use_socket { "unix" } else { "file" },
    );
    fake
}

fn can_use_unix_socket(dir: &Path) -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        let path = dir.join("probe.sock");
        match UnixListener::bind(&path).and_then(|_listener| UnixStream::connect(&path)) {
            Ok(_) => true,
            Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
                assert!(
                    env::var_os("GSR_ADAPTER_REQUIRE_UNIX").is_none(),
                    "Unix socket testing was required but the probe failed: {err}"
                );
                eprintln!("Unix socket probe denied ({err}); exercising the fake over files");
                false
            }
            Err(err) => panic!("Cannot probe temporary Unix sockets: {err}"),
        }
    })
}

#[test]
fn fake_child() {
    let Ok(scenario) = env::var("GSR_TEST_SCENARIO") else {
        return;
    };
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args[args.len() - 2], "-ipc");
    let socket = Path::new(args.last().unwrap());
    let output = PathBuf::from(env::var_os("GSR_TEST_OUTPUT").unwrap());
    let use_socket = env::var("GSR_TEST_TRANSPORT").unwrap() == "unix";
    if let Some(flags) = args.windows(6).find(|args| args[0] == "-w") {
        assert_eq!(
            &flags[1..5],
            [
                "portal",
                "-restore-portal-session",
                "yes",
                "-portal-session-token-filepath"
            ]
        );
        let token_file = Path::new(&flags[5]);
        assert_eq!(
            fs::metadata(token_file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(fs::read_to_string(token_file).unwrap(), "previous-token");
        fs::write(token_file, "rotated-token").unwrap();
    }
    fake::run(&scenario, &output, socket, use_socket);
    std::process::exit(0);
}

pub(super) fn exchange(
    directory: &Path,
    id: i64,
    request: Request,
    timeout: Duration,
    progress: Option<&mut dyn FnMut() -> bool>,
) -> Result<Option<String>, BackendError> {
    let mut connection = FileConnection {
        base: directory.join(id.to_string()),
        reply: None,
    };
    wire::exchange_with(&mut connection, id, request, timeout, progress)
}

pub(super) fn probe(directory: &Path, timeout: Duration) -> Result<(), BackendError> {
    wire::probe_on(
        &mut FileConnection {
            base: directory.join("0"),
            reply: None,
        },
        timeout,
    )
}

struct FileConnection {
    base: PathBuf,
    reply: Option<File>,
}

impl wire::Connection for FileConnection {
    fn write_chunk(&mut self, bytes: &[u8], _: Duration) -> io::Result<usize> {
        let staging = self.base.with_extension("writing");
        fs::write(&staging, bytes)?;
        fs::rename(staging, self.base.with_extension("request"))?;
        Ok(bytes.len())
    }

    fn read_chunk(&mut self, bytes: &mut [u8], timeout: Duration) -> io::Result<usize> {
        let started = Instant::now();
        loop {
            let done = self.base.with_extension("done").exists();
            if self.reply.is_none() {
                match File::open(self.base.with_extension("reply")) {
                    Ok(file) => self.reply = Some(file),
                    Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                    Err(err) => return Err(err),
                }
            }
            if let Some(reply) = self.reply.as_mut() {
                let count = reply.read(bytes)?;
                if count > 0 || done {
                    return Ok(count);
                }
            }
            let remaining = timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(Duration::from_millis(2).min(remaining));
        }
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wait_until(mut condition: impl FnMut() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < TIMEOUT, "condition timed out");
        thread::sleep(Duration::from_millis(5));
    }
}

fn wait_event(adapter: &mut Adapter, mut matches: impl FnMut(&Event) -> bool) {
    wait_until(|| adapter.poll_events().unwrap().iter().any(&mut matches));
}

fn has_clip(events: &[Event]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, Event::ClipSaved { .. }))
}

#[test]
fn deferred_save_waits_for_lf_reply_even_if_file_and_stdout_path_already_exist() {
    let dir = TestDir::new();
    let mut adapter = dir.launch("slow", CaptureMode::Replay, TIMEOUT);
    assert!(adapter.poll_events().unwrap().is_empty());
    let worker = thread::spawn(move || {
        adapter
            .send(Request::SaveReplay {
                seconds: Some(12),
                restart_replay: Some(false),
            })
            .unwrap();
        adapter.poll_events().unwrap()
    });
    wait_until(|| dir.file("saving").exists());
    assert!(dir.file("clip \"🚀\".mp4").is_file());
    assert!(!worker.is_finished());
    fs::write(dir.file("release"), b"").unwrap();
    let events = worker.join().unwrap();
    assert!(matches!(events.as_slice(), [Event::ClipSaved { path, .. }]
        if *path == dir.file("clip \"🚀\".mp4")));
}

#[test]
fn explicit_error_leaves_the_session_available_for_another_request() {
    let dir = TestDir::new();
    let mut adapter = dir.launch("error", CaptureMode::Replay, TIMEOUT);
    assert_eq!(
        adapter.send(FULL_SAVE),
        Err(BackendError::Transient(fake::REPLAY_ERROR.into()))
    );
    assert!(!has_clip(&adapter.poll_events().unwrap()));
    adapter.send(FULL_SAVE).unwrap();
    assert!(has_clip(&adapter.poll_events().unwrap()));
}

#[test]
fn missing_keyframe_is_a_save_failure_with_no_clip() {
    let dir = TestDir::new();
    let mut adapter = dir.launch("keyframe", CaptureMode::Replay, TIMEOUT);
    assert_eq!(
        adapter.send(FULL_SAVE),
        Err(BackendError::Transient("failed to save the replay".into()))
    );
    let mut events = Vec::new();
    wait_until(|| {
        events.extend(adapter.poll_events().unwrap());
        events.iter().any(|event| {
            matches!(event, Event::Diagnostic(line)
            if line.contains("failed to find a video keyframe"))
        }) && events.iter().any(|event| {
            matches!(event, Event::Diagnostic(line)
                if line == "gsr error: Failed to save replay")
        })
    });
    assert!(!has_clip(&events));
}

#[test]
fn disconnect_and_timeout_do_not_replay_or_publish_a_late_file() {
    for (scenario, timeout) in [
        ("disconnect", TIMEOUT),
        ("timeout", Duration::from_millis(60)),
    ] {
        let dir = TestDir::new();
        let mut adapter = dir.launch(scenario, CaptureMode::Replay, timeout);
        assert!(matches!(
            adapter.send(FULL_SAVE),
            Err(BackendError::UnknownResult { .. })
        ));
        assert!(matches!(
            adapter.send(FULL_SAVE),
            Err(BackendError::UnknownResult { .. })
        ));
        wait_until(|| dir.file("clip \"🚀\".mp4").exists());
        assert_eq!(fs::read_to_string(dir.file("requests")).unwrap(), "1");
        assert!(!has_clip(&adapter.poll_events().unwrap()));
    }
}

#[test]
fn crash_during_save_is_unknown_and_reports_exit_once() {
    let dir = TestDir::new();
    let mut adapter = dir.launch("crash", CaptureMode::Replay, TIMEOUT);
    assert!(matches!(
        adapter.send(FULL_SAVE),
        Err(BackendError::UnknownResult { .. })
    ));
    wait_event(&mut adapter, |event| {
        *event == Event::Failed(BackendError::EngineCrashed { code: 42 })
    });
    assert!(adapter.poll_events().unwrap().is_empty());
    assert_eq!(adapter.send(FULL_SAVE), Err(BackendError::NotRunning));
}

#[test]
fn different_reply_id_cannot_publish_a_clip() {
    let dir = TestDir::new();
    let mut adapter = dir.launch("wrong-id", CaptureMode::Replay, TIMEOUT);
    assert!(matches!(
        adapter.send(FULL_SAVE),
        Err(BackendError::UnknownResult { .. })
    ));
    assert!(!has_clip(&adapter.poll_events().unwrap()));
}

#[test]
fn clip_reply_requires_a_nonempty_file_contained_in_the_output_directory() {
    for scenario in ["outside", "symlink", "empty", "missing"] {
        let dir = TestDir::new();
        let mut adapter = dir.launch(scenario, CaptureMode::Replay, TIMEOUT);
        assert!(matches!(
            adapter.send(FULL_SAVE),
            Err(BackendError::Transient(_))
        ));
        assert!(!has_clip(&adapter.poll_events().unwrap()));
    }
}

#[test]
fn recording_position_uses_the_recorder_file_and_media_clock() {
    let dir = TestDir::new();
    let mut adapter = dir.launch("position", CaptureMode::RecordingWithReplay, TIMEOUT);
    let position = adapter.recording_position().unwrap().unwrap();
    assert_eq!(position.elapsed, Duration::from_millis(1250));
    assert!(position.path.is_file());
    assert_eq!(adapter.recording_position().unwrap(), None);
    assert!(adapter.poll_events().unwrap().is_empty());
}

#[test]
fn record_start_and_pause_acks_wait_for_log_markers_to_confirm_changes() {
    let dir = TestDir::new();
    let mut replay = dir.launch("markers", CaptureMode::RecordingWithReplay, TIMEOUT);
    replay.send(Request::StartReplayRecording).unwrap();
    assert!(replay.poll_events().unwrap().is_empty());
    fs::write(dir.file("release"), b"").unwrap();
    wait_event(&mut replay, |event| *event == Event::RecordingChanged(true));
    replay.send(Request::StopReplayRecording).unwrap();
    let mut events = Vec::new();
    wait_until(|| {
        events.extend(replay.poll_events().unwrap());
        events.contains(&Event::RecordingChanged(false))
    });
    assert!(has_clip(&events));

    let dir = TestDir::new();
    let mut recording = dir.launch("pause", CaptureMode::Recording, TIMEOUT);
    recording.send(Request::SetPaused(true)).unwrap();
    assert!(recording.poll_events().unwrap().is_empty());
    fs::write(dir.file("release"), b"").unwrap();
    wait_event(&mut recording, |event| *event == Event::PauseChanged(true));
}

#[test]
fn stop_recording_requires_clean_exit_and_successful_finalization_to_publish() {
    for scenario in ["stop", "failed-stop", "crash-stop"] {
        let dir = TestDir::new();
        let mut adapter = dir.launch(scenario, CaptureMode::Recording, TIMEOUT);
        let result = adapter.send(Request::Stop);
        assert_eq!(result.is_ok(), scenario == "stop");
        let events = adapter.poll_events().unwrap();
        assert_eq!(has_clip(&events), scenario == "stop", "{events:?}");
        if scenario == "crash-stop" {
            assert_eq!(result, Err(BackendError::EngineCrashed { code: 42 }));
            assert!(events.contains(&Event::Failed(BackendError::EngineCrashed { code: 42 })));
        }
    }
}

#[test]
fn stopping_replay_has_no_clip_path() {
    let dir = TestDir::new();
    let mut adapter = dir.launch("replay-stop", CaptureMode::Replay, TIMEOUT);
    adapter.send(Request::Stop).unwrap();
    assert_eq!(
        adapter.poll_events().unwrap(),
        [Event::StateChanged(crate::State::Stopped)]
    );
}

#[test]
fn adapter_cleans_up_its_private_socket_directory_when_dropped() {
    let dir = TestDir::new();
    let adapter = dir.launch("slow", CaptureMode::Replay, TIMEOUT);
    let socket = adapter.recorder.socket();
    let runtime = socket.parent().unwrap();
    let mode = fs::metadata(runtime).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0);
    drop(adapter);
    assert!(!runtime.exists());
}

#[test]
fn invalid_requests_leave_the_first_wire_request_available() {
    let dir = TestDir::new();
    let mut adapter = dir.launch("error", CaptureMode::Replay, TIMEOUT);
    assert_eq!(
        adapter.send(Request::SetPaused(true)),
        Err(BackendError::Unsupported)
    );
    assert!(matches!(
        adapter.send(Request::SaveReplay {
            seconds: Some(0),
            restart_replay: None
        }),
        Err(BackendError::Transient(_))
    ));
    assert!(!dir.file("requests").exists());
    assert_eq!(
        adapter.send(FULL_SAVE),
        Err(BackendError::Transient(fake::REPLAY_ERROR.into()))
    );
}

fn supervised_fake(dir: &TestDir, scenario: &'static str) -> GsrBackend {
    let output = dir.0.join("clips");
    let use_socket = can_use_unix_socket(&dir.0);
    let mut backend = GsrBackend::new(
        {
            let output = output.clone();
            move |mode, audio| {
                assert_eq!(mode, CaptureMode::Replay);
                assert_eq!(audio, &AudioPlan::Mixed);
                Ok(fake_command(scenario, &output, use_socket))
            }
        },
        Capabilities::default(),
        output.clone(),
        TIMEOUT,
        TIMEOUT,
    );
    backend.test_transport = (!use_socket).then(|| output.join(".ipc"));
    backend
}

#[test]
fn capture_backend_waits_for_dispatch_and_publishes_confirmed_clips() {
    let dir = TestDir::new();
    let mut backend = supervised_fake(&dir, "backend");
    let (sink, events) = mpsc::channel();
    backend.events(Arc::new(move |event| {
        sink.send(event).unwrap();
    }));
    let token = dir.file("token");
    File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&token)
        .unwrap();
    fs::write(&token, "previous-token").unwrap();
    let worker = thread::spawn({
        let token = token.clone();
        move || {
            backend
                .start_with_portal_token(CaptureMode::Replay, &AudioPlan::Mixed, &token)
                .unwrap();
            backend
        }
    });
    wait_until(|| dir.file("waiting-to-dispatch").exists());
    assert!(!worker.is_finished());
    fs::write(dir.file("dispatch"), "").unwrap();
    let mut backend = worker.join().unwrap();
    assert_eq!(fs::read_to_string(token).unwrap(), "rotated-token");
    backend.save_clip().unwrap();
    assert!(
        matches!(events.recv_timeout(TIMEOUT).unwrap(), Event::ClipSaved { path, .. }
        if path == dir.file("clip \"🚀\".mp4"))
    );
    backend.stop();
    assert_eq!(
        events.recv_timeout(TIMEOUT).unwrap(),
        Event::StateChanged(crate::State::Stopped)
    );
    assert_eq!(backend.save_clip(), Err(BackendError::NotRunning));
}

#[test]
fn capture_backend_reports_exit_without_waiting_for_a_command() {
    let dir = TestDir::new();
    let mut backend = supervised_fake(&dir, "backend-crash");
    let (sink, events) = mpsc::channel();
    backend.events(Arc::new(move |event| {
        sink.send(event).unwrap();
    }));
    backend
        .start(CaptureMode::Replay, &AudioPlan::Mixed)
        .unwrap();
    fs::write(dir.file("exit"), "").unwrap();
    assert_eq!(
        events.recv_timeout(TIMEOUT).unwrap(),
        Event::Failed(BackendError::EngineCrashed { code: 42 })
    );
    backend.stop();
}

mod app_audio_support {
    use super::*;
    use contracts::{AppAudioSupport, AppIdentity, AudioConfig, AudioTrack, TrackRole};
    use std::num::NonZeroU8;

    fn backend(per_app_audio: bool, support: AppAudioSupport) -> GsrBackend {
        GsrBackend::configured(
            |_, _, _| Ok(Command::new("true")),
            Capabilities { per_app_audio, separate_mic: true, dynamic_audio_tracks: Some(6), ..Capabilities::default() },
            PathBuf::from("/tmp"),
            Duration::from_secs(1),
            Duration::from_secs(1),
            Default::default,
            None,
        )
        .with_audio_discovery(
            |_| Ok(vec![
                contracts::AudioEntry { kind: contracts::AudioEntryKind::Output, id: "default_output".into(), label: "Default output".into(), is_default: true },
                contracts::AudioEntry { kind: contracts::AudioEntryKind::Input, id: "default_input".into(), label: "Default input".into(), is_default: true },
            ]),
            move || support,
        )
    }

    fn track(number: u8, role: TrackRole) -> AudioTrack {
        AudioTrack { number: NonZeroU8::new(number).unwrap(), role }
    }

    fn requested() -> AudioConfig {
        AudioConfig {
            plan: AudioPlan::Tracks(vec![
                track(1, TrackRole::System),
                track(2, TrackRole::Application(AppIdentity("Firefox".into()))),
                track(3, TrackRole::Microphone),
            ]),
            ..AudioConfig::default()
        }
    }

    fn apps(effective: &contracts::EffectiveAudio) -> Vec<String> {
        match &effective.config.plan {
            AudioPlan::Tracks(tracks) => tracks.iter().filter_map(|t| match &t.role {
                TrackRole::Application(app) => Some(app.0.clone()),
                _ => None,
            }).collect(),
            AudioPlan::Mixed => Vec::new(),
        }
    }

    #[test]
    fn confirmed_support_keeps_application_tracks_without_notes() {
        let b = backend(true, AppAudioSupport::Supported);
        let effective = b.resolve_audio(&requested(), &b.capabilities());
        assert_eq!(apps(&effective), ["Firefox"]);
        assert!(effective.skipped_apps.is_empty());
        assert!(!effective.fallback.iter().any(|r| r.starts_with("ApplicationAudio")), "{:?}", effective.fallback);
        assert_eq!(b.audio_capabilities().unwrap().app_support, AppAudioSupport::Supported);
    }

    #[test]
    fn old_recorder_without_an_answer_still_attempts_application_tracks_and_says_so() {
        let b = backend(true, AppAudioSupport::Unconfirmed);
        let effective = b.resolve_audio(&requested(), &b.capabilities());
        assert_eq!(apps(&effective), ["Firefox"], "unconfirmed must not drop the user's tracks");
        assert!(effective.skipped_apps.is_empty());
        assert_eq!(effective.fallback, ["ApplicationAudioUnconfirmed"]);
        let caps = b.audio_capabilities().unwrap();
        assert!(caps.per_app, "applications stay selectable");
        assert_eq!(caps.app_support, AppAudioSupport::Unconfirmed);
    }

    #[test]
    fn explicit_no_skips_only_the_application_tracks_and_never_substitutes_system_audio() {
        let b = backend(true, AppAudioSupport::Unsupported);
        let requested = requested();
        let effective = b.resolve_audio(&requested, &b.capabilities());
        assert!(apps(&effective).is_empty());
        assert_eq!(effective.skipped_apps, ["Firefox"]);
        assert!(effective.fallback.contains(&"ApplicationAudioUnavailable".to_string()), "{:?}", effective.fallback);
        // Not downgraded to a mixed plan: system and microphone keep their own tracks.
        match &effective.config.plan {
            AudioPlan::Tracks(tracks) => {
                assert!(tracks.iter().any(|t| t.role == TrackRole::System && t.number.get() == 1));
                assert!(tracks.iter().any(|t| t.role == TrackRole::Microphone && t.number.get() == 3));
            }
            AudioPlan::Mixed => panic!("an application track must not turn the plan into mixed system audio"),
        }
        // The request itself (the user's stored configuration) is untouched.
        assert_eq!(apps(&contracts::EffectiveAudio { config: requested, fallback: vec![], skipped_apps: vec![] }), ["Firefox"]);
        let caps = b.audio_capabilities().unwrap();
        assert!(!caps.per_app);
        assert_eq!(caps.app_support, AppAudioSupport::Unsupported);
    }

    #[test]
    fn backend_without_the_capability_reports_unsupported_not_unconfirmed() {
        let b = backend(false, AppAudioSupport::Supported);
        assert_eq!(b.audio_capabilities().unwrap().app_support, AppAudioSupport::Unsupported);
    }

    #[test]
    fn tracks_without_applications_are_never_noted() {
        let b = backend(true, AppAudioSupport::Unsupported);
        let mut plain = requested();
        plain.plan = AudioPlan::Tracks(vec![track(1, TrackRole::System), track(2, TrackRole::Microphone)]);
        let effective = b.resolve_audio(&plain, &b.capabilities());
        assert!(effective.skipped_apps.is_empty());
        assert!(!effective.fallback.iter().any(|r| r.starts_with("ApplicationAudio")));
    }
}

/// Launch the managed-spool fake recorder with scripted engine-contract lines.
fn contract_session(start: &[&str], stop: &[&str], inventory: bool) -> (TestDir, PathBuf, PathBuf, Adapter) {
    let dir = TestDir::new();
    let output = dir.0.join("clips");
    let spool = output.join("session");
    DirBuilder::new().mode(0o700).create(&spool).unwrap();
    for name in ["base.mkv", "stem.mkv", "final.mkv"] {
        fs::write(output.join(name), b"synthetic test file").unwrap();
    }
    fs::write(dir.0.join("start-lines"), start.join("\n")).unwrap();
    fs::write(dir.0.join("stop-lines"), stop.join("\n")).unwrap();
    let use_socket = can_use_unix_socket(&dir.0);
    let mut command = fake_command("spool-normal", &output, use_socket);
    command.env("SHADOWLESS_AUDIO_SPOOL_DIR", &spool)
        .env("GSR_TEST_START_LINES", dir.0.join("start-lines"))
        .env("GSR_TEST_STOP_LINES", dir.0.join("stop-lines"));
    let mut adapter = Adapter::spawn(command, CaptureMode::Recording, output.clone(), TIMEOUT).unwrap();
    if !use_socket {
        adapter.test_transport = Some(output.join(".ipc"));
    }
    adapter.managed_spool = Some(contracts::AudioSpoolLaunch {
        directory: spool.clone(),
        finalizing: Arc::new(|| {}),
        recording_stopped: Arc::new(|_, _, _| {}),
    });
    adapter.terminal_inventory = inventory;
    adapter.wait_for_ready(TIMEOUT).unwrap();
    (dir, output, spool, adapter)
}

const READY: &str = r#"gsr info: shadowless-engine-contract: shadowless-audio-ready: {"mode":"recording","spool":"{spool}/shadowless-audio-abc"}"#;
const RESULT_OK: &str = r#"gsr info: shadowless-engine-contract: shadowless-audio-recording-result: {"path":"{base}","streams":2,"success":true,"reason":null,"stems":[{"index":1,"title":"Game","spool":"{spool}/shadowless-audio-abc/0.mkv","packets":40,"duration_us":900000,"status":"included","reason":null}],"omitted":[],"additional_omissions":0}"#;

#[test]
fn dynamic_ready_acknowledgement_is_required_and_validated() {
    // Positive acknowledgement for this mode and spool.
    let (_dir, _, spool, mut adapter) = contract_session(&[READY], &[], false);
    adapter.await_audio_ready(&spool, TIMEOUT).unwrap();
    // A matching duplicate is harmless.
    let (_dir, _, spool, mut adapter) = contract_session(&[READY, READY], &[], false);
    adapter.await_audio_ready(&spool, TIMEOUT).unwrap();

    let failures: [(&[&str], &str); 5] = [
        (&[], "DynamicAudioReadyTimeout"),
        (&[r#"gsr info: shadowless-engine-contract: shadowless-audio-ready: {"mode":"replay","spool":"{spool}"}"#], "DynamicAudioReadyMismatch"),
        (&[r#"gsr info: shadowless-engine-contract: shadowless-audio-ready: {"mode":"recording","spool":"/elsewhere/shadowless-audio-abc"}"#], "DynamicAudioReadyMismatch"),
        (&[r#"gsr info: shadowless-engine-contract: shadowless-audio-ready: {"mode":"recording","spool":"relative"}"#], "InvalidRecorderContractEvent"),
        (&[READY, r#"gsr info: shadowless-engine-contract: shadowless-audio-ready: {"mode":"recording","spool":"{spool}/shadowless-audio-other"}"#], "ConflictingRecorderReady"),
    ];
    for (lines, reason) in failures {
        let (_dir, _, spool, mut adapter) = contract_session(lines, &[], false);
        let error = adapter.await_audio_ready(&spool, Duration::from_millis(400)).unwrap_err().to_string();
        assert!(error.contains(reason), "{reason}: {error}");
    }
}

fn committed_inventory(events: &[Event]) -> Option<Option<Box<contracts::TerminalInventory>>> {
    events.iter().find_map(|event| match event {
        Event::AudioRecordingCommitted { inventory, .. } => Some(inventory.clone()),
        _ => None,
    })
}

#[test]
fn terminal_inventory_gates_recording_publication() {
    // Accepted: one successful, complete inventory for the published base (identical duplicates tolerated).
    for stop in [&[RESULT_OK][..], &[RESULT_OK, RESULT_OK]] {
        let (_dir, output, _, mut adapter) = contract_session(&[], stop, true);
        adapter.send(Request::Stop).unwrap();
        let events = adapter.poll_events().unwrap();
        let inventory = committed_inventory(&events).unwrap().unwrap();
        assert_eq!(inventory.path.as_deref(), Some(output.join("session.mkv").as_path()));
        assert_eq!(inventory.stems[0].packets, 40);
        assert!(has_clip(&events));
    }
    let omitted = RESULT_OK.replace(r#""omitted":[]"#, r#""omitted":[{"title":"Voice","reason":"route-unavailable"}]"#);
    let conflicting = RESULT_OK.replace(r#""packets":40"#, r#""packets":41"#);
    let failed = RESULT_OK.replace(r#""success":true,"reason":null"#, r#""success":false,"reason":"route-outage""#);
    let other_path = RESULT_OK.replace(r#""path":"{base}""#, r#""path":"/clips/other.mkv""#);
    let wrong_streams = RESULT_OK.replace(r#""streams":2"#, r#""streams":3"#);
    let silent = RESULT_OK.replace(r#""packets":40"#, r#""packets":0"#);
    let malformed = RESULT_OK.replace(r#""additional_omissions":0}"#, r#""additional_omissions":0"#);
    let cases: [(Vec<&str>, &str); 8] = [
        (vec![], "TerminalInventoryMissing"),
        (vec![&omitted], "TerminalInventoryOmitsSources"),
        (vec![RESULT_OK, &conflicting], "ConflictingTerminalInventory"),
        (vec![&failed], "TerminalInventoryReportsFailure"),
        (vec![&other_path], "TerminalInventoryMissing"),
        (vec![&wrong_streams], "TerminalInventoryStreamCountMismatch"),
        (vec![&silent], "TerminalInventoryStemInvalid"),
        (vec![&malformed], "failed to finalize"),
    ];
    for (stop, reason) in cases {
        let (_dir, _, _, mut adapter) = contract_session(&[], &stop, true);
        let error = adapter.send(Request::Stop).unwrap_err().to_string();
        assert!(error.contains(reason), "{reason}: {error}");
        let events = adapter.poll_events().unwrap();
        assert!(committed_inventory(&events).is_none() && !has_clip(&events), "{reason}");
    }
    // Older engines (no terminal-inventory bit) keep v1 evidence and report no inventory.
    let (_dir, _, _, mut adapter) = contract_session(&[], &[], false);
    adapter.send(Request::Stop).unwrap();
    assert_eq!(committed_inventory(&adapter.poll_events().unwrap()), Some(None));
}

#[test]
fn engine_capability_bits_are_parsed_and_absent_for_older_engines() {
    let info = "section=system_info\nshadowless_engine_contract|1\nshadowless_audio_ready|1\nshadowless_audio_terminal_inventory|1\nshadowless_audio_commit_cleanup|1\n";
    let engine = crate::parse_engine_info(Some(info));
    assert!(engine.audio_ready && engine.terminal_inventory && engine.commit_cleanup);
    let old = crate::parse_engine_info(Some("section=system_info\nshadowless_engine_contract|1\nshadowless_audio_spool_commit|1\n"));
    assert!(!old.audio_ready && !old.terminal_inventory && !old.commit_cleanup);
    let elsewhere = crate::parse_engine_info(Some("section=gpu_info\nshadowless_audio_ready|1\n"));
    assert!(!elsewhere.audio_ready);
}

#[test]
fn failure_seen_while_waiting_for_the_inventory_rejects_the_save() {
    use contracts::{DynamicAudioEvent, TerminalInventory, TerminalKind, TerminalStem};
    for kind in [TerminalKind::Recording, TerminalKind::Replay] {
        let (_dir, output, _, mut adapter) = contract_session(&[], &[], true);
        adapter.dynamic_audio = true;
        let path = fs::canonicalize(output.join("session.mkv")).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        adapter.recorder.logs = rx;
        let inventory = TerminalInventory {
            kind, path: Some(path.clone()), streams: 2, success: true, reason: None, omitted: vec![], additional_omissions: 0,
            stems: vec![TerminalStem { index: 1, title: "Game".into(), spool: None, packets: 4, duration_us: 1, status: "included".into() }],
        };
        let finalized = Event::DynamicAudio(DynamicAudioEvent::Finalized { path: path.clone(), streams: 2 });
        tx.send(finalized).unwrap();
        let sender = thread::spawn(move || {
            thread::sleep(Duration::from_millis(60));
            tx.send(Event::DynamicAudio(DynamicAudioEvent::Degraded { reason: "InvalidRecorderContractEvent" })).unwrap();
            thread::sleep(Duration::from_millis(60));
            tx.send(Event::DynamicAudio(DynamicAudioEvent::Terminal(Box::new(inventory)))).unwrap();
            tx
        });
        let data = Some(path.to_str().unwrap().to_owned());
        let result = match kind {
            TerminalKind::Recording => adapter.publish_recording(data, true),
            TerminalKind::Replay => adapter.publish_clip(data),
        };
        drop(sender.join().unwrap());
        assert!(result.is_err(), "{kind:?}");
        assert!(!has_clip(&adapter.events), "{kind:?}");
    }
}

/// Physical test 2 (2026-12-10) exposed a contract mismatch: Core made every `app-failed` event permanent for the
/// session, although the engine scopes `route-unavailable` outages to the replay window and reports them in the
/// per-save inventory. (The exact trigger of that physical failure was not recorded; this pins the mismatch.)
#[test]
fn device_replay_saves_after_microphone_loss_and_audio_diagnostics() {
    use contracts::DynamicAudioEvent;
    let dir = TestDir::new();
    let mut adapter = dir.launch("normal", CaptureMode::Replay, TIMEOUT);
    adapter.device_audio = true;
    let (tx, rx) = std::sync::mpsc::channel();
    adapter.recorder.logs = rx;
    tx.send(Event::DynamicAudio(DynamicAudioEvent::Microphone {
        source: "default_input".into(), available: false,
    })).unwrap();
    tx.send(Event::DynamicAudio(DynamicAudioEvent::AppFailed {
        name: String::new(), reason: "input-unavailable".into(),
    })).unwrap();
    tx.send(Event::DynamicAudio(DynamicAudioEvent::Degraded { reason: "InvalidRecorderAudioEvent" })).unwrap();
    adapter.send(FULL_SAVE).unwrap();
    assert!(adapter.events.iter().any(|event| matches!(event, Event::DynamicAudio(
        DynamicAudioEvent::Microphone { available: false, .. }))));
    assert!(has_clip(&adapter.events));
}

#[test]
fn replay_route_outages_are_judged_per_save_and_other_failures_stay_permanent() {
    use contracts::{DynamicAudioEvent, TerminalInventory, TerminalKind, TerminalStem};
    let outage = |reason: &str| Event::DynamicAudio(DynamicAudioEvent::AppFailed { name: "Browser".into(), reason: reason.into() });
    // Run one replay save: `before` are engine events seen first, then the save's terminal inventory.
    let save = |inventory_negotiated: bool, before: Vec<Event>, omitted: Vec<(String, String)>| {
        let (_dir, output, _, mut adapter) = contract_session(&[], &[], inventory_negotiated);
        adapter.dynamic_audio = true;
        adapter.mode = CaptureMode::Replay;
        let mut results = Vec::new();
        let (tx, rx) = std::sync::mpsc::channel();
        adapter.recorder.logs = rx;
        for event in before { tx.send(event).unwrap(); }
        // Two consecutive saves: the first window may overlap the outage, the second has aged past it.
        for (n, omitted) in [omitted, vec![]].into_iter().enumerate() {
            let name = format!("replay-{n}.mkv");
            fs::write(output.join(&name), b"synthetic replay").unwrap();
            let path = fs::canonicalize(output.join(&name)).unwrap();
            tx.send(Event::DynamicAudio(DynamicAudioEvent::Terminal(Box::new(TerminalInventory {
                kind: TerminalKind::Replay, path: Some(path.clone()), streams: 2, success: true, reason: None,
                omitted, additional_omissions: 0,
                stems: vec![TerminalStem { index: 1, title: "Game".into(), spool: None, packets: 4, duration_us: 1, status: "included".into() }],
            })))).unwrap();
            // The real save path: `send_request` drains the engine log and gates on the session flag before asking the
            // engine; the engine's reply then goes through `publish_clip` with the save's own inventory.
            adapter.drain_markers();
            let result = if adapter.replay_audio_incomplete {
                adapter.send(FULL_SAVE).map_err(|error| error.to_string())
            } else {
                adapter.publish_clip(Some(path.to_str().unwrap().to_owned())).map_err(|error| error.to_string())
            };
            let published = adapter.poll_events().unwrap().iter().any(|event| matches!(event, Event::ClipSaved { .. }));
            assert_eq!(result.is_ok(), published, "a clip is published exactly when the save succeeds");
            results.push(result);
        }
        results
    };
    let in_window = || vec![("Browser".to_owned(), "route-unavailable".to_owned())];

    // Per-app route-unavailable on a replay save keeps the clip (with the omission warning) instead of discarding it.
    let [first, second] = <[_; 2]>::try_from(save(true, vec![outage("route-unavailable")], in_window())).unwrap();
    first.expect("a single app route outage keeps the replay clip with a warning");
    second.expect("a later window without the outage saves");
    // Fatal omissions (router disconnect, route history loss, discovery pending) still reject the replay.
    for fatal in [
        vec![("PipeWire routes".to_owned(), "router-disconnected".to_owned())],
        vec![("PipeWire route history".to_owned(), "route-unavailable".to_owned())],
        vec![("Browser".to_owned(), "discovery-pending-at-save".to_owned())],
    ] {
        let [first, second] = <[_; 2]>::try_from(save(true, vec![], fatal.clone())).unwrap();
        assert!(first.unwrap_err().contains("TerminalInventoryOmitsSources"), "{fatal:?}");
        second.expect("a later clean window saves");
    }
    // An outage outside the saved window: the engine reports no omission, and the save succeeds at once.
    assert!(save(true, vec![outage("route-unavailable")], vec![]).iter().all(Result::is_ok));
    // Permanent failures stay fail-closed for the whole buffer, even with a clean inventory.
    for before in [vec![outage("input-open")], vec![outage("spool-open")],
        vec![Event::DynamicAudio(DynamicAudioEvent::Degraded { reason: "AudioRouterLost" })],
        vec![Event::DynamicAudio(DynamicAudioEvent::Degraded { reason: "InvalidRecorderAudioEvent" })]] {
        let label = format!("{before:?}");
        for result in save(true, before, vec![]) {
            let error = result.unwrap_err(); assert!(error.contains("Replay audio is incomplete"), "{label}: {error}");
        }
    }
    // Older engines (no per-save inventory) cannot scope an outage: it stays permanent.
    for result in save(false, vec![outage("route-unavailable")], vec![]) {
        assert!(result.unwrap_err().contains("Replay audio is incomplete"));
    }
}

/// 0.3 parity (owner RC9 report): a selected output device never downgrades automatic routing to one mixed PC track.
/// As in 0.3's dynamic mode, per-application capture covers every output and says so.
#[test]
fn automatic_dynamic_routing_keeps_per_app_capture_with_a_selected_output() {
    use contracts::{AudioConfig, AudioRouting};
    let dir = TestDir::new();
    let caps = Capabilities {
        engine_info: Some(crate::parse_engine_info(Some(fake::info("dynamic")))),
        separate_mic: true,
        dynamic_audio_tracks: Some(6),
        ..Default::default()
    };
    let backend = GsrBackend::configured(
        |_, _, _| panic!("resolution only"),
        caps.clone(), dir.0.clone(), TIMEOUT, TIMEOUT, Default::default, None,
    ).with_group_routing(true).with_dynamic_audio_default(true)
        .with_audio_discovery(|_| Ok(Vec::new()), || contracts::AppAudioSupport::Supported);
    let requested = AudioConfig { output_device: Some("alsa_output.usb-headset.monitor".into()), ..Default::default() };
    let effective = backend.resolve_audio(&requested, &caps);
    assert_eq!(effective.config.routing, AudioRouting::Dynamic);
    assert_eq!(effective.config.output_device, None, "dynamic capture covers every output");
    assert!(effective.fallback.iter().any(|reason| reason == "DynamicAudioUsesAllOutputs"), "{:?}", effective.fallback);
    assert!(!effective.fallback.iter().any(|reason| reason == "ReducedCapabilityStaticAudio"), "{:?}", effective.fallback);
}

/// Codex review of f8041b1: automatic routing must never block Instant Replay. When the dynamic-audio spool cannot be
/// prepared (e.g. an unusable `.shadowless-spool`), automatic routing starts on static audio and says so; an explicit
/// dynamic request still fails loudly.
#[test]
fn automatic_routing_falls_back_to_static_when_the_spool_is_unavailable() {
    use contracts::{AudioConfig, AudioRouting, CaptureConfig, RecoveryPolicy, Supervisor};
    struct BrokenSpool;
    impl contracts::CaptureLaunch for BrokenSpool {
        fn prepare(&mut self, _: CaptureMode, _: &Capabilities, config: &contracts::CaptureConfig)
            -> Result<Option<contracts::AudioSpoolLaunch>, contracts::BackendError> {
            if config.audio.as_ref().is_some_and(|audio| audio.routing == AudioRouting::Dynamic) {
                Err(contracts::BackendError::Transient("Audio spool: permission denied".into()))
            } else {
                Ok(None)
            }
        }
        fn started(&mut self) {}
        fn aborted(&mut self) {}
    }
    let dir = TestDir::new();
    let output = dir.0.join("clips");
    let socket = can_use_unix_socket(&dir.0);
    let engine_info = crate::parse_engine_info(Some(fake::info("dynamic")));
    let caps = Capabilities {
        engine_info: Some(engine_info.clone()), dynamic_audio_tracks: engine_info.dynamic_tracks(),
        separate_mic: true, ..Default::default()
    };
    let launch_output = output.clone();
    let mut backend = GsrBackend::configured(
        move |_, _, _| {
            // Only the static fallback ever launches (the broken spool refuses dynamic before any engine starts).
            let mut command = fake_command("core-serve", &launch_output, socket);
            command.env("GSR_TEST_READY_MODE", "replay");
            Ok(command)
        },
        caps, output.clone(), TIMEOUT, TIMEOUT, Default::default, None,
    ).with_group_routing(true).with_dynamic_audio_default(true);
    if !socket {
        backend.test_transport = Some(output.join(".ipc"));
    }
    let supervisor = Supervisor::with_capture_launch(backend, RecoveryPolicy {
        max_attempts: 0, initial_delay: Duration::ZERO, max_delay: Duration::ZERO,
    }, Some(Box::new(BrokenSpool)));
    let config = |routing| CaptureConfig {
        audio: Some(AudioConfig { routing, output_device: Some("sink.monitor".into()), ..Default::default() }),
        ..Default::default()
    };
    assert!(supervisor.start_configured(CaptureMode::Replay, AudioPlan::Mixed, config(AudioRouting::Dynamic)).is_err());
    supervisor.start_configured(CaptureMode::Replay, AudioPlan::Mixed, config(AudioRouting::Auto)).unwrap();
    let effective = supervisor.audio_status().unwrap().effective.unwrap();
    assert_eq!(effective.config.routing, AudioRouting::Static);
    assert_eq!(effective.config.output_device.as_deref(), Some("sink.monitor"), "the selected output is used again");
    assert_eq!(effective.fallback[..2], ["ReducedCapabilityStaticAudio".to_owned(), "AudioSpoolUnavailable".to_owned()]);
    let _ = supervisor.stop();   // the fake "core-serve" engine's stop reply is not what this test checks
}

/// Explicit groups (static per-app tracks) with a selected output used to drop isolation: PC became the selected
/// device's whole monitor, so grouped apps were recorded twice and ungrouped apps on another output were lost. As in
/// dynamic routing (and 0.3), per-app separation wins over the selected device: PC is the remainder of every output.
#[test]
fn explicit_groups_with_a_selected_output_keep_apps_out_of_the_pc_track() {
    use contracts::{AppIdentity, AudioConfig, AudioRouting, AudioTrack, TrackRole};
    use std::num::NonZeroU8;
    let dir = TestDir::new();
    let caps = Capabilities { per_app_audio: true, separate_mic: true, dynamic_audio_tracks: Some(6), ..Default::default() };
    let backend = GsrBackend::configured(
        |_, _, _| panic!("resolution only"), caps.clone(), dir.0.clone(), TIMEOUT, TIMEOUT, Default::default, None,
    ).with_group_routing(true).with_dynamic_audio_default(true)
        .with_audio_discovery(|_| Ok(vec![contracts::AudioEntry {
            kind: contracts::AudioEntryKind::Output, id: "sink.monitor".into(), label: "USB".into(), is_default: false,
        }]), || contracts::AppAudioSupport::Supported);
    let track = |n: u8, role| AudioTrack { number: NonZeroU8::new(n).unwrap(), role };
    let requested = AudioConfig {
        routing: AudioRouting::Auto,
        plan: AudioPlan::Tracks(vec![track(1, TrackRole::Application(AppIdentity("Discord".into()))), track(2, TrackRole::System)]),
        explicit_routes: true, isolate_apps: true, system_enabled: Some(true),
        output_device: Some("sink.monitor".into()),
        ..Default::default()
    };
    let effective = backend.resolve_audio(&requested, &caps);
    assert!(effective.config.isolate_apps, "{:?}", effective.fallback);
    assert_eq!(effective.config.output_device, None, "PC is every output's remainder, not one device's monitor");
    assert!(effective.fallback.iter().any(|reason| reason == "DynamicAudioUsesAllOutputs"));
    assert!(!effective.fallback.iter().any(|reason| reason == "IsolationUnavailable"));
}

#[test]
fn live_audio_capabilities_reuse_session_app_support_without_reprobing() {
    use contracts::{AppAudioSupport, AudioConfig, AudioRouting, CaptureConfig};

    let dir = TestDir::new();
    let socket = can_use_unix_socket(&dir.0);
    let probes = Arc::new(AtomicU32::new(0));
    let counted = Arc::clone(&probes);
    let caps = Capabilities {
        per_app_audio: true,
        separate_mic: true,
        engine_info: Some(crate::parse_engine_info(Some(fake::info("dynamic")))),
        ..Default::default()
    };
    let output = dir.0.join("clips");
    let launch_output = output.clone();
    let mut backend = GsrBackend::configured(
        move |_, _, _| Ok(fake_command("core-serve", &launch_output, socket)),
        caps.clone(), output.clone(), TIMEOUT, TIMEOUT, Default::default, None,
    ).with_audio_discovery(
        |_| Ok(vec![
            contracts::AudioEntry { kind: contracts::AudioEntryKind::Output, id: "default_output".into(), label: "Out".into(), is_default: true },
            contracts::AudioEntry { kind: contracts::AudioEntryKind::Input, id: "default_input".into(), label: "Mic".into(), is_default: true },
        ]),
        move || {
            counted.fetch_add(1, Ordering::Relaxed);
            AppAudioSupport::Supported
        },
    );
    if !socket {
        backend.test_transport = Some(output.join(".ipc"));
    }
    let requested = AudioConfig {
        routing: AudioRouting::Device,
        system_enabled: Some(true),
        mic_enabled: Some(true),
        ..Default::default()
    };
    let effective = backend.resolve_audio(&requested, &caps).config;
    assert_eq!(probes.load(Ordering::Relaxed), 1);

    backend.start_configured(CaptureMode::Replay, &effective.plan, &CaptureConfig {
        audio: Some(effective.clone()), ..Default::default()
    }).unwrap();
    assert_eq!(probes.load(Ordering::Relaxed), 1, "start_session should reuse the support probed in resolve_audio");

    let live_caps = backend.audio_capabilities().unwrap();
    assert_eq!(live_caps.app_support, AppAudioSupport::Supported);
    assert!(live_caps.live_levels);
    assert_eq!(probes.load(Ordering::Relaxed), 1, "live audio_capabilities must not re-probe the engine");

    backend.stop();
    let _ = backend.audio_capabilities().unwrap();
    assert_eq!(probes.load(Ordering::Relaxed), 2, "idle audio_capabilities should probe fresh again");
}
