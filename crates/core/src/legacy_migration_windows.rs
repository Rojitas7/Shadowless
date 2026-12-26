//! Shadowless 0.3 for Windows kept its preferences in `config.json` (System.Text.Json, PascalCase properties, see
//! `Config.cs` at the Windows reference commit). This module translates that file into the same 0.3 keys the Linux
//! migration already understands, so validation, "a choice made in 0.4 wins", the atomic apply and the completion
//! record are shared. Only values with the same meaning in 0.4 are translated; capture choices whose Windows meaning
//! 0.4 cannot reproduce exactly are preserved under `windows/...` in the record (`deferred`), never guessed.
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;
use serde_json::Value;
use contracts::{WindowsAudioRouting, WindowsProcessAudioRoute};
use std::collections::BTreeMap;
use std::fmt;

/// 0.3 Windows values preserved, not applied (with why). Keys are the translated `windows/...` names.
pub(crate) const DEFERRED: [(&str, &str); 10] = [
    (
        "windows/language",
        "the 0.4 app keeps its own interface language choice",
    ),
    (
        "windows/captureSource",
        "capture targets are chosen again in 0.4's capture setup",
    ),
    (
        "windows/monitorIndex",
        "monitor numbering differs between 0.3 and 0.4",
    ),
    (
        "windows/desktopCaptureMethod",
        "0.4 picks the capture method itself",
    ),
    ("windows/gpuPreference", "0.4 picks the encoder GPU itself"),
    (
        "windows/recordingResolution",
        "output scaling is not migrated yet",
    ),
    (
        "windows/maxReplaySizeMb",
        "0.4 sizes the replay buffer by duration",
    ),
    (
        "windows/processAudioRoutes",
        "the previous routes are inactive, superseded by a 0.4 layout, or need review",
    ),
    (
        "windows/captureOverlays",
        "capture overlay scene needs review",
    ),
    (
        "windows/playerVolume",
        "the 0.4 player keeps its own volume",
    ),
];

pub(crate) const ROUTING_KEY: &str = "windows_audio_routing";
pub(crate) const ROUTES_SOURCE: &str = "windows/processAudioRoutes";
pub(crate) const WINDOWS_CONFIG: &str = "windows/configJson";

pub(crate) fn is_windows_source(path: &std::path::Path) -> bool {
    path.file_name().and_then(|name| name.to_str()).is_some_and(|name|
        name.eq_ignore_ascii_case("config.json") || name.eq_ignore_ascii_case("config.json.bak"))
}

pub(crate) fn routing_setting(legacy: &BTreeMap<String, String>) -> Option<(String, bool)> {
    let fields = ["windows/audioRoutingMode", "windows/separateAudioTracks", "windows/advancedMicrophoneTrack", ROUTES_SOURCE];
    if !legacy.contains_key(WINDOWS_CONFIG) || !fields.iter().any(|field| legacy.contains_key(*field)) {
        return None;
    }
    let mut routing = WindowsAudioRouting {
        advanced: legacy.get(fields[0]).is_some_and(|mode| mode.trim().eq_ignore_ascii_case("advanced")),
        separate_game: legacy.get(fields[1]).is_some_and(|value| value == "true"),
        microphone_track: legacy.get(fields[2]).and_then(|track| track.parse().ok())
            .filter(|track| (1..=6).contains(track)).unwrap_or(1),
        ..Default::default()
    };
    let mut routes = BTreeMap::new();
    if let Some(Value::Array(rows)) = legacy.get(ROUTES_SOURCE).and_then(|text| serde_json::from_str(text).ok()) {
        for row in rows {
            let Some(executable) = row["Executable"].as_str().and_then(executable_name) else { continue };
            let track = row["Track"].as_i64().unwrap_or(1);
            if (1..=6).contains(&track) {
                routes.entry(executable.clone()).or_insert(WindowsProcessAudioRoute {
                    executable, track: track as u8, enabled: row["Enabled"].as_bool().unwrap_or(true),
                });
            }
        }
    }
    routing.routes = routes.into_values().collect();
    let applied_routes = routing.advanced;
    let value = route_token(&routing);
    if crate::Settings::default().set(ROUTING_KEY, &value).is_ok() {
        Some((value, applied_routes))
    } else {
        Some((review_required_token(), false))
    }
}

fn executable_name(value: &str) -> Option<String> {
    let name = value.trim().trim_matches('"').rsplit(['/', '\\']).next()?.trim();
    if name.is_empty() || name.encode_utf16().count() > 260
        || name.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
    {
        return None;
    }
    let mut name = name.to_lowercase();
    match name.rsplit_once('.') {
        Some((_, "exe")) => {}
        None | Some((_, "")) => name.push_str(".exe"),
        _ => return None,
    }
    Some(name)
}

