use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Write},
    os::unix::fs::{symlink, PermissionsExt},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    process, thread,
    time::Duration,
};

pub(super) const REPLAY_ERROR: &str = "Replay audio is incomplete: PipeWire routes (router-disconnected)";

#[allow(dead_code)] // The shared Core lifecycle fixture only exercises recording.
pub(super) fn info(scenario: &str) -> &'static str {
    if scenario == "dynamic" || scenario.starts_with("spool-") {
        "section=system_info\nsupports_app_audio|yes\nshadowless_engine_contract|1\nshadowless_recording_position|1\nshadowless_dynamic_audio|1\nshadowless_dynamic_audio_max_apps|17\nshadowless_audio_manifest|1\nshadowless_audio_overflow|1\nshadowless_audio_spool_commit|1\nshadowless_live_gain|1\nshadowless_mic_hotplug|1\nshadowless_audio_ready|1\nshadowless_audio_terminal_inventory|1\nsection=capture_options\nfocused\n"
    } else if scenario == "dynamic-old" {
        // An engine-fix2-era engine: dynamic audio without the ready acknowledgement or terminal inventory.
        "section=system_info\nsupports_app_audio|yes\nshadowless_engine_contract|1\nshadowless_recording_position|1\nshadowless_dynamic_audio|1\nshadowless_dynamic_audio_max_apps|17\nshadowless_audio_manifest|1\nshadowless_audio_overflow|1\nshadowless_audio_spool_commit|1\nshadowless_live_gain|1\nshadowless_mic_hotplug|1\nsection=capture_options\nfocused\n"
    } else {
        "section=system_info\nsupports_app_audio|yes\nsection=capture_options\nfocused\n"
    }
}

