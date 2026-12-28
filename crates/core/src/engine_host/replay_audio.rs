//! EngineHost audio settings and opt-in telemetry/control extensions.
use contracts::{
    planned_tracks, AppIdentity, AudioCapabilities, AudioConfig, AudioEntry, AudioEntryKind,
    AudioMeter, AudioMode, AudioPlan, AudioRouting, AudioTrack, BackendError, Capabilities,
    EffectiveAudio, PlannedTrack, Range, TrackRole,
};
use serde_json::{json, Value};
use shadowless_media::{CancellationToken, MediaService, StreamKind, ToolPaths};
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) fn capabilities(host: &Value) -> AudioCapabilities {
    let audio = &host["audioRouting"];
    let endpoints = audio["endpoints"] == true;
    let applications = audio["applications"] == true;
    let replay = host["replay"] == true;
    AudioCapabilities {
        process_audio_availability: host["processAudioAvailability"].as_str()
            .filter(|reason| reason.len() <= 64).map(str::to_owned),
        endpoints,
        applications,
        catalog_changes: (endpoints || applications) && audio["catalogChanges"] == true,
        meters: audio["meters"] == true,
        live_levels: replay && audio["liveLevels"] == true,
        live_devices: replay && audio["liveDevices"] == true,
        codecs: if replay { vec!["aac".into(), "opus".into()] } else { Vec::new() },
        bitrate_kbps: replay.then_some(Range { min: 64, max: 512 }),
        ..super::capture::base_capabilities(host).into()
    }
}

pub(super) fn resolve(
    requested: &AudioConfig,
    base: &Capabilities,
    caps: &AudioCapabilities,
    launch: &Value,
) -> EffectiveAudio {
    let mut preferences = requested.clone();
    preferences.system_enabled.get_or_insert(launch["captureSystemAudio"] != false);
    preferences.mic_enabled.get_or_insert(launch["captureMicrophone"] == true);
    // Shared resolution still validates codec and bitrate. OBS owns its fixed mixer layout.
    preferences.plan = AudioPlan::Mixed;
    if preferences.routing != AudioRouting::Device {
        preferences.routing = AudioRouting::Legacy;
    }
    preferences.windows_routing = None;
    let mut state = preferences.resolve(base, caps);
    let config = &mut state.config;
    let (mode, tracks) = fixed_tracks(config, caps.per_app);
    config.plan = if mode == AudioMode::Single {
        AudioPlan::Mixed
    } else {
        AudioPlan::Tracks(tracks.iter().enumerate().map(|(index, track)| AudioTrack {
            number: ((index + 1) as u8).try_into().unwrap(),
            role: match track {
                PlannedTrack::Pc => TrackRole::System,
                PlannedTrack::Microphone => TrackRole::Microphone,
                category => TrackRole::Application(AppIdentity(track_kind(*category).into())),
            },
        }).collect())
    };
    config.track_names = tracks.iter().enumerate().map(|(index, track)| (
        ((index + 1) as u8).try_into().unwrap(), track.title(mode).into()
    )).collect();
    config.isolate_apps = config.routing != AudioRouting::Device && caps.per_app
        && (needs_process_audio(config) || excludes_apps(config));
    if !caps.per_app && user_exclusions(config) {
        state.fallback.push("ExclusionsUnavailable".into());
    }
    if !caps.per_app && needs_process_audio(config) {
        let code = caps.process_audio_availability.as_deref()
            .filter(|code| matches!(*code, "UnsupportedWindowsVersion" | "SourceUnavailable"))
            .unwrap_or("SourceUnavailable");
        state.fallback.push(code.into());
        state.fallback.push(mode_fallback_notice(code).into());
    }
    let device = |key: &str| launch[key].as_str().unwrap_or("").trim().to_owned();
    config.output_device.get_or_insert_with(|| device("systemAudioDeviceId"));
    config.input_device.get_or_insert_with(|| device("microphoneDeviceId"));
    let level = |key: &str, default, max| {
        launch[key].as_i64().map_or(default, |n| n.clamp(0, max) as u8)
    };
    let levels = &mut config.levels;
    levels.system_gain.get_or_insert_with(|| level("systemAudioVolume", 100, 100));
    levels.mic_gain.get_or_insert_with(|| level("microphoneVolume", 100, 100));
    levels.mic_boost_db.get_or_insert_with(|| level("microphoneBoostDb", 0, 20));
    levels.mic_noise_suppression.get_or_insert_with(|| {
        launch["microphoneNoiseSuppression"]
            .as_bool()
            .or_else(|| launch["microphoneNoiseSuppression"].as_str().and_then(contracts::parse_mic_noise_suppression))
            .unwrap_or(false)
    });
    levels.mic_auto_sensitivity.get_or_insert_with(|| {
        launch["microphoneAutoSensitivity"].as_bool().unwrap_or(true)
    });
    levels.mic_sensitivity_db.get_or_insert_with(|| {
        launch["microphoneSensitivityDb"]
            .as_i64()
            .map_or(-45, |n| n.clamp(-60, 0) as i8)
    });
    levels.system_mute.get_or_insert_with(|| launch["systemAudioMuted"] == true);
    levels.mic_mute.get_or_insert_with(|| launch["microphoneMuted"] == true);
    if caps.bitrate_kbps.is_some() {
        config.bitrate_kbps.get_or_insert_with(|| launch["audioBitrateKbps"]
            .as_i64().map_or(192, |n| n.clamp(64, 512) as u32));
    }
    if !caps.codecs.is_empty() {
        config.codec.get_or_insert_with(|| {
            if launch["audioCodec"].as_str().is_some_and(|s| s.trim().eq_ignore_ascii_case("opus")) {
                "opus".into()
            } else {
                "aac".into()
            }
        });
    }
    state
}

