use crate::Event;
use contracts::{AppAudioPreferences, OverlayScene};
use std::{
    collections::BTreeMap,
    fs::{self, DirBuilder},
    io::{self, BufRead, BufReader, Read},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

pub(crate) struct Recorder {
    child: Child,
    pub(crate) logs: Receiver<Event>,
    runtime: RuntimeDir,
    apps: Option<AppAudioPreferences>,
    registered: BTreeMap<String, String>,
    overlays: bool,
}

impl Recorder {
    pub(crate) fn spawn(
        mut command: Command,
        levels: Option<&contracts::AudioLevels>,
        apps: Option<&AppAudioPreferences>,
        overlays: Option<&OverlayScene>,
    ) -> io::Result<Self> {
        let runtime = RuntimeDir::create()?;
        let registered = BTreeMap::new();
        if let Some(apps) = apps {
            let path = runtime.0.join("audio-apps.json");
            write_apps(&path, apps, &registered)?;
            command.env("SHADOWLESS_AUDIO_APPS_FILE", path);
        }
        if let Some(levels) = levels {
            let path = runtime.0.join("audio-levels");
            crate::audio::write_levels(&path, levels)?;
            command.env("SHADOWLESS_AUDIO_LEVELS_FILE", path);
        }
        command.env_remove("SHADOWLESS_CAPTURE_OVERLAYS_FILE");
        let overlays = overlays.is_some_and(|scene| {
            let path = runtime.0.join("capture-overlays");
            match write_overlays(&path, scene) {
                Ok(()) => { command.env("SHADOWLESS_CAPTURE_OVERLAYS_FILE", path); true }
                Err(error) => { eprintln!("Shadowless: could not prepare capture overlays: {error}"); false }
            }
        });
        let child = command
            .arg("-ipc")
            .arg(runtime.socket())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let (tx, logs) = mpsc::channel();
        let mut recorder = Self {
            child,
            logs,
            runtime,
            apps: apps.cloned(),
            registered,
            overlays,
        };
        let stdout = recorder.child.stdout.take().expect("stdout was piped");
        let stderr = recorder.child.stderr.take().expect("stderr was piped");
        thread::Builder::new().spawn({
            let tx = tx.clone();
            move || read_log(stdout, tx)
        })?;
        thread::Builder::new().spawn(move || read_log(stderr, tx))?;
        Ok(recorder)
    }

    pub(crate) fn levels_path(&self) -> PathBuf {
        self.runtime.0.join("audio-levels")
    }

    pub(crate) fn update_overlays(&self, scene: &OverlayScene) -> Result<(), contracts::BackendError> {
        if !self.overlays {
            return Err(contracts::BackendError::Unsupported);
        }
        write_overlays(&self.runtime.0.join("capture-overlays"), scene)
            .map_err(crate::backend_io)
    }

    pub(crate) fn register_app(&mut self, name: &str) -> io::Result<()> {
        let Some(apps) = &self.apps else { return Ok(()) };
        let key = name.to_ascii_lowercase();
        if self.registered.contains_key(&key) {
            return Ok(());
        }
        if self.registered.len() >= 64 {
            return Err(io::Error::other("Too many registered audio applications"));
        }
        self.registered.insert(key.clone(), name.into());
        let result = write_apps(&self.runtime.0.join("audio-apps.json"), apps, &self.registered);
        if result.is_err() {
            self.registered.remove(&key);
        }
        result
    }

    pub(crate) fn update_apps(&mut self, apps: &AppAudioPreferences) -> io::Result<()> {
        if self.apps.is_some() {
            write_apps(&self.runtime.0.join("audio-apps.json"), apps, &self.registered)?;
            self.apps = Some(apps.clone());
        }
        Ok(())
    }

    pub(crate) fn socket(&self) -> PathBuf {
        self.runtime.socket()
    }

    pub(crate) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }
}

