use contracts::{AudioCapabilities, AudioConfig, AudioEntry, AudioEntryKind, AudioLevels, AudioPlan, AudioRouting, EffectiveAudio, TrackRole};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

pub(crate) fn write_levels(path: &Path, levels: &AudioLevels) -> io::Result<()> {
    let gain = |percent: Option<u8>, muted: Option<bool>| {
        if muted == Some(true) { 0.0 } else { f64::from(percent.unwrap_or(100).min(100)) / 100.0 }
    };
    let system = gain(levels.system_gain, levels.system_mute);
    let mic = gain(levels.mic_gain, levels.mic_mute)
        * 10.0f64.powf(f64::from(levels.mic_boost_db.unwrap_or(0).min(20)) / 20.0);
    // Game and Music are their own tracks with their own defaults (as in 0.3: 100 %, unmuted); System's choices
    // never leak into them.
    let game = gain(levels.game_gain, levels.game_mute);
    let music = gain(levels.music_gain, levels.music_mute);
    let mut text = format!("{system:.6} {mic:.6} {game:.6} {music:.6}\n");
    if levels.mic_noise_suppression.is_some()
        || levels.mic_auto_sensitivity.is_some()
        || levels.mic_sensitivity_db.is_some()
    {
        let ns = u8::from(levels.mic_noise_suppression.unwrap_or(false));
        let auto = u8::from(levels.mic_auto_sensitivity.unwrap_or(true));
        let sens_db = levels.mic_sensitivity_db.unwrap_or(-45).clamp(-60, 0);
        text.push_str(&format!("mic_dsp {ns} {auto} {sens_db}\n"));
    }
    write_atomic(path, &text)
}

pub(crate) fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let tmp = path.with_extension("pending");
    let mut file = OpenOptions::new().mode(0o600).write(true).create_new(true).open(&tmp)?;
    let result = file.write_all(text.as_bytes());
    drop(file);
    let result = result.and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

pub(crate) fn resolve_devices(effective: &mut EffectiveAudio, catalog: &[AudioEntry], recover_mic: bool) {
    let config = &mut effective.config;
    let (system, mic) = enabled_sources(config);
    for (enabled, device, kind, fallback, no_device, default) in [
        (system, &mut config.output_device, AudioEntryKind::Output, "OutputDeviceUnavailable",
            "NoDefaultOutput", "default_output"),
        (mic, &mut config.input_device, AudioEntryKind::Input, "InputDeviceUnavailable",
            "NoDefaultInput", "default_input"),
    ] {
        if !enabled || kind == AudioEntryKind::Output && config.routing == AudioRouting::Dynamic {
            continue;
        }
        let available = device.as_ref().is_some_and(|id| !id.is_empty()
            && catalog.iter().any(|entry| entry.kind == kind && entry.id == *id));
        if available {
            continue;
        }
        if kind == AudioEntryKind::Input && recover_mic {
            let selector = device.as_deref().filter(|id| !id.is_empty()).unwrap_or(default);
            if !catalog.iter().any(|entry| entry.kind == kind && entry.id == selector) {
                effective.fallback.push("MicrophoneWaitingForDevice".into());
            }
            continue;
        }
        if device.as_ref().is_some_and(|id| !id.is_empty()) {
            effective.fallback.push(fallback.into());
        }
        *device = Some(String::new());
        if !catalog.iter().any(|entry| entry.kind == kind && entry.id == default) {
            effective.fallback.push(no_device.into());
            match kind {
                AudioEntryKind::Output => config.system_enabled = Some(false),
                AudioEntryKind::Input => config.mic_enabled = Some(false),
                AudioEntryKind::Application => unreachable!(),
            }
            if let AudioPlan::Tracks(tracks) = &mut config.plan {
                tracks.retain(|track| !matches!((&track.role, kind),
                    (TrackRole::System, AudioEntryKind::Output) |
                    (TrackRole::Microphone, AudioEntryKind::Input)));
            }
        }
    }
}

pub(crate) fn enabled_sources(config: &AudioConfig) -> (bool, bool) {
    match &config.plan {
        AudioPlan::Mixed => (config.system_enabled != Some(false), config.mic_enabled == Some(true)),
        AudioPlan::Tracks(tracks) => (
            tracks.iter().any(|t| t.role == TrackRole::System),
            tracks.iter().any(|t| t.role == TrackRole::Microphone),
        ),
    }
}

pub(crate) fn resolve_isolation(effective: &mut EffectiveAudio) {
    let config = &mut effective.config;
    if config.routing == AudioRouting::Device {
        return;
    }
    // Excluded apps are left out through `app-inverse:` (serve_unix), which follows every output like dynamic routing.
    if config.routing != contracts::AudioRouting::Dynamic && config.system_enabled != Some(false)
        && !config.apps.excluded_names().is_empty() && config.output_device.as_ref().is_some_and(|id| !id.is_empty())
    {
        config.output_device = None;
        effective.fallback.push("DynamicAudioUsesAllOutputs".into());
        return;
    }
    let count = match &config.plan {
        AudioPlan::Tracks(tracks) => tracks.iter()
            .filter(|track| matches!(track.role, TrackRole::Application(_))).count(),
        AudioPlan::Mixed => 0,
    };
    if !(config.isolate_apps && count > 0 && config.system_enabled == Some(true)) {
        return;
    }
    if count > 1 && !config.explicit_routes {
        config.isolate_apps = false;
        effective.fallback.push("IsolationUnavailable".into());
    } else if config.output_device.as_ref().is_some_and(|id| !id.is_empty()) {
        // The remainder (`app-inverse:`) cannot be limited to one device. Keeping the device's monitor instead would
        // record the separated apps twice and lose other apps on any other output, so, as in dynamic routing and in
        // 0.3, per-application separation wins over the selected device.
        config.output_device = None;
        effective.fallback.push("DynamicAudioUsesAllOutputs".into());
    }
}