/// Explicit exclusions the user (or a migrated profile) made; the player's default exclusion is not one.
fn user_exclusions(audio: &AudioConfig) -> bool {
    audio.system_enabled != Some(false) && (!audio.apps.disabled.is_empty()
        || audio.apps.choices.iter().any(|(name, choice)| !choice.included
            && !name.eq_ignore_ascii_case(contracts::OWN_PLAYER_AUDIO_NAME)))
}

/// Any app is left out of the recording (Shadowless's player is, unless the user included it). On Windows that
/// needs the per-application complement in every mode, Single and Dual included.
fn excludes_apps(audio: &AudioConfig) -> bool {
    user_exclusions(audio) || audio.system_enabled != Some(false) && !audio.apps.choices.iter()
        .any(|(name, choice)| choice.included && name.eq_ignore_ascii_case(contracts::OWN_PLAYER_AUDIO_NAME))
}

fn needs_process_audio(audio: &AudioConfig) -> bool {
    audio.system_enabled != Some(false) && match audio.mode {
        AudioMode::Individual => true,
        AudioMode::Groups => audio.separate.game || audio.separate.chat || audio.separate.music,
        _ => false,
    }
}

fn fixed_tracks(audio: &AudioConfig, per_app: bool) -> (AudioMode, Vec<PlannedTrack>) {
    let mut mode = audio.mode;
    let mut separate = audio.separate;
    if !per_app {
        if mode == AudioMode::Individual && needs_process_audio(audio) {
            mode = AudioMode::Dual;
        }
        separate.game = false;
        separate.chat = false;
        separate.music = false;
    }
    (mode, planned_tracks(mode, separate, audio.system_enabled != Some(false), audio.mic_enabled == Some(true)))
}

fn track_kind(track: PlannedTrack) -> &'static str {
    match track {
        PlannedTrack::Mixed => "mixed",
        PlannedTrack::Pc => "system",
        PlannedTrack::Game => "game",
        PlannedTrack::Chat => "chat",
        PlannedTrack::Music => "music",
        PlannedTrack::Microphone => "microphone",
    }
}