pub(super) fn run(scenario: &str, output: &Path, socket: &Path, use_socket: bool) {
    if scenario.starts_with("spool-") {
        run_spool(scenario, output, socket, use_socket);
        return;
    }
    // A full-contract engine acknowledges every dynamic startup (after it published its first events below).
    let acknowledge = || {
        if std::env::var("SHADOWLESS_DYNAMIC_AUDIO").as_deref() != Ok("1") {
            return;
        }
        let Some(spool) = std::env::var_os("SHADOWLESS_AUDIO_SPOOL_DIR").map(PathBuf::from) else { return };
        let args: Vec<String> = std::env::args().collect();
        let forced = std::env::var("GSR_TEST_READY_MODE").ok();
        let (mode, ready) = if forced.as_deref() == Some("replay") {
            ("replay", spool.clone())
        } else if args.iter().any(|a| a == "-ro") {
            ("both", spool.join("shadowless-audio-fake"))
        } else if args.iter().any(|a| a == "-r") {
            ("replay", spool.clone())
        } else {
            ("recording", spool.join("shadowless-audio-fake"))
        };
        eprintln!(r#"gsr info: shadowless-engine-contract: shadowless-audio-ready: {{"mode":"{mode}","spool":"{}"}}"#, ready.display());
    };
    acknowledge();
    if scenario == "dynamic" {
        assert_eq!(std::env::var("SHADOWLESS_DYNAMIC_AUDIO").unwrap(), "1");
        assert_eq!(std::env::var("SHADOWLESS_GAME_AUDIO_APP").unwrap(), "Selected Game");
        assert!(std::env::var("SHADOWLESS_GSR_PARENT_PID").unwrap().parse::<u32>().unwrap() > 1);
        let spool = PathBuf::from(std::env::var_os("SHADOWLESS_AUDIO_SPOOL_DIR").unwrap());
        assert!(spool.is_absolute() && spool.starts_with(output));
        assert_eq!(spool.metadata().unwrap().permissions().mode() & 0o777, 0o700);
        let apps = PathBuf::from(std::env::var_os("SHADOWLESS_AUDIO_APPS_FILE").unwrap());
        assert_eq!(apps.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        assert!(fs::read_to_string(&apps).unwrap().contains(r#""Selected Game":{"game":true,"included":true}"#));
        fs::write(output.join("apps-path"), apps.to_str().unwrap()).unwrap();
        let levels = std::env::var_os("SHADOWLESS_AUDIO_LEVELS_FILE").unwrap();
        fs::write(output.join("levels-path"), Path::new(&levels).to_str().unwrap()).unwrap();
        eprintln!(r#"gsr info: shadowless-audio-app: {{"name":"Discord \"🚀\"","game":false}}"#);
        eprintln!(r#"gsr info: shadowless-audio-app-failed: {{"name":"Bad","reason":"unavailable"}}"#);
        eprintln!(r#"gsr info: shadowless-audio-overflow: {{"name":"Overflow"}}"#);
        eprintln!(r#"gsr info: shadowless-audio-overflow: {{"name":"Malformed",}}"#);
    }
    let listener = if use_socket {
        let listener = UnixListener::bind(socket).unwrap();
        fs::set_permissions(socket, fs::Permissions::from_mode(0o600)).unwrap();
        Some(listener)
    } else {
        fs::create_dir(output.join(".ipc")).unwrap();
        None
    };
    let attempts = output.join("requests");
    let clip = output.join("clip \"🚀\".mp4");
    let clip_json = clip
        .to_str()
        .unwrap()
        .replace('"', "\\\"")
        .replace('🚀', "\\ud83d\\ude80");
    let mut count = 0;
    let mut awaiting_probe = matches!(scenario, "backend" | "backend-crash" | "core-serve" | "dynamic" | "simultaneous-stop");
    if scenario == "backend" {
        fs::write(output.join("waiting-to-dispatch"), "").unwrap();
        wait_for(output, "dispatch");
    }

    loop {
        let (request, mut stream) = match &listener {
            Some(listener) => {
                let (stream, _) = listener.accept().unwrap();
                let mut request = String::new();
                BufReader::new(&stream).read_line(&mut request).unwrap();
                (request, Reply::Socket(stream))
            }
            None => {
                let dir = output.join(".ipc");
                let next = if awaiting_probe { 0 } else { count + 1 };
                let request = format!("{next}.request");
                wait_for(&dir, &request);
                let request = fs::read_to_string(dir.join(request)).unwrap();
                (
                    request,
                    Reply::File {
                        file: File::create(dir.join(format!("{next}.reply"))).unwrap(),
                        done: dir.join(format!("{next}.done")),
                    },
                )
            }
        };
        if request.is_empty() {
            continue; // Listener probe.
        }
        if awaiting_probe {
            assert_eq!(request, "{\"id\":0,\"name\":\"shadowless-ready\"}\n");
            writeln!(
                stream,
                r#"{{"id":0,"result":"error","data":"unknown request name 'shadowless-ready'"}}"#
            )
            .unwrap();
            drop(stream);
            awaiting_probe = false;
            if scenario == "backend-crash" {
                wait_for(output, "exit");
                process::exit(42);
            }
            continue;
        }
        count += 1;
        fs::write(&attempts, count.to_string()).unwrap();
        let id = count;
        let name_and_data = match scenario {
            "markers" if count == 1 => r#""name":"start-replay-recording""#,
            "markers" => r#""name":"stop-replay-recording""#,
            "simultaneous-stop" | "record-off-timeout" if count == 1 => r#""name":"start-replay-recording""#,
            "simultaneous-stop" | "record-off-timeout" if count == 2 => r#""name":"stop-replay-recording""#,
            "simultaneous-stop" | "record-off-timeout" => r#""name":"stop""#,
            "pause" => r#""name":"set-paused","data":true"#,
            "position" => r#""name":"shadowless-recording-position""#,
            "stop" | "failed-stop" | "crash-stop" | "replay-stop" | "dynamic" | "long-finalize" => r#""name":"stop""#,
            "backend" | "core-serve" if count == 2 => r#""name":"stop""#,
            "slow" => r#""name":"save-replay","data":{"seconds":12,"restart-replay":false}"#,
            _ => r#""name":"save-replay""#,
        };
        assert_eq!(request, format!("{{\"id\":{id},{name_and_data}}}\n"));

        match scenario {
            "crash" => {
                drop(stream);
                process::exit(42);
            }
            "error" if count == 1 => {
                writeln!(
                    stream,
                    r#"{{"id":{id},"result":"error","data":"{REPLAY_ERROR}"}}"#
                )
                .unwrap();
                continue;
            }
            "keyframe" => {
                eprintln!("gsr error: failed to save replay: failed to find a video keyframe. perhaps replay was saved too fast, before anything has been recorded");
                println!("gsr error: Failed to save replay");
                writeln!(
                    stream,
                    r#"{{"id":{id},"result":"error","data":"failed to save the replay"}}"#
                )
                .unwrap();
                continue;
            }
            "disconnect" | "timeout" => {
                write!(stream, r#"{{"id":{id},"result":"ok""#).unwrap();
                if scenario == "timeout" {
                    thread::sleep(Duration::from_millis(250));
                }
                drop(stream);
                fs::write(&clip, b"late clip").unwrap();
                println!("{}", clip.display());
                continue;
            }
            "position" => {
                let data = if count == 1 {
                    fs::write(&clip, b"recording").unwrap();
                    format!("1250000 {clip_json}")
                } else {
                    String::from("idle")
                };
                writeln!(stream, r#"{{"id":{id},"result":"ok","data":"{data}"}}"#).unwrap();
                continue;
            }
            "markers" if count == 1 => {
                writeln!(stream, r#"{{"id":{id},"result":"ok"}}"#).unwrap();
                wait_for(output, "release");
                eprintln!("gsr info: Started recording");
                continue;
            }
            "simultaneous-stop" | "record-off-timeout" if count == 1 => {
                eprintln!("gsr info: Started recording");
                writeln!(stream, r#"{{"id":{id},"result":"ok"}}"#).unwrap();
                continue;
            }
            "record-off-timeout" if count == 2 => {
                // Leave the reply incomplete until the caller abandons it.
                write!(stream, "{{").unwrap();
                thread::sleep(Duration::from_millis(145));
                continue;
            }
            "simultaneous-stop" | "record-off-timeout" if count == 3 => {
                writeln!(stream, r#"{{"id":{id},"result":"ok"}}"#).unwrap();
                return;
            }
            "pause" => {
                writeln!(stream, r#"{{"id":{id},"result":"ok"}}"#).unwrap();
                wait_for(output, "release");
                eprintln!("gsr info: Paused");
                continue;
            }
            "markers" => eprintln!("gsr info: Stopped recording"),
            "failed-stop" => println!("gsr error: Failed to save recording"),
            "dynamic" => {
                eprintln!("gsr info: shadowless-audio-finalizing: progress");
                eprintln!(r#"gsr info: shadowless-audio-finalized: {{"path":"{clip_json}","streams":3}}"#);
                eprintln!(concat!(r#"gsr info: shadowless-engine-contract: shadowless-audio-recording-result: {{"path":"{}","streams":3,"success":true,"reason":null,"stems":["#,
                    r#"{{"index":1,"title":"Microphone","spool":null,"packets":40,"duration_us":900000,"status":"included","reason":null}},"#,
                    r#"{{"index":2,"title":"PC (other)","spool":null,"packets":40,"duration_us":900000,"status":"included","reason":null}}],"omitted":[],"additional_omissions":0}}"#), clip_json);
            }
            "long-finalize" => {
                for _ in 0..5 {
                    eprintln!("gsr info: shadowless-audio-finalizing: progress");
                    thread::sleep(Duration::from_millis(60));
                }
            }
            "replay-stop" | "backend" | "core-serve" if name_and_data == r#""name":"stop""# => {
                writeln!(stream, r#"{{"id":{id},"result":"ok"}}"#).unwrap();
                return;
            }
            _ => {}
        }

        let reply_path = match scenario {
            "outside" | "symlink" => {
                let outside = output.with_extension("outside");
                fs::create_dir_all(&outside).unwrap();
                let outside = outside.join("clip.mp4");
                fs::write(&outside, b"outside").unwrap();
                if scenario == "symlink" {
                    symlink(outside, &clip).unwrap();
                    clip_json.clone()
                } else {
                    outside.to_str().unwrap().to_owned()
                }
            }
            "empty" => {
                fs::write(&clip, b"").unwrap();
                clip_json.clone()
            }
            "missing" => clip_json.clone(),
            _ => {
                fs::write(&clip, b"clip bytes").unwrap();
                clip_json.clone()
            }
        };
        if scenario != "dynamic" && std::env::var("SHADOWLESS_DYNAMIC_AUDIO").as_deref() == Ok("1") {
            // A full-contract engine reports what a dynamic replay save contains before replying.
            eprintln!(concat!(r#"gsr info: shadowless-engine-contract: shadowless-audio-replay-finalized: {{"path":"{}","streams":2,"success":true,"reason":null,"stems":["#,
                r#"{{"index":1,"title":"PC (other)","spool":null,"packets":40,"duration_us":900000,"status":"included","reason":null}}],"omitted":[],"additional_omissions":0}}"#), reply_path);
        }
        println!("{}", clip.display());
        // Use a different field order and write the reply in two chunks.
        write!(stream, r#"{{ "data": "{reply_path}", "#).unwrap();
        if scenario == "slow" {
            fs::write(output.join("saving"), b"").unwrap();
            wait_for(output, "release");
        }
        let reply_id = if scenario == "wrong-id" { id + 1 } else { id };
        writeln!(stream, r#""id": {reply_id}, "result": "ok" }}"#).unwrap();
        match scenario {
            "stop" | "failed-stop" | "dynamic" | "long-finalize" => return,
            "crash-stop" => process::exit(42),
            _ => {}
        }
    }
}

pub(super) fn write_spool(spool: &Path, output: &Path) -> PathBuf {
    let base = output.join(format!("{}.mkv", spool.file_name().unwrap().to_str().unwrap()));
    fs::copy(output.join("base.mkv"), &base).unwrap();
    let dir = spool.join("shadowless-audio-fake");
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    fs::copy(output.join("stem.mkv"), dir.join("0.mkv")).unwrap();
    fs::write(
        dir.join("manifest.json"),
        format!(r#"{{"version":1,"base":"{}","origin_us":0,"stems":[{{"index":0,"file":"0.mkv","kind":"app","name":"App: Synthetic","app":"Synthetic","stream_index":1,"first_audio_frame_us":0}}]}}"#, base.display()),
    ).unwrap();
    base
}

fn run_spool(scenario: &str, output: &Path, socket: &Path, use_socket: bool) {
    let spool = PathBuf::from(std::env::var_os("SHADOWLESS_AUDIO_SPOOL_DIR").unwrap());
    let base = (scenario != "spool-replay").then(|| write_spool(&spool, output));
    // Scripted engine-contract lines: `{spool}` and `{base}` expand to the session paths.
    let script = |key: &str| {
        let Some(path) = std::env::var_os(key) else { return };
        for line in fs::read_to_string(path).unwrap().lines() {
            let line = line.replace("{spool}", spool.to_str().unwrap());
            eprintln!("{}", base.as_ref().map_or(line.clone(), |base| line.replace("{base}", base.to_str().unwrap())));
        }
    };
    script("GSR_TEST_START_LINES");
    let listener = if use_socket {
        let listener = UnixListener::bind(socket).unwrap();
        fs::set_permissions(socket, fs::Permissions::from_mode(0o600)).unwrap();
        Some(listener)
    } else {
        fs::create_dir(output.join(".ipc")).unwrap();
        None
    };
    let mut next = 0;
    loop {
        let (request, mut stream) = match &listener {
            Some(listener) => {
                let (stream, _) = listener.accept().unwrap();
                let mut request = String::new();
                BufReader::new(&stream).read_line(&mut request).unwrap();
                (request, Reply::Socket(stream))
            }
            None => {
                let dir = output.join(".ipc");
                let request = format!("{next}.request");
                wait_for(&dir, &request);
                let request = fs::read_to_string(dir.join(request)).unwrap();
                let stream = Reply::File {
                    file: File::create(dir.join(format!("{next}.reply"))).unwrap(),
                    done: dir.join(format!("{next}.done")),
                };
                next += 1;
                (request, stream)
            }
        };
        let Some(id) = request.strip_prefix("{\"id\":").and_then(|rest| rest.split(',').next()) else {
            continue;
        };
        if id == "0" {
            writeln!(stream, r#"{{"id":0,"result":"error","data":"unknown request name 'shadowless-ready'"}}"#).unwrap();
            drop(stream);
            if scenario == "spool-crash" {
                wait_for(output, "crash-now");
                process::exit(42);
            }
        } else if request.contains(r#""name":"shadowless-recording-position""#) {
            writeln!(stream, r#"{{"id":{id},"result":"ok","data":"0 {}"}}"#, base.as_ref().unwrap().display()).unwrap();
        } else {
            assert!(request.contains(r#""name":"stop""#), "{request}");
            match scenario {
                "spool-reject" => {
                    eprintln!(r#"gsr info: shadowless-audio-finalized: {{"path":"{}","streams":2}}"#, base.as_ref().unwrap().display());
                    writeln!(stream, r#"{{"id":{id},"result":"error","data":"could not finalize"}}"#).unwrap();
                }
                "spool-replay" => writeln!(stream, r#"{{"id":{id},"result":"ok"}}"#).unwrap(),
                _ => {
                    let base = base.as_ref().unwrap();
                    if scenario == "spool-normal" {
                        fs::copy(output.join("final.mkv"), base).unwrap();
                    }
                    eprintln!("gsr info: shadowless-audio-finalizing: progress");
                    script("GSR_TEST_STOP_LINES");
                    if scenario != "spool-no-event" {
                        eprintln!(r#"gsr info: shadowless-audio-finalized: {{"path":"{}","streams":2}}"#, base.display());
                    }
                    writeln!(stream, r#"{{"id":{id},"result":"ok","data":"{}"}}"#, base.display()).unwrap();
                }
            }
            return;
        }
    }
}

enum Reply {
    Socket(UnixStream),
    File { file: File, done: PathBuf },
}

impl Write for Reply {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self {
            Self::Socket(stream) => stream.write(bytes),
            Self::File { file, .. } => file.write(bytes),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Socket(stream) => stream.flush(),
            Self::File { file, .. } => file.flush(),
        }
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        if let Self::File { done, .. } = self {
            fs::write(done, b"").unwrap();
        }
    }
}

fn wait_for(dir: &Path, file: &str) {
    while !dir.join(file).exists() {
        thread::sleep(Duration::from_millis(5));
    }
}