/// The recorder sees a complete old or new scene, even during a live edit.
fn write_overlays(path: &Path, scene: &OverlayScene) -> io::Result<()> {
    use std::fmt::Write;
    let mut contents = String::from("SL1\n");
    if scene.enabled {
        for layer in scene.layers.iter().filter(|layer| layer.enabled && layer.opacity > 0) {
            let unit = |value: f64| (value * 10_000.0).round() as u32;
            let (width, height) = (unit(layer.width), unit(layer.height));
            let (x, y) = (unit(layer.x).min(10000 - width), unit(layer.y).min(10000 - height));
            writeln!(contents, "{x}\t{y}\t{width}\t{height}\t{}\t{}", layer.opacity, layer.path).unwrap();
        }
    }
    let next = path.with_extension("next");
    fs::write(&next, contents)?;
    fs::rename(next, path)
}

fn write_apps(
    path: &Path, prefs: &AppAudioPreferences, registered: &BTreeMap<String, String>,
) -> io::Result<()> {
    let mut names = registered.clone();
    // The own player is listed up front so its stem is silenced from its first sample (engine patch 0414).
    let own = contracts::OWN_PLAYER_AUDIO_NAME.to_owned();
    for name in prefs.choices.keys().chain(&prefs.disabled).chain(&prefs.selected_game).chain([&own]) {
        names.entry(name.to_ascii_lowercase()).or_insert_with(|| name.clone());
    }
    let entries = names.values().map(|name| {
        let (_, choice) = prefs.classify(name);
        format!(r#"{}:{{"game":{},"included":{}}}"#, crate::wire::json_string(name), choice.game, choice.included)
    }).collect::<Vec<_>>();
    let snapshot = format!("{{{}}}\n", entries.join(","));
    // Current GSR reads into a 65537-byte buffer including its terminator
    // and rejects a file that fills the entire buffer.
    if snapshot.len() > 65536 {
        return Err(io::Error::other("Application choices exceed the recorder limit"));
    }
    crate::audio::write_atomic(path, &snapshot)
}

impl Drop for Recorder {
    fn drop(&mut self) {
        // Normal shutdown uses IPC. This is the fallback for an abandoned session.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct RuntimeDir(PathBuf);

impl RuntimeDir {
    fn create() -> io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        loop {
            // Keep the path short enough for sockaddr_un, independently of XDG_RUNTIME_DIR.
            let path = Path::new("/tmp").join(format!(
                "shadowless-gsr-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
    }

    fn socket(&self) -> PathBuf {
        self.0.join("gsr.sock")
    }
}

impl Drop for RuntimeDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn read_log(pipe: impl Read, tx: Sender<Event>) {
    if let Err(err) = read_markers(BufReader::new(pipe), &tx) {
        let _ = tx.send(Event::Diagnostic(format!("Cannot read GSR log: {err}")));
    }
}

fn read_markers(mut pipe: impl BufRead, tx: &Sender<Event>) -> io::Result<()> {
    const LINE_LIMIT: usize = 4096;
    let contract_prefix = crate::contract_events::PREFIX.as_bytes();
    let mut line = Vec::new();
    loop {
        line.clear();
        if line.capacity() > 64 * 1024 {
            // One large inventory must not pin its buffer for the rest of the session.
            line.shrink_to(LINE_LIMIT);
        }
        // Contract events may carry a full terminal inventory (bounded at 2 MiB); everything else keeps the
        // 4 KiB bound. Read the short bound first and extend only for a contract-prefixed line.
        let count = pipe
            .by_ref()
            .take((LINE_LIMIT + 1) as u64)
            .read_until(b'\n', &mut line)?;
        if count == 0 {
            return Ok(());
        }
        if line.starts_with(contract_prefix) {
            if line.len() > LINE_LIMIT && !line.ends_with(b"\n") {
                pipe.by_ref()
                    .take((crate::contract_events::LINE_LIMIT + 1 - line.len()) as u64)
                    .read_until(b'\n', &mut line)?;
            }
            let event = if line.len() > crate::contract_events::LINE_LIMIT {
                if !line.ends_with(b"\n") {
                    pipe.skip_until(b'\n')?;
                }
                Some(contracts::DynamicAudioEvent::Degraded { reason: "RecorderContractEventTooLong" })
            } else {
                match std::str::from_utf8(&line).map(|text| text.trim_end_matches(['\r', '\n'])) {
                    Ok(text) => match crate::contract_events::parse(text) {
                        crate::contract_events::Parsed::Event(event) => Some(event),
                        crate::contract_events::Parsed::Unknown => None,
                        crate::contract_events::Parsed::Invalid => {
                            Some(contracts::DynamicAudioEvent::Degraded { reason: "InvalidRecorderContractEvent" })
                        }
                    },
                    Err(_) => Some(contracts::DynamicAudioEvent::Degraded { reason: "InvalidRecorderContractEvent" }),
                }
            };
            if let Some(event) = event {
                if tx.send(Event::DynamicAudio(event)).is_err() { return Ok(()); }
            }
            continue;
        }
        if line.len() > LINE_LIMIT {
            if !line.ends_with(b"\n") {
                pipe.skip_until(b'\n')?;
            }
            if line.starts_with(b"gsr info: shadowless-audio-") {
                let event = contracts::DynamicAudioEvent::Degraded { reason: "RecorderAudioLogTooLong" };
                if tx.send(Event::DynamicAudio(event)).is_err() { return Ok(()); }
            }
            continue;
        }
        let Ok(line) = std::str::from_utf8(&line) else {
            if line.starts_with(b"gsr info: shadowless-audio-") {
                let _ = tx.send(Event::DynamicAudio(contracts::DynamicAudioEvent::Degraded {
                    reason: "InvalidRecorderAudioEvent",
                }));
            }
            continue;
        };
        let line = line.trim_end_matches(['\r', '\n']);
        let event = match line {
            "gsr info: Started recording" => Event::RecordingChanged(true),
            "gsr info: Stopped recording" => Event::RecordingChanged(false),
            "gsr info: Paused" => Event::PauseChanged(true),
            "gsr info: Unpaused" => Event::PauseChanged(false),
            "gsr info: shadowless-kms-auth: begin" => Event::AuthenticationChanged(true),
            "gsr info: shadowless-kms-auth: end" => Event::AuthenticationChanged(false),
            "gsr info: shadowless-audio-finalizing: progress" => Event::FinalizationProgress,
            "gsr info: shadowless-audio-default-output-changed" =>
                Event::DynamicAudio(contracts::DynamicAudioEvent::Degraded { reason: "DefaultOutputChanged" }),
            "gsr error: Failed to start recording"
            | "gsr error: Failed to save recording"
            | "gsr error: Failed to save replay" => Event::Diagnostic(line.into()),
            line if line.starts_with("gsr error: failed to save replay:") || crate::capture::is_codec_fallback(line) => {
                Event::Diagnostic(line.into())
            }
            // Bare paths (including signal-triggered saves) cannot confirm an IPC request.
            line => match crate::wire::audio_event(line) {
                Some(event) => Event::DynamicAudio(event),
                None if line.starts_with("gsr info: shadowless-audio-") => Event::DynamicAudio(
                    contracts::DynamicAudioEvent::Degraded { reason: "InvalidRecorderAudioEvent" }),
                // Other engine warnings and errors are diagnostics only (Core's log is rate-limited); info lines are
                // routine and stay out.
                None if line.starts_with("gsr warning: ") || line.starts_with("gsr error: ") => Event::Diagnostic(line.into()),
                None => continue,
            },
        };
        if tx.send(event).is_err() {
            return Ok(());
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_overlay_snapshot_matches_the_recorder_contract() {
        let runtime = RuntimeDir::create().unwrap();
        let path = runtime.0.join("capture-overlays");
        let mut scene = OverlayScene { enabled: true, layers: vec![
            contracts::OverlayLayer {
                id: "active".into(), path: "/media/A & B.gif".into(), enabled: true,
                x: 0.1, y: 0.3, width: 0.2, height: 0.3, opacity: 75,
            },
            contracts::OverlayLayer {
                id: "hidden".into(), path: "/media/hidden.png".into(), enabled: false,
                x: 0.3, y: 0.4, width: 0.2, height: 0.2, opacity: 100,
            },
        ], ..OverlayScene::default() };
        write_overlays(&path, &scene).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "SL1\n1000\t3000\t2000\t3000\t75\t/media/A & B.gif\n");
        scene.enabled = false;
        write_overlays(&path, &scene).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "SL1\n");
        assert!(!path.with_extension("next").exists());
    }
    #[test]
    fn first_choices_snapshot_preserves_case_insensitive_escaped_keys() {
        let runtime = RuntimeDir::create().unwrap();
        let path = runtime.0.join("choices");
        let name = r#"BROWSER "🎵"\Player"#;
        let mut prefs = AppAudioPreferences::default();
        prefs.choices.insert(name.into(), contracts::AppAudioChoice { game: false, included: false });
        write_apps(&path, &prefs, &BTreeMap::new()).unwrap();
        let contents = fs::read_to_string(path).unwrap();
        let escaped_engine_identity = crate::wire::json_string(&name.to_ascii_lowercase());
        assert!(contents.to_ascii_lowercase().contains(&format!(
            r#"{escaped_engine_identity}:{{"game":false,"included":false}}"#
        )));
        assert!(!prefs.classify(&name.to_ascii_lowercase()).1.included);
    }
}

#[cfg(test)]
mod contract_line_tests {
    use super::*;
    use std::io::Cursor;
    use std::sync::mpsc;

    fn read(input: Vec<u8>) -> Vec<Event> {
        let (tx, rx) = mpsc::channel();
        read_markers(Cursor::new(input), &tx).unwrap();
        drop(tx);
        rx.into_iter().collect()
    }

    #[test]
    fn contract_lines_are_bounded_separately_and_resynchronize() {
        let prefix = crate::contract_events::PREFIX;
        let title = "t".repeat(3000);
        let stems = (1..=40).map(|i| format!(r#"{{"index":{i},"title":"{title}","spool":null,"packets":1,"duration_us":1,"status":"included","reason":null}}"#)).collect::<Vec<_>>().join(",");
        let large = format!(r#"{prefix}shadowless-audio-recording-result: {{"path":"/c/r.mkv","streams":41,"success":true,"reason":null,"stems":[{stems}],"omitted":[],"additional_omissions":0}}"#);
        assert!(large.len() > 100 * 1024);
        let ready = format!(r#"{prefix}shadowless-audio-ready: {{"mode":"replay","spool":"/s"}}"#);
        let oversized = format!("{prefix}shadowless-audio-recording-result: {}", "x".repeat(crate::contract_events::LINE_LIMIT));
        let mut input = Vec::new();
        for line in [large.as_str(), &oversized, &ready, &format!("{prefix}shadowless-audio-ready: {{"), "\u{0}garbage"] {
            input.extend_from_slice(line.as_bytes());
            input.push(b'\n');
        }
        input.extend_from_slice(&[0xff, 0xfe]);
        let events = read(input);
        let audio: Vec<_> = events.iter().filter_map(|event| match event { Event::DynamicAudio(event) => Some(event), _ => None }).collect();
        assert!(matches!(audio[0], contracts::DynamicAudioEvent::Terminal(inventory) if inventory.stems.len() == 40));
        assert!(matches!(audio[1], contracts::DynamicAudioEvent::Degraded { reason: "RecorderContractEventTooLong" }));
        assert!(matches!(audio[2], contracts::DynamicAudioEvent::Ready { .. }));
        assert!(matches!(audio[3], contracts::DynamicAudioEvent::Degraded { reason: "InvalidRecorderContractEvent" }));
        assert_eq!(audio.len(), 4);
        // An incomplete final contract line (no newline) is still bounded and judged.
        let truncated = format!("{prefix}shadowless-audio-ready: {{\"mode\":\"replay\"");
        assert!(matches!(read(truncated.into_bytes()).as_slice(),
            [Event::DynamicAudio(contracts::DynamicAudioEvent::Degraded { reason: "InvalidRecorderContractEvent" })]));
    }
}