pub(super) fn prepare(settings: &mut Value, audio: &AudioConfig) {
    let mut audio = audio.clone();
    audio.system_enabled.get_or_insert(settings["captureSystemAudio"] != false);
    audio.mic_enabled.get_or_insert(settings["captureMicrophone"] == true);
    let layout = |per_app| {
        let (mode, tracks) = fixed_tracks(&audio, per_app);
        json!({
            "mode": mode.as_str(),
            "tracks": tracks.iter().map(|track| json!({
                "kind": track_kind(*track), "title": track.title(mode)
            })).collect::<Vec<_>>()
        })
    };
    // The host can only confirm source registration after OBS has loaded its modules.
    // Give it both layouts so it can select the fallback before building the graph.
    settings["recordingAudio"] = json!({
        "requested": layout(true),
        "fallback": layout(false),
        "needsProcessAudio": audio.routing != AudioRouting::Device
            && (needs_process_audio(&audio) || excludes_apps(&audio)),
        "rules": audio.apps.rules.iter().map(|rule| json!({
            "pattern": rule.pattern, "exact": rule.exact, "group": rule.group.id()
        })).collect::<Vec<_>>(),
        "choices": audio.apps.choices.iter().map(|(executable, choice)| json!({
            "executable": executable, "included": choice.included, "game": choice.game
        })).collect::<Vec<_>>(),
        "disabled": audio.apps.disabled,
        "selectedGame": audio.apps.selected_game,
    });
    settings["audioRoutingMode"] = json!("simple");
    settings["separateAudioTracks"] = json!(false);
    settings.as_object_mut().unwrap().remove("processAudioRoutes");
    settings.as_object_mut().unwrap().remove("advancedMicrophoneTrack");
    if let Some(enabled) = audio.system_enabled {
        settings["captureSystemAudio"] = json!(enabled);
    }
    if let Some(enabled) = audio.mic_enabled {
        settings["captureMicrophone"] = json!(enabled);
    }
    if let Some(codec) = &audio.codec {
        settings["audioCodec"] = json!(codec);
    }
    if let Some(bitrate) = audio.bitrate_kbps {
        settings["audioBitrateKbps"] = json!(bitrate);
    }
    for (key, value) in controls(&audio).as_object().unwrap() {
        settings[key] = value.clone();
    }
}

/// OBS opens its muxer before Individual discovers applications. The receipt
/// snapshots the assigned prefix of mixers as of save/stop, including departed apps.
pub(super) fn finalize_tracks(path: &Path, titles: &Value) -> io::Result<()> {
    let Some(titles) = titles.as_array() else {
        return Ok(()); // Legacy EngineHost or a fixture with no slot inventory.
    };
    let titles = titles.iter().map(|title| title.as_str().filter(|name| !name.contains('\0'))
        .ok_or_else(|| io::Error::other("Invalid OBS audio track title")))
        .collect::<io::Result<Vec<_>>>()?;
    if titles.len() > 6 {
        return Err(io::Error::other("Invalid OBS audio track count"));
    }
    let core = std::env::current_exe()?;
    let tools = ToolPaths {
        ffmpeg: core.with_file_name(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX)),
        ffprobe: core.with_file_name(format!("ffprobe{}", std::env::consts::EXE_SUFFIX)),
    };
    remux(&tools, path, &titles)
}

fn remux(tools: &ToolPaths, path: &Path, titles: &[&str]) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().ok_or_else(|| io::Error::other("OBS clip path has no parent"))?;
    let media = MediaService::new(parent, tools.clone()).map_err(io::Error::other)?;
    let cancel = CancellationToken::new();
    let matches_inventory = |clip: &Path| media.probe(clip, &cancel).is_ok_and(|info| {
        info.streams.iter().any(|stream| stream.kind == StreamKind::Video)
            && info.streams.iter().filter(|stream| stream.kind == StreamKind::Audio)
                .map(|stream| stream.title()).eq(titles.iter().copied().map(Some))
    });
    if matches_inventory(path) {
        return Ok(());
    }
    let input_format = match path.extension().and_then(|ext| ext.to_str()) {
        Some("mp4") => "mov",
        Some("mkv") => "matroska",
        _ => return Err(io::Error::other("Unsupported OBS clip format")),
    };
    let stage = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let stage = parent.join(format!(".shadowless-audio-{}-{id}", std::process::id()));
        match std::fs::create_dir(&stage) {
            Ok(()) => break stage,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let output = stage.join(path.file_name().unwrap());
    let result = (|| {
        let mut command = Command::new(&tools.ffmpeg);
        command.args(["-nostdin", "-hide_banner", "-v", "error", "-n", "-protocol_whitelist", "file", "-f", input_format]);
        if input_format == "mov" {
            command.args(["-enable_drefs", "0"]);
        }
        command.arg("-i").arg(path).args(["-map", "0:v:0"]);
        for (index, title) in titles.iter().enumerate() {
            command.args(["-map", &format!("0:a:{index}")]);
            for tag in ["title", "handler_name"] {
                command.args([&format!("-metadata:s:a:{index}"), &format!("{tag}={title}")]);
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        let result = command.args(["-c", "copy"]).arg(&output).output()?;
        if !result.status.success() {
            return Err(io::Error::other(format!("FFmpeg: {}",
                String::from_utf8_lossy(&result.stderr).chars().take(500).collect::<String>())));
        }
        if !matches_inventory(&output) {
            return Err(io::Error::other("Remuxed clip does not match the OBS track inventory"));
        }
        std::fs::OpenOptions::new().write(true).open(&output)?.sync_all()?;
        std::fs::rename(&output, path)
    })();
    let _ = std::fs::remove_file(&output);
    let _ = std::fs::remove_dir(&stage);
    result
}

pub(super) fn mode_fallback_notice(code: &str) -> &'static str {
    if code == "UnsupportedWindowsVersion" {
        "Application audio is merged into PC. Separate application tracks require Windows build 20348 or newer."
    } else {
        "Application audio is merged into PC because the process audio source is unavailable."
    }
}

pub(super) fn runtime_fallback_notice(code: &str) -> Option<&'static str> {
    match code {
        "PcDeviceMix" => Some("PC is recording the full device mix while Windows audio isolation recovers."),
        "PcMutedForExclusion" => Some("PC audio is muted to keep an excluded application out while Windows audio isolation recovers."),
        _ => None,
    }
}