pub(crate) fn route_token(routing: &WindowsAudioRouting) -> String {
    let routes = routing.routes.iter().map(|route| serde_json::json!({
        "executable": route.executable, "track": route.track, "enabled": route.enabled,
    })).collect::<Vec<_>>();
    crate::settings::escape(&serde_json::json!({
        "advanced": routing.advanced, "separateGame": routing.separate_game,
        "microphoneTrack": routing.microphone_track, "routes": routes,
        "reviewRequired": routing.review_required,
    }).to_string())
}

pub(crate) fn parse_routing(value: Value) -> Result<WindowsAudioRouting, serde_json::Error> {
    #[derive(serde::Deserialize, Default)]
    #[serde(default, rename_all = "camelCase", deny_unknown_fields)]
    struct WireRouting {
        advanced: bool,
        separate_game: bool,
        microphone_track: Option<u8>,
        routes: Vec<WireRoute>,
        review_required: bool,
    }
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct WireRoute {
        executable: String,
        track: Option<u8>,
        enabled: Option<bool>,
    }
    let wire: WireRouting = serde_json::from_value(value)?;
    Ok(WindowsAudioRouting {
        advanced: wire.advanced, separate_game: wire.separate_game,
        microphone_track: wire.microphone_track.unwrap_or(1), review_required: wire.review_required,
        routes: wire.routes.into_iter().map(|route| WindowsProcessAudioRoute {
            executable: route.executable, track: route.track.unwrap_or(1), enabled: route.enabled.unwrap_or(true),
        }).collect(),
    })
}

pub(crate) fn review_required_token() -> String {
    route_token(&WindowsAudioRouting { review_required: true, ..Default::default() })
}

#[derive(Clone, Copy)]
enum Kind {
    Text,
    Integer,
    Double,
    Boolean,
    Array(&'static [(&'static str, Kind)]),
}

use Kind::{Array, Boolean, Double, Integer, Text};

const CAPTURE_OVERLAY: &[(&str, Kind)] = &[
    ("Id", Text),
    ("FilePath", Text),
    ("Enabled", Boolean),
    ("X", Double),
    ("Y", Double),
    ("Width", Double),
    ("Height", Double),
    ("Opacity", Integer),
];
const PROCESS_AUDIO_ROUTE: &[(&str, Kind)] = &[
    ("Executable", Text),
    ("Track", Integer),
    ("Enabled", Boolean),
];

// Keep input order and repeated names. A mistyped occurrence rejects the file even if a later value is valid.
struct Properties<'a>(Vec<(String, &'a RawValue)>);

impl<'de> Deserialize<'de> for Properties<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Object;

        impl<'de> Visitor<'de> for Object {
            type Value = Properties<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a legacy settings object")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut properties = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    properties.push(entry);
                }
                Ok(Properties(properties))
            }
        }

        deserializer.deserialize_map(Object)
    }
}

impl Kind {
    fn read(self, raw: &RawValue) -> Result<Option<String>, ()> {
        let value = raw.get();
        if value == "null" && matches!(self, Text | Array(_)) {
            return Ok(None);
        }
        match self {
            Text => serde_json::from_str(value).map(Some).map_err(|_| ()),
            Integer => value
                .parse::<i32>()
                .map(|number| Some(number.to_string()))
                .map_err(|_| ()),
            Boolean => value
                .parse::<bool>()
                .map(|flag| Some(flag.to_string()))
                .map_err(|_| ()),
            Double => value.parse::<f64>().map(|_| None).map_err(|_| ()),
            Array(schema) => {
                let items: Vec<Option<Properties<'_>>> =
                    serde_json::from_str(value).map_err(|_| ())?;
                for Properties(properties) in items.into_iter().flatten() {
                    for (name, value) in properties {
                        if let Some(&(_, kind)) = schema
                            .iter()
                            .find(|(key, _)| name == *key)
                        {
                            kind.read(value)?;
                        }
                    }
                }
                let encoded = serde_json::from_str::<Value>(value)
                    .map_or_else(|_| value.to_owned(), |array| array.to_string());
                Ok(Some(encoded))
            }
        }
    }
}