/// Managed microphones need a separate device input. On a legacy mixed
/// device+app/desktop track the recorder rejects managed microphone activation.
pub(crate) fn managed_microphone(config: &AudioConfig) -> bool {
    let (system, mic) = enabled_sources(config);
    mic && match &config.plan {
        AudioPlan::Mixed => !system,
        AudioPlan::Tracks(tracks) => tracks.iter().filter(|track| track.role == TrackRole::Microphone)
            .all(|mic| tracks.iter().filter(|track| track.number == mic.number).count() == 1),
    }
}

pub(crate) fn gain_roles(config: &AudioConfig, engine: Option<&contracts::EngineInfo>) -> contracts::LiveGainRoles {
    if !engine.is_some_and(contracts::EngineInfo::supports_live_gain) {
        return contracts::LiveGainRoles::default();
    };
    let mic = managed_microphone(config);
    let (system, has_mic) = enabled_sources(config);
    if config.routing == AudioRouting::Dynamic {
        // Non-game stems, including Music, use system gain in contract v1.
        return contracts::LiveGainRoles { system: true, mic, game: true, music: false };
    }
    let mut roles = contracts::LiveGainRoles { mic, ..Default::default() };
    match &config.plan {
        AudioPlan::Mixed => roles.system = system || has_mic && !mic,
        AudioPlan::Tracks(tracks) => {
            for track in tracks {
                if mic && track.role == TrackRole::Microphone {
                    continue;
                }
                match config.track_names.iter().find(|(slot, _)| *slot == track.number).map(|(_, name)| name.as_str()) {
                    Some("Game") => roles.game = true,
                    Some("Music") => roles.music = true,
                    _ => roles.system = true,
                }
            }
        }
    }
    roles
}

pub(crate) fn report_unavailable_gains(effective: &mut EffectiveAudio, roles: contracts::LiveGainRoles) {
    let levels = &mut effective.config.levels;
    for (available, gain, mute, label) in [
        (roles.system, &mut levels.system_gain, &mut levels.system_mute, "SystemGainUnavailable"),
        (roles.mic, &mut levels.mic_gain, &mut levels.mic_mute, "MicrophoneGainUnavailable"),
        (roles.game, &mut levels.game_gain, &mut levels.game_mute, "GameGainUnavailable"),
        (roles.music, &mut levels.music_gain, &mut levels.music_mute, "MusicGainUnavailable"),
    ] {
        if !available {
            if gain.take().is_some_and(|gain| gain != 100) || mute == &Some(true)
                || label == "MicrophoneGainUnavailable" && levels.mic_boost_db.is_some_and(|db| db != 0)
            {
                effective.fallback.push(label.into());
            }
            *mute = None;
        }
    }
    if !roles.mic {
        levels.mic_boost_db = None;
        levels.mic_noise_suppression = None;
        levels.mic_auto_sensitivity = None;
        levels.mic_sensitivity_db = None;
    }
}

pub(crate) fn capabilities(base: contracts::Capabilities, support: contracts::AppAudioSupport) -> AudioCapabilities {
    use contracts::AppAudioSupport::{Supported, Unconfirmed, Unsupported};
    // Only an explicit "no" (or a backend without the capability at all) turns application capture off; an old
    // recorder that cannot answer keeps it on and is reported as unconfirmed.
    let per_app = base.per_app_audio && support != Unsupported;
    AudioCapabilities {
        endpoints: true,
        applications: per_app,
        app_support: if base.per_app_audio { support } else { Unsupported },
        process_audio_availability: match (per_app, support) {
            (false, _) => Some("PipeWireApplicationAudioUnavailable".into()),
            (true, Unconfirmed) => Some("ApplicationAudioUnconfirmed".into()),
            (true, Supported | Unsupported) => None,
        },
        live_levels: base.engine_info.as_ref().is_some_and(contracts::EngineInfo::supports_live_gain),
        codecs: vec!["aac".into(), "opus".into()],
        bitrate_kbps: Some(contracts::Range { min: 32, max: 320 }),
        automatic_bitrate: true,
        per_app,
        ..base.into()
    }
}

#[cfg(test)]
mod level_tests {
    use super::*;

    #[test]
    fn system_choices_never_change_game_or_music() {
        let dir = std::env::temp_dir().join(format!("gsr-levels-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("levels");
        let levels = AudioLevels { system_gain: Some(40), system_mute: Some(true), ..Default::default() };
        write_levels(&path, &levels).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "0.000000 1.000000 1.000000 1.000000\n");
        let levels = AudioLevels { system_gain: Some(40), game_mute: Some(true), music_gain: Some(70), ..Default::default() };
        write_levels(&path, &levels).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "0.400000 1.000000 0.000000 0.700000\n");
        let on = AudioLevels { mic_noise_suppression: Some(true), ..Default::default() };
        write_levels(&path, &on).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "1.000000 1.000000 1.000000 1.000000\nmic_dsp 1 1 -45\n");
        let off = AudioLevels { mic_noise_suppression: Some(false), ..Default::default() };
        write_levels(&path, &off).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "1.000000 1.000000 1.000000 1.000000\nmic_dsp 0 1 -45\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