pub(super) fn fallback_notice(code: &str) -> Option<&'static str> {
    match code {
        "UnsupportedWindowsVersion" => Some("Using mixed device audio. Separate application tracks require Windows build 20348 or newer."),
        "SourceUnavailable" | "PerAppUnavailable" | "SeparateMicUnavailable" =>
            Some("Using mixed device audio because separate application tracks are unavailable."),
        "ExclusionsUnavailable" => Some("Excluded applications are still recorded: leaving them out requires Windows build 20348 or newer."),
        "NoFreeSystemTrack" => Some("System audio is omitted because all six tracks are assigned. Application and microphone tracks are still recorded."),
        "TrackLimit" => Some("Using mixed device audio because the selected layout exceeds the six-track limit."),
        _ => None,
    }
}

pub(super) fn changed_controls(previous: &AudioConfig, candidate: &AudioConfig) -> Value {
    let previous = controls(previous);
    let mut changes = controls(candidate);
    changes.as_object_mut().unwrap().retain(|key, value| previous[key] != *value);
    changes
}

pub(super) fn supports_controls(settings: &Value, caps: &AudioCapabilities) -> bool {
    settings.as_object().is_some_and(|fields| fields.keys().all(|key| match key.as_str() {
        "systemAudioDeviceId" | "microphoneDeviceId" => caps.live_devices,
        _ => caps.live_levels,
    }))
}

fn controls(audio: &AudioConfig) -> Value {
    let mut settings = json!({
        "systemAudioDeviceId": audio.output_device,
        "microphoneDeviceId": audio.input_device,
        "systemAudioVolume": audio.levels.system_gain,
        "systemAudioMuted": audio.levels.system_mute,
        "microphoneVolume": audio.levels.mic_gain,
        "microphoneMuted": audio.levels.mic_mute,
        "microphoneBoostDb": audio.levels.mic_boost_db,
        "microphoneNoiseSuppression": audio.levels.mic_noise_suppression,
        "microphoneAutoSensitivity": audio.levels.mic_auto_sensitivity,
        "microphoneSensitivityDb": audio.levels.mic_sensitivity_db,
    });
    settings.as_object_mut().unwrap().retain(|_, value| !value.is_null());
    settings
}

fn kind(value: &Value) -> Option<AudioEntryKind> {
    match value.as_str()? {
        "output" => Some(AudioEntryKind::Output),
        "input" => Some(AudioEntryKind::Input),
        "application" => Some(AudioEntryKind::Application),
        _ => None,
    }
}

pub(super) fn catalog(value: &Value, caps: &AudioCapabilities) -> Result<Vec<AudioEntry>, BackendError> {
    let rows = value.as_array().ok_or_else(|| BackendError::Transient("invalid EngineHost audio catalog".into()))?;
    Ok(rows.iter().filter_map(|row| {
        let kind = kind(&row["kind"])?;
        if !(if kind == AudioEntryKind::Application { caps.applications } else { caps.endpoints }) {
            return None;
        }
        Some(AudioEntry {
            kind,
            id: row["id"].as_str()?.to_owned(),
            label: row["label"].as_str()?.to_owned(),
            is_default: row["default"].as_bool()?,
        })
    }).collect())
}