// All deserializable properties of Config.cs, including preferences 0.4 does not import.
const CONFIG: &[(&str, Option<&str>, Kind)] = &[
    ("BufferSeconds", Some("bufferSeconds"), Integer),
    ("FrameRate", Some("fps"), Integer),
    ("BitrateMbps", Some("bitrateMbps"), Integer),
    ("Codec", Some("codec"), Text),
    ("OutputDirectory", Some("outputDirectory"), Text),
    ("OrganizeReplaysByGame", Some("organizeByGame"), Boolean),
    (
        "DiscordRichPresenceEnabled",
        Some("discord/presence"),
        Boolean,
    ),
    (
        "StartReplayOnLaunch",
        Some("startup/startReplayOnLaunch"),
        Boolean,
    ),
    ("CaptureSystemAudio", Some("systemAudio"), Boolean),
    ("CaptureMicrophone", Some("microphone"), Boolean),
    ("SystemAudioDeviceId", Some("audio/output"), Text),
    ("MicrophoneDeviceId", Some("audio/input"), Text),
    ("AudioCodec", Some("audio/codec"), Text),
    ("AudioBitrateKbps", Some("audio/bitrateKbps"), Integer),
    ("SystemAudioVolume", Some("audio/systemVolume"), Integer),
    ("SystemAudioMuted", Some("audio/systemMuted"), Boolean),
    ("MicrophoneVolume", Some("audio/microphoneVolume"), Integer),
    ("MicrophoneMuted", Some("audio/microphoneMuted"), Boolean),
    ("MicrophoneBoostDb", Some("audio/microphoneBoost"), Integer),
    ("ShowRecordingIndicator", Some("overlay/indicator"), Boolean),
    ("RecordingIndicatorPosition", Some("overlay/position"), Text),
    ("AccentColor", Some("appearance/accent"), Text),
    ("Language", Some("windows/language"), Text),
    ("CaptureSource", Some("windows/captureSource"), Text),
    ("MonitorIndex", Some("windows/monitorIndex"), Integer),
    (
        "DesktopCaptureMethod",
        Some("windows/desktopCaptureMethod"),
        Text,
    ),
    ("GpuPreference", Some("windows/gpuPreference"), Text),
    (
        "RecordingResolution",
        Some("windows/recordingResolution"),
        Text,
    ),
    ("MaxReplaySizeMb", Some("windows/maxReplaySizeMb"), Integer),
    (
        "ProcessAudioRoutes",
        Some("windows/processAudioRoutes"),
        Array(PROCESS_AUDIO_ROUTE),
    ),
    (
        "CaptureOverlays",
        Some("windows/captureOverlays"),
        Array(CAPTURE_OVERLAY),
    ),
    ("PlayerVolume", Some("windows/playerVolume"), Integer),
    ("InstantClipEnabled", None, Boolean),
    ("CaptureMode", None, Text),
    ("ReplayEnabled", None, Boolean),
    ("WarnWhenGameStartsWithReplayOff", None, Boolean),
    ("CaptureOverlaysEnabled", Some("windows/captureOverlaysEnabled"), Boolean),
    ("SeparateAudioTracks", Some("windows/separateAudioTracks"), Boolean),
    ("AudioRoutingMode", Some("windows/audioRoutingMode"), Text),
    ("AdvancedMicrophoneTrack", Some("windows/advancedMicrophoneTrack"), Integer),
    ("OverlayHotkey", Some("OverlayHotkey"), Text),
    ("Hotkey", Some("Hotkey"), Text),
    ("ToggleReplayHotkey", Some("ToggleReplayHotkey"), Text),
    ("PauseRecordingHotkey", Some("PauseRecordingHotkey"), Text),
];

/// Translate a legacy config after checking even the properties 0.4 does not import.
pub(crate) fn translate(json: &str) -> Result<BTreeMap<String, String>, String> {
    let Properties(properties) = serde_json::from_str(json).map_err(|error| error.to_string())?;
    let mut out = BTreeMap::from([(WINDOWS_CONFIG.to_owned(), "true".to_owned())]);
    for (name, raw) in properties {
        let Some(&(old, key, kind)) = CONFIG
            .iter()
            .find(|(old, _, _)| name == *old)
        else {
            continue;
        };
        let value = kind
            .read(raw)
            .map_err(|()| format!("config.json has an invalid {old} value"))?;
        if let Some(key) = key {
            match value {
                Some(value) => {
                    out.insert(key.to_owned(), value);
                }
                None => {
                    out.remove(key);
                }
            }
        }
    }
    // 0.3 Windows bindings, in 0.4's slot order (overlay, save, capture, pause).
    // A slot 0.3 left empty keeps 0.4's default.
    let names = [
        "OverlayHotkey",
        "Hotkey",
        "ToggleReplayHotkey",
        "PauseRecordingHotkey",
    ];
    if names.iter().any(|name| out.contains_key(*name)) {
        let hotkeys: Vec<String> = names
            .iter()
            .enumerate()
            .map(|(slot, name)| {
                out.remove(*name)
                    .filter(|value| !value.trim().is_empty())
                    .map_or_else(
                        || crate::shortcuts::DEFAULTS[slot].to_owned(),
                        |value| value.trim().to_owned(),
                    )
            })
            .collect();
        if hotkeys.iter().any(|h| h.contains(',')) {
            out.insert("overlay/shortcuts".into(), "invalid".into());
        } else {
            out.insert("overlay/shortcuts".into(), hotkeys.join(","));
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "legacy_migration_windows_tests.rs"]
mod tests;