pub(super) fn meters(value: &Value) -> Option<Vec<AudioMeter>> {
    Some(value.as_array()?.iter().filter_map(|row| {
        Some(AudioMeter {
            kind: kind(&row["kind"])?,
            id: row["id"].as_str()?.to_owned(),
            peak: row["peak"].as_u64()?.min(1000) as u16,
        })
    }).collect())
}


#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn device_dual_launch_has_two_device_tracks_with_or_without_process_capability() {
        let mut prefs = crate::settings::Settings::default();
        prefs.set("audio_mode", "individual").unwrap();
        prefs.set("app_audio_disabled", "Browser").unwrap();
        let audio = prefs.capture_audio(&AudioPlan::Mixed, contracts::ADVANCED_APP_AUDIO);
        let mut launch = json!({"audioRoutingMode": "advanced", "separateAudioTracks": true,
            "processAudioRoutes": [{"executable": "game.exe", "track": 3}]});
        prepare(&mut launch, &audio);
        assert_eq!(launch["audioRoutingMode"], "simple");
        assert_eq!(launch["separateAudioTracks"], false);
        assert!(launch.get("processAudioRoutes").is_none());
        assert_eq!(launch["captureSystemAudio"], true);
        assert_eq!(launch["captureMicrophone"], true);
        let policy = &launch["recordingAudio"];
        assert_eq!(policy["requested"], json!({"mode": "dual", "tracks": [
            {"kind": "system", "title": "PC"}, {"kind": "microphone", "title": "Microphone"}
        ]}));
        assert_eq!(policy["needsProcessAudio"], false);
        assert_eq!(policy["requested"], policy["fallback"]);
        assert_eq!(policy["disabled"], json!([]));
        for per_app in [false, true] {
            let caps = AudioCapabilities { per_app, ..Default::default() };
            let effective = resolve(&audio, &Capabilities::default(), &caps, &launch);
            assert_eq!(effective.config.plan, audio.plan);
            assert!(!effective.config.isolate_apps);
        }
    }

    #[test]
    fn stream_copy_labels_the_assigned_prefix_and_preserves_the_clip_on_failure() {
        let tools = ToolPaths::default();
        if [&tools.ffmpeg, &tools.ffprobe].iter().any(|tool| {
            !Command::new(tool).arg("-version").output().is_ok_and(|out| out.status.success())
        }) {
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let media = MediaService::new(directory.path(), tools.clone()).unwrap();
        let cancel = CancellationToken::new();
        for (extension, encoder, codec) in [("mp4", "aac", "aac"), ("mkv", "libopus", "opus")] {
            let path = directory.path().join(format!("six-obs-slots.{extension}"));
            let mut command = Command::new(&tools.ffmpeg);
            command.args(["-nostdin", "-v", "error", "-f", "lavfi", "-i", "color=size=64x64:rate=10",
                "-f", "lavfi", "-i", "anullsrc", "-map", "0:v"]);
            for _ in 0..6 {
                command.args(["-map", "1:a"]);
            }
            let clip = command.args(["-c:v", "mpeg4", "-c:a", encoder, "-t", "1"]).arg(&path)
                .output().unwrap();
            assert!(clip.status.success(), "{}", String::from_utf8_lossy(&clip.stderr));
            remux(&tools, &path, &["PC (other)", "Microphone", "First App"]).unwrap();
            let info = media.probe(&path, &cancel).unwrap();
            assert_eq!(info.streams[0].codec.as_deref(), Some("mpeg4"));
            assert_eq!(info.streams[1..].iter().map(|track| (track.codec.as_deref(), track.title()))
                .collect::<Vec<_>>(), [(Some(codec), Some("PC (other)")), (Some(codec), Some("Microphone")),
                    (Some(codec), Some("First App"))]);

            let original = std::fs::read(&path).unwrap();
            assert!(remux(&tools, &path, &["PC", "Microphone", "First App", "Missing"]).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), original);
            remux(&tools, &path, &[]).unwrap();
            assert_eq!(media.probe(&path, &cancel).unwrap().streams.len(), 1);
        }
        assert_eq!(directory.path().read_dir().unwrap().count(), 2);
    }
}
