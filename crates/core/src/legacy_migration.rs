//! Automatic, one-time migration of Shadowless 0.3 (Qt, Linux) preferences when 0.4 starts for the first time.
//!
//! 0.4 is an upgrade of the same application: an existing user keeps their clips and compatible choices without a
//! wizard. Rules:
//! - Production startup discovers a legacy file only for the default settings profile. Linux also accepts an
//!   explicit legacy file in production builds. The profile lock covers migration and Core ownership.
//! - Runs before Core loads its settings and starts any service, so everything starts with the migrated values.
//! - The 0.3 file is only read (bounded, regular file); it is never written, moved or deleted.
//! - Fills only settings that are NOT explicitly set in 0.4 (0.4 stores only explicit choices; defaults are never
//!   written), so a choice made in 0.4 always wins.
//! - Atomic and idempotent: the merged settings are written with the normal atomic replace, read back and compared;
//!   only then is the completion record written (also atomically). An interrupted run simply runs again: values it
//!   already applied are now explicit and are kept, so the result is the same.
//! - Clips are never moved: the 0.3 recordings folder (explicit or its default) becomes the 0.4 folder when it
//!   differs from 0.4's default, including temporarily disconnected custom folders.
//! - Nothing is imported that would grant a permission, widen capture or turn on a feature 0.4 does not have yet.
//!   Such values are preserved verbatim in the completion record (`deferred`) so a later version can adopt them.
use crate::settings::{escape, Settings, Snapshot, LOOK_KEYS};
use crate::legacy_migration_windows as windows;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const MAX_BYTES: u64 = 1 << 20;
#[path = "legacy_migration_audio.rs"]
mod audio_modes;
/// Completion record, next to the 0.4 settings file.
pub(crate) const RECORD: &str = "legacy-0.3-migration.json";
static FAILED_IMPORT: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

// ---------------------------------------------------------------------------------------------------------------
// Reading the QSettings INI file

fn read_text(file: &std::fs::File) -> io::Result<String> {
    let mut text = String::new();
    file.take(MAX_BYTES + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "file is too large"));
    }
    Ok(text)
}

fn read_open(path: &Path, file: &std::fs::File) -> io::Result<BTreeMap<String, String>> {
    let text = read_text(file)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    // 0.3 for Windows: `config.json` (or its `config.json.bak` copy), translated into the same 0.3 keys.
    if windows::is_windows_source(path) {
        return windows::translate(text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e));
    }
    parse_ini(text)
}

/// QSettings INI: `[General]` holds top-level keys, `[group]` prefixes `group/`. Values are unescaped
/// (quotes, `\\ \" \n \t \xH… \0…`); unquoted string lists and `@Variant(…)`/`@ByteArray(…)` stay in their
/// unescaped text form and are decoded by the mappings that need them.
fn parse_ini(text: &str) -> io::Result<BTreeMap<String, String>> {
    let invalid = |line| io::Error::new(io::ErrorKind::InvalidData, format!("invalid legacy INI at line {line}"));
    let mut out = BTreeMap::new();
    let mut group = String::new();
    let mut pending_group = None;
    if !text.trim().is_empty() && !text.ends_with('\n') {
        return Err(invalid(text.lines().count()));
    }
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')).filter(|n| !n.is_empty()) {
            if let Some(previous) = pending_group {
                return Err(invalid(previous));
            }
            pending_group = Some(index + 1);
            group = if name.eq_ignore_ascii_case("General") { String::new() } else { format!("{name}/") };
            continue;
        }
        let (key, value) = line.split_once('=').filter(|(key, _)| !key.trim().is_empty() && !key.starts_with('['))
            .ok_or_else(|| invalid(index + 1))?;
        let value = unescape(value.trim()).ok_or_else(|| invalid(index + 1))?;
        if out.insert(format!("{group}{}", key.trim().replace('\\', "/")), value).is_some() {
            return Err(invalid(index + 1));
        }
        pending_group = None;
    }
    if let Some(line) = pending_group {
        return Err(invalid(line));
    }
    Ok(out)
}

fn unescape(raw: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = raw.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' => match chars.next()? {
                'a' => out.push('\x07'),
                'b' => out.push('\x08'),
                'f' => out.push('\x0c'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'v' => out.push('\x0b'),
                'x' => {
                    let mut hex = String::new();
                    while hex.len() < 4 && chars.peek().is_some_and(char::is_ascii_hexdigit) {
                        hex.push(chars.next()?);
                    }
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                d @ '0'..='7' => {
                    let mut oct = d.to_string();
                    while oct.len() < 3 && chars.peek().is_some_and(|c| ('0'..='7').contains(c)) {
                        oct.push(chars.next()?);
                    }
                    out.push(char::from_u32(u32::from_str_radix(&oct, 8).ok()?)?);
                }
                other => out.push(other),
            },
            _ => out.push(c),
        }
    }
    (!quoted).then_some(out)
}

/// A value Qt stored through `QDataStream` (`@Variant(…)`), limited to what 0.3 wrote: maps of strings to bools/ints.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Variant {
    Bool(bool),
    Int(i32),
    Text(String),
    Map(BTreeMap<String, Variant>),
}

fn variant(text: &str) -> Option<Variant> {
    let inner = text.strip_prefix("@Variant(")?.strip_suffix(')')?;
    // The unescaped characters are the stream's bytes (Latin-1 code points).
    let bytes: Vec<u8> = inner.chars().map(|c| u8::try_from(u32::from(c)).ok()).collect::<Option<_>>()?;
    let mut at = 0;
    let value = read_variant(&bytes, &mut at, 0)?;
    (at == bytes.len()).then_some(value)
}

fn read_u32(bytes: &[u8], at: &mut usize) -> Option<u32> {
    let chunk = bytes.get(*at..*at + 4)?;
    *at += 4;
    Some(u32::from_be_bytes(chunk.try_into().ok()?))
}

fn read_string(bytes: &[u8], at: &mut usize) -> Option<String> {
    let len = read_u32(bytes, at)?;
    if len == u32::MAX {
        return Some(String::new());
    }
    let raw = bytes.get(*at..*at + len as usize)?;
    *at += len as usize;
    let units: Vec<u16> = raw.chunks_exact(2).map(|p| u16::from_be_bytes([p[0], p[1]])).collect();
    (raw.len() % 2 == 0).then(|| String::from_utf16(&units).ok()).flatten()
}

/// QSettings streams with `QDataStream::Qt_4_0`: a variant is its type id then its value (no null flag).
fn read_variant(bytes: &[u8], at: &mut usize, depth: u8) -> Option<Variant> {
    match read_u32(bytes, at)? {
        1 => {
            let b = *bytes.get(*at)?;
            *at += 1;
            Some(Variant::Bool(b != 0))
        }
        2 => Some(Variant::Int(read_u32(bytes, at)? as i32)),
        10 => Some(Variant::Text(read_string(bytes, at)?)),
        8 if depth == 0 => {
            let count = read_u32(bytes, at)?;
            if count > 1024 {
                return None;
            }
            let mut map = BTreeMap::new();
            for _ in 0..count {
                let key = read_string(bytes, at)?;
                let value = read_variant(bytes, at, depth + 1)?;
                map.insert(key, value);
            }
            Some(Variant::Map(map))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The plan

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// Settings to apply, as `set` key and wire value.
    pub apply: Vec<(String, String)>,
    /// 0.4 keys already explicitly set (left untouched).
    pub kept: Vec<String>,
    /// 0.3 values not applied now, kept verbatim with the reason (0.3 key → (value, reason)).
    pub deferred: BTreeMap<String, (String, String)>,
    /// 0.3 values that could not be used at all (invalid, missing folder…), with the reason.
    pub skipped: Vec<(String, String)>,
}

/// Paths the clips folder decision needs: where 0.3 kept clips by default and 0.4's own default folder.
#[derive(Debug, Default, Clone)]
pub(crate) struct Folders {
    /// The user's videos folder (`XDG_VIDEOS_DIR`, else `~/Videos`).
    pub videos: Option<PathBuf>,
    /// The folder Core uses when `output_root` is unset (the launcher's `--clips-dir`).
    pub default_clips: Option<PathBuf>,
    /// The 0.3 launch-at-login entry (the one the release writes too) currently exists.
    pub autostart_entry: bool,
}

fn flag(value: &str) -> Option<&'static str> {
    match value {
        "true" | "1" => Some("on"),
        "false" | "0" => Some("off"),
        _ => None,
    }
}

fn is_set(current: &Settings, key: &str) -> bool {
    let levels = &current.audio.levels;
    match key {
        "mic" => current.mic.is_some(),
        "replay_secs" => current.replay_secs.is_some(),
        "codec" => current.codec.is_some(),
        "container" => current.container.is_some(),
        "fps" => current.fps.is_some(),
        "video_bitrate_kbps" => current.video_bitrate_kbps.is_some(),
        "output_root" => current.output_root.is_some(),
        "capture_source" => current.capture_source.is_some(),
        "capture_overlays" => current.capture_overlays.is_some(),
        "replay_on_launch" => current.replay_on_launch.is_some(),
        "autostart" => current.autostart.is_some(),
        "presence" => current.presence.is_some(),
        "game_folders" => current.game_folders.is_some(),
        "output_device" => current.output_device.is_some() || current.audio.output_default,
        "input_device" => current.input_device.is_some() || current.audio.input_default,
        "system_audio" => current.audio.system_enabled.is_some(),
        "audio_codec" => current.audio.codec.is_some(),
        "audio_bitrate_kbps" => current.audio.bitrate_kbps.is_some(),
        "system_gain" => levels.system_gain.is_some(),
        "system_mute" => levels.system_mute.is_some(),
        "mic_gain" => levels.mic_gain.is_some(),
        "mic_mute" => levels.mic_mute.is_some(),
        "mic_boost_db" => levels.mic_boost_db.is_some(),
        "game_gain" => levels.game_gain.is_some(),
        "game_mute" => levels.game_mute.is_some(),
        "music_gain" => levels.music_gain.is_some(),
        "music_mute" => levels.music_mute.is_some(),
        "audio_app_choices" => current.audio.has_choices(),
        "audio_routing" => current.audio.has_routing(),
        windows::ROUTING_KEY => current.audio.mode.is_some() || current.audio.windows_routing.is_some() || current.audio.has_layout()
            || current.audio.has_routing() || !current.apps.is_empty(),
        k if LOOK_KEYS.contains(&k) => current.look.contains_key(k),
        k if crate::shortcuts::KEYS.contains(&k) => {
            current.shortcuts[crate::shortcuts::KEYS.iter().position(|n| *n == k).unwrap_or(0)].is_some()
        }
        _ => true,
    }
}

/// 0.3 preferences preserved for later, with why they are not applied by this version.
const DEFERRED: [(&str, &str); 10] = [
    ("continuousRecording", "recording without Instant Replay is not a 0.4 setting yet"),
    ("compression/idle", "idle compression is not available in this version yet"),
    ("overlays/scene", "capture overlay scene needs review"),
    ("separateAudioTracks", "legacy track layout preference"),
    ("audio/applicationMode", "legacy input to the recording mode conversion"),
    ("audio/fourTrackMode", "legacy input to the recording mode conversion"),
    ("audio/dynamicApplicationMode", "legacy input to the recording mode conversion"),
    ("audio/applicationTracks", "legacy track map retained for reference"),
    ("audio/microphoneTrack", "legacy track number retained for reference"),
    ("audio/pcTrack", "legacy track number retained for reference"),
];

/// 0.3 per-application choices as 0.4 `audio_app_choices`. 0.3 kept names case-sensitively ("Discord" and "discord"
/// are both possible) while 0.4 names are case-insensitive: duplicates merge under the first spelling, and a flag set on
/// any spelling wins, so one duplicate never discards the whole list. As in 0.3, an app without an inclusion entry
/// is included (0.3 read `applicationIncluded.value(name, true)`); names fold ASCII case like 0.4's own lookup.
fn app_choices(maps: &[Option<BTreeMap<String, Variant>>; 2]) -> Map<String, Value> {
    let value = |m: &Option<BTreeMap<String, Variant>>, name: &str| match m.as_ref().and_then(|m| m.get(name)) {
        Some(Variant::Bool(flag)) => Some(*flag),
        _ => None,
    };
    let mut merged: BTreeMap<String, (String, Option<bool>, bool)> = BTreeMap::new();
    for name in maps.iter().flatten().flat_map(|m| m.keys()) {
        let entry = merged.entry(name.to_ascii_lowercase()).or_insert_with(|| (name.clone(), None, false));
        if let Some(included) = value(&maps[0], name) {
            entry.1 = Some(entry.1.unwrap_or(false) || included);
        }
        entry.2 |= value(&maps[1], name) == Some(true);
    }
    merged.into_values()
        .map(|(name, included, game)| (name, json!({ "included": included.unwrap_or(true), "game": game })))
        .collect()
}

fn legacy_overlays(legacy: &BTreeMap<String, String>) -> Option<(&'static str, String)> {
    use contracts::{OverlayLayer, OverlayScene};
    let (old, mut scene) = if let Some(value) = legacy.get("overlays/scene") {
        let raw = value.strip_prefix("@ByteArray(")?.strip_suffix(')')?;
        // Qt represents the JSON UTF-8 bytes as Latin-1 characters before escaping the INI value.
        let bytes = raw.chars().map(|c| u8::try_from(c).ok()).collect::<Option<Vec<_>>>()?;
        ("overlays/scene", serde_json::from_slice::<OverlayScene>(&bytes).ok()?)
    } else {
        const LAYERS: &str = "windows/captureOverlays";
        const ENABLED: &str = "windows/captureOverlaysEnabled";
        if !legacy.contains_key(LAYERS) && !legacy.contains_key(ENABLED) { return None; }
        let rows: Vec<Value> = legacy.get(LAYERS).map(|raw| serde_json::from_str(raw)).transpose().ok()?.unwrap_or_default();
        let had_rows = !rows.is_empty();
        let mut layers = Vec::new();
        let mut ids = std::collections::HashSet::new();
        for (index, row) in rows.iter().enumerate() {
            let Some(path) = row["FilePath"].as_str().filter(|path| OverlayLayer::supports(path)) else { continue };
            let preferred = row["Id"].as_str().filter(|id| !id.is_empty() && id.len() <= 128);
            let mut id = preferred.map_or_else(|| format!("legacy-{index}"), str::to_owned);
            if !ids.insert(id.clone()) {
                id = format!("legacy-{index}");
                while !ids.insert(id.clone()) { id.push('-'); }
            }
            layers.push(OverlayLayer {
                id, path: path.to_owned(), enabled: row["Enabled"].as_bool().unwrap_or(true),
                x: row["X"].as_f64().unwrap_or(0.7), y: row["Y"].as_f64().unwrap_or(0.7),
                width: row["Width"].as_f64().unwrap_or(0.25), height: row["Height"].as_f64().unwrap_or(0.25),
                opacity: row["Opacity"].as_i64().unwrap_or(100).clamp(0, 100) as i32,
            });
            if layers.len() == OverlayScene::MAX_LAYERS { break; }
        }
        if had_rows && layers.is_empty() { return None; }
        let enabled = legacy.get(ENABLED).is_some_and(|flag| flag == "true");
        (if legacy.contains_key(LAYERS) { LAYERS } else { ENABLED }, OverlayScene { enabled, layers, ..Default::default() })
    };
    scene.normalize().ok()?;
    let json = serde_json::to_string(&scene).ok()?;
    Some((old, escape(&json)))
}

fn legacy_clips(legacy: &BTreeMap<String, String>, folders: &Folders) -> (Option<PathBuf>, bool) {
    let explicit = legacy.get("outputDirectory").filter(|value| !value.is_empty());
    let used = explicit.map(PathBuf::from)
        .or_else(|| folders.videos.as_deref().map(crate::paths::legacy_default_clips));
    (used, explicit.is_some())
}

fn clip_location(path: &Path) -> io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    return crate::paths::resolve_clips(path);

    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ADD_FILE, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY,
        };
        let metadata = std::fs::symlink_metadata(path)?;
        let has_parent = path.components().any(|part| part == std::path::Component::ParentDir);
        let root = if crate::library::is_link(&metadata) || has_parent {
            std::fs::canonicalize(path)?
        } else {
            path.to_owned()
        };
        if !root.is_dir() {
            return Err(io::Error::new(io::ErrorKind::NotADirectory, "clips path is not a directory"));
        }
        std::fs::OpenOptions::new().access_mode(FILE_ADD_FILE | FILE_LIST_DIRECTORY)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(&root)?;
        Ok(root)
    }
}

pub(crate) fn plan(legacy: &BTreeMap<String, String>, current: &Settings, folders: &Folders) -> Result<Plan, String> {
    let mut plan = Plan::default();
    let get = |k: &str| legacy.get(k).map(String::as_str);
    // `old` names the 0.3 key (reported when the value is unusable); `value` is the 0.4 wire value.
    let offer = |plan: &mut Plan, old: &str, key: &str, value: Option<String>, why: &str| {
        if is_set(current, key) {
            plan.kept.push(key.to_owned());
            return;
        }
        let Some(value) = value else {
            plan.skipped.push((old.to_owned(), why.to_owned()));
            return;
        };
        // Exactly the validation a client `set` gets; an invalid 0.3 value is reported, never forced in.
        let mut probe = current.clone();
        for (k, v) in &plan.apply {
            let _ = probe.set(k, v);
        }
        match probe.set(key, &value) {
            Ok(()) => plan.apply.push((key.to_owned(), value)),
            Err(err) => plan.skipped.push((old.to_owned(), err)),
        }
    };
    let int = |k: &str| get(k).and_then(|v| v.trim().parse::<i64>().ok());
    let present = |k: &str| get(k).is_some();
    let flag_of = |k: &str| get(k).and_then(flag).map(str::to_owned);

    // Video and replay
    if present("codec") { offer(&mut plan, "codec", "codec", get("codec").map(str::to_owned), ""); }
    if present("container") { offer(&mut plan, "container", "container", get("container").map(str::to_owned), ""); }
    if present("fps") { offer(&mut plan, "fps", "fps", int("fps").map(|v| v.to_string()), "not a number"); }
    // 0.3 allowed 1..3600 s; 0.4 keeps 5..900 s in memory.
    if present("bufferSeconds") {
        offer(&mut plan, "bufferSeconds", "replay_secs", int("bufferSeconds").map(|v| v.clamp(5, 900).to_string()), "not a number");
    }
    if present("bitrateMbps") {
        offer(&mut plan, "bitrateMbps", "video_bitrate_kbps",
            int("bitrateMbps").filter(|v| (0..=100).contains(v)).map(|v| (v * 1000).to_string()), "out of range");
    }
    // Capture source: a monitor name or the portal. 0.3's "screen" (the first monitor) is what 0.4 picks by
    // default where monitors can be captured directly, so it stays unset.
    match get("source") {
        Some("screen") | None => {}
        Some("portal") => offer(&mut plan, "source", "capture_source", Some("portal".into()), ""),
        Some(name) => offer(&mut plan, "source", "capture_source", Some(escape(&format!("monitor:{name}"))), ""),
    }
    if present("startup/startReplayOnLaunch") {
        offer(&mut plan, "startup/startReplayOnLaunch", "replay_on_launch", flag_of("startup/startReplayOnLaunch"), "not a yes/no value");
    }
    // Launch at login: 0.3 and the release share one autostart entry, so the choice carries over exactly when that
    // entry is still there. Migration never creates (or removes) the entry itself.
    if present("startup/launchAtLogin") {
        match flag_of("startup/launchAtLogin").as_deref() {
            Some("on") if folders.autostart_entry => offer(&mut plan, "startup/launchAtLogin", "autostart", Some("on".into()), ""),
            // The login item was removed since: it is off, which is 0.4's default, so there is nothing to store.
            Some("on") => {}
            Some(_) => offer(&mut plan, "startup/launchAtLogin", "autostart", Some("off".into()), ""),
            None => plan.skipped.push(("startup/launchAtLogin".into(), "not a yes/no value".into())),
        }
    }
    // 0.3 for Windows keeps launch at login only as its HKCU Run value, which the in-place installer keeps.
    if !present("startup/launchAtLogin") && legacy.contains_key(windows::WINDOWS_CONFIG) && folders.autostart_entry {
        offer(&mut plan, windows::WINDOWS_CONFIG, "autostart", Some("on".into()), "");
    }
    if present("organizeByGame") { offer(&mut plan, "organizeByGame", "game_folders", flag_of("organizeByGame"), "not a yes/no value"); }
    if present("discord/presence") { offer(&mut plan, "discord/presence", "presence", flag_of("discord/presence"), "not a yes/no value"); }

    // Clips folder: never move clips; keep using the folder 0.3 used.
    let (used, explicit) = legacy_clips(legacy, folders);
    if let Some(dir) = used {
        let (resolved, available) = if current.output_root.is_some() || !dir.is_absolute() {
            let available = dir.is_dir();
            (dir, available)
        } else {
            match clip_location(&dir) {
                Ok(root) => (root, true),
                Err(error) if error.kind() == io::ErrorKind::NotFound => (dir, false),
                Err(error) => return Err(format!("Could not use the previous clips folder {}: {error}", dir.display())),
            }
        };
        let same_as_default = folders.default_clips.as_ref().is_some_and(|default| {
            *default == resolved || clip_location(default).is_ok_and(|default| default == resolved)
        });
        if !same_as_default && (explicit || available) {
            offer(&mut plan, "outputDirectory", "output_root",
                resolved.to_str().filter(|_| resolved.is_absolute()).map(escape), "invalid clips folder path");
        }
    }

    // Audio
    if present("microphone") { offer(&mut plan, "microphone", "mic", flag_of("microphone"), "not a yes/no value"); }
    if present("systemAudio") { offer(&mut plan, "systemAudio", "system_audio", flag_of("systemAudio"), "not a yes/no value"); }
    for (old, key) in [("audio/output", "output_device"), ("audio/input", "input_device")] {
        // Same recorder device ids in 0.3 and 0.4; empty = system default (nothing to store).
        if let Some(id) = get(old).filter(|v| !v.is_empty()) {
            offer(&mut plan, old, key, Some(escape(id)), "");
        }
    }
    if let Some(codec) = get("audio/codec") {
        offer(&mut plan, "audio/codec", "audio_codec", Some(codec.to_owned()), "");
    }
    if present("audio/bitrateKbps") {
        offer(&mut plan, "audio/bitrateKbps", "audio_bitrate_kbps", int("audio/bitrateKbps").map(|v| v.to_string()), "not a number");
    }
    // Levels share 0.3's scale (0..100 %, boost 0..20 dB); values equal to the shared defaults are not pinned.
    for (old, key, default) in [("audio/systemVolume", "system_gain", 100), ("audio/microphoneVolume", "mic_gain", 100),
        ("audio/gameVolume", "game_gain", 100), ("audio/musicVolume", "music_gain", 100), ("audio/microphoneBoost", "mic_boost_db", 0)] {
        if let Some(v) = int(old).filter(|v| *v != default) {
            offer(&mut plan, old, key, Some(v.to_string()), "");
        }
    }
    for (old, key) in [("audio/systemMuted", "system_mute"), ("audio/microphoneMuted", "mic_mute"),
        ("audio/gameMuted", "game_mute"), ("audio/musicMuted", "music_mute")] {
        if flag_of(old).as_deref() == Some("on") {
            offer(&mut plan, old, key, Some("on".into()), "");
        }
    }
    // Per-application choices (which apps are recorded, which are games): same meaning as 0.4's app choices.
    let maps = ["audio/applicationIncluded", "audio/applicationGames"].map(|k| match get(k).map(variant) {
        Some(Some(Variant::Map(map))) => Some(map),
        Some(_) => {
            plan.skipped.push((k.to_owned(), "unreadable application list".into()));
            None
        }
        None => None,
    });
    if maps.iter().any(|m| m.as_ref().is_some_and(|m| !m.is_empty())) {
        let mut choices = app_choices(&maps);
        // An app the user excluded in 0.4 stays excluded.
        for (name, choice) in choices.iter_mut() {
            if current.audio.disabled_apps.iter().any(|id| id.eq_ignore_ascii_case(name)) {
                choice["included"] = json!(false);
            }
        }
        offer(&mut plan, "audio/applicationIncluded", "audio_app_choices", Some(escape(&Value::Object(choices).to_string())), "");
    }
    // Look and feel
    if present("overlay/indicator") { offer(&mut plan, "overlay/indicator", "indicator", flag_of("overlay/indicator"), "not a yes/no value"); }
    if let Some(v) = get("overlay/position") { offer(&mut plan, "overlay/position", "indicator_pos", Some(v.to_owned()), ""); }
    if let Some(v) = get("appearance/accent") { offer(&mut plan, "appearance/accent", "icon", Some(v.to_owned()), ""); }

    // Shortcuts: overlay, save, capture, pause (same actions and defaults as 0.4); only changed ones are stored.
    // Validate conflicts against the final set of shortcuts so swapped or shifted custom bindings (e.g. moving
    // save to Alt+F10 while capture moves to F8) never falsely conflict with another slot's old default.
    if let Some(list) = get("overlay/shortcuts") {
        let keys: Vec<&str> = list.split(',').map(str::trim).filter(|k| !k.is_empty()).collect();
        if keys.len() == 3 || keys.len() == 4 {
            let mut candidate = current.shortcuts.clone();
            let mut staged = Vec::new();
            for (slot, trigger) in keys.iter().enumerate() {
                let key = crate::shortcuts::KEYS[slot];
                if is_set(current, key) {
                    plan.kept.push(key.to_owned());
                    continue;
                }
                match crate::shortcuts::validate(trigger) {
                    Ok(Some(canonical)) => {
                        if canonical != crate::shortcuts::DEFAULTS[slot] {
                            candidate[slot] = Some(canonical.clone());
                            staged.push((slot, canonical));
                        }
                    }
                    Ok(None) => {}
                    Err(err) => plan.skipped.push(("overlay/shortcuts".into(), err)),
                }
            }
            for (slot, canonical) in staged {
                if let Some(other) = crate::shortcuts::conflict(&candidate, slot, &canonical) {
                    candidate[slot] = None;
                    plan.skipped.push((
                        "overlay/shortcuts".into(),
                        format!("{canonical} is already used by {}", crate::shortcuts::IDS[other]),
                    ));
                } else {
                    plan.apply.push((crate::shortcuts::KEYS[slot].to_owned(), escape(&canonical)));
                }
            }
        } else {
            plan.skipped.push(("overlay/shortcuts".into(), "unexpected shortcut list".into()));
        }
    }

    // Input overlay: restores exactly what the user had switched on in 0.3. Device access is NOT granted here: when
    // the old access rule is missing, Settings → Input asks for it as usual.
    if let Some(layout) = get("inputOverlay/layout").filter(|l| *l != "none") {
        offer(&mut plan, "inputOverlay/layout", "input_layout", Some(layout.to_owned()), "");
        // 0.3 recorded keys only with a layout (its sanitizer forced sidecar off otherwise).
        if plan.apply.iter().any(|(k, _)| k == "input_layout") && present("inputOverlay/sidecar") {
            offer(&mut plan, "inputOverlay/sidecar", "input_sidecar", flag_of("inputOverlay/sidecar"), "not a yes/no value");
        }
    }
    if let Some(v) = get("inputOverlay/corner") { offer(&mut plan, "inputOverlay/corner", "input_corner", Some(v.to_owned()), ""); }
    if present("inputOverlay/scale") { offer(&mut plan, "inputOverlay/scale", "input_scale", int("inputOverlay/scale").map(|v| v.to_string()), "not a number"); }
    if present("inputOverlay/opacity") { offer(&mut plan, "inputOverlay/opacity", "input_opacity", int("inputOverlay/opacity").map(|v| v.to_string()), "not a number"); }

    for (old, why) in DEFERRED.iter().chain(crate::legacy_migration_windows::DEFERRED.iter()) {
        if let Some(value) = get(old) {
            plan.deferred.insert((*old).to_owned(), (value.to_owned(), (*why).to_owned()));
        }
    }
    if let Some((old, value)) = legacy_overlays(legacy) {
        offer(&mut plan, old, "capture_overlays", Some(value), "");
        if plan.apply.iter().any(|(key, _)| key == "capture_overlays") {
            plan.deferred.remove(old);
        }
    }
    if let Some((value, active_routes)) = windows::routing_setting(legacy) {
        offer(&mut plan, windows::ROUTES_SOURCE, windows::ROUTING_KEY, Some(value), "");
        if active_routes && plan.apply.iter().any(|(key, _)| key == windows::ROUTING_KEY) {
            plan.deferred.remove(windows::ROUTES_SOURCE);
        }
    }
    Ok(plan)
}

// ---------------------------------------------------------------------------------------------------------------
// Running it

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// No 0.3 file: a fresh installation (nothing written).
    NoLegacy,
    /// Completed earlier (record present): nothing read.
    AlreadyDone,
    /// Migrated now; the number of settings applied.
    Migrated(usize),
    /// Migration could not complete. The 0.3 file is unchanged.
    Failed(String),
}

fn record_path(settings: &Path) -> PathBuf {
    settings.with_file_name(RECORD)
}

#[cfg(windows)]
use crate::paths::user_videos_dir as videos_dir;

/// The user's videos folder as 0.3 resolved it (`QStandardPaths::MoviesLocation`).
#[cfg(not(windows))]
pub(crate) fn videos_dir() -> Option<PathBuf> {
    let env = |name: &str| std::env::var_os(name);
    let home = crate::paths::var(&env, "HOME")?;
    let config = crate::paths::xdg(&env, "XDG_CONFIG_HOME", ".config")?;
    let from_dirs = std::fs::read_to_string(config.join("user-dirs.dirs")).ok().and_then(|text| {
        text.lines().find_map(|l| l.trim().strip_prefix("XDG_VIDEOS_DIR=")).map(|v| v.trim_matches('"').replace("$HOME", &home.to_string_lossy()))
    });
    Some(from_dirs.map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join("Videos")))
}

/// Exercise only the legacy import against test-owned fixtures. Core holds its profile lock
/// for the session. Reacquiring it between test imports can race a fork in a parallel Linux
/// test that briefly inherits the previous lock descriptor before exec closes it.
#[cfg(test)]
pub(crate) fn migrate(legacy_path: &Path, settings_path: &Path, folders: &Folders) -> Outcome {
    import_legacy(std::iter::once(legacy_path), settings_path, folders)
}

pub(crate) fn migrate_candidates<'a>(
    candidates: impl IntoIterator<Item = &'a Path>,
    settings_path: &Path,
    folders: &Folders,
) -> Outcome {
    let outcome = import_legacy(candidates, settings_path, folders);
    if matches!(outcome, Outcome::Migrated(_) | Outcome::AlreadyDone) {
        if let Err(error) = migrate_audio_modes(settings_path) {
            return Outcome::Failed(format!("Could not convert the previous audio layout: {error}"));
        }
    }
    outcome
}

fn import_legacy<'a>(
    candidates: impl IntoIterator<Item = &'a Path>,
    settings_path: &Path,
    folders: &Folders,
) -> Outcome {
    let record = record_path(settings_path);
    match Snapshot::read(&record) {
        Ok(Some(file)) => return match check_record(&file) {
            Ok(body) if body.get("supplement").is_none() || needs_windows_routing_supplement(&body)
                || deferred_overlays(&body).is_some() =>
                supplement(file, body, settings_path, folders),
            Ok(_) => Outcome::AlreadyDone,
            Err(error) => Outcome::Failed(error.to_string()),
        },
        Ok(None) => {}
        Err(error) => return Outcome::Failed(format!("Could not read the migration record: {error}")),
    }
    let mut source_failures = Vec::new();
    let selected = candidates.into_iter().find_map(|path| {
        let read = (|| {
            let Some(source) = Snapshot::read(path)? else { return Ok(None) };
            let legacy = read_open(path, &source.file)?;
            Snapshot::verify(Some(&source), path)?;
            Ok::<_, io::Error>(Some((path, source, legacy)))
        })();
        match read {
            Ok(input) => input,
            Err(error) => {
                source_failures.push(json!({ "source": path.to_string_lossy(), "reason": error.to_string() }));
                None
            }
        }
    });
    let Some((legacy_path, source, legacy)) = selected else {
        return if source_failures.is_empty() {
            Outcome::NoLegacy
        } else {
            Outcome::Failed(format!("Could not read the previous Shadowless settings: {}", json!(source_failures)))
        };
    };
    let destination = match Snapshot::read(settings_path) {
        Ok(file) => file,
        Err(err) => return Outcome::Failed(format!("Could not open the current settings: {err}")),
    };
    if destination.as_ref().is_some_and(|file| source.aliases(file)) {
        return Outcome::Failed("The previous and current settings refer to the same file.".into());
    }
    let current = match &destination {
        Some(file) => {
            match file.require_single_link().and_then(|()| read_text(&file.file)).and_then(|text| Settings::parse_migration_input(&text)) {
                Ok(settings) => settings,
                Err(err) => return Outcome::Failed(format!("Could not read the current settings: {err}")),
            }
        }
        None => Settings::default(),
    };
    let verify = || {
        Snapshot::verify(Some(&source), legacy_path)?;
        Snapshot::verify(destination.as_ref(), settings_path)?;
        Snapshot::verify(None, &record)
    };
    let plan = match plan(&legacy, &current, folders) {
        Ok(plan) => plan,
        Err(error) => return Outcome::Failed(error),
    };
    let mut next = current.clone();
    if let Err((key, err)) = next.apply_migration_fields(&plan.apply) {
        return Outcome::Failed(format!("A previous setting could not be applied ({key}): {err}"));
    }
    if next != current {
        let fields = plan.apply.iter().map(|(key, value)| (key.as_str(), value.as_str())).collect::<Vec<_>>();
        let result = Settings::stage_audio_fields(settings_path, &fields).and_then(|staged| {
            verify()?;
            staged.commit()
        });
        if let Err(err) = result {
            return Outcome::Failed(format!("Could not save the migrated settings: {err}"));
        }
        if Settings::load(settings_path) != next {
            return Outcome::Failed("The migrated settings did not read back correctly.".into());
        }
    } else if let Err(err) = verify() {
        return Outcome::Failed(format!("Could not verify settings before recording migration: {err}"));
    }
    let mut body = json!({
        "version": 1,
        "supplement": { "applied": [], "kept": [], "source_read": true },
        "source": legacy_path.to_string_lossy(),
        "source_failures": source_failures,
        "applied": plan.apply.iter().map(|(k, _)| k).collect::<Vec<_>>(),
        "kept": plan.kept,
        "skipped": plan.skipped.iter().map(|(k, r)| json!({ "key": k, "reason": r })).collect::<Vec<_>>(),
        "deferred": plan.deferred.iter().map(|(k, (v, r))| (k.clone(), json!({ "value": v, "reason": r }))).collect::<Map<_, _>>(),
    });
    if windows::is_windows_source(legacy_path) {
        body["windows_audio_supplement"] = json!(true);
    }
    match write_record(&record, None, &serde_json::to_vec_pretty(&body).unwrap_or_default()) {
        Ok(()) => Outcome::Migrated(plan.apply.len()),
        Err(err) => Outcome::Failed(format!("Could not record the migration: {err}")),
    }
}

/// Settings a record written by a 0.4.0 RC build (no `supplement` field) may still lack, adopted once by
/// [`supplement`]. The record stays version 1 (extra fields only), so an older build still accepts it.
const SUPPLEMENT_KEYS: [&str; 1] = ["audio_app_choices"];

fn needs_windows_routing_supplement(body: &Value) -> bool {
    body.get("windows_audio_supplement").is_none() && body["source"].as_str()
        .is_some_and(|source| windows::is_windows_source(Path::new(source)))
}

fn deferred_overlays(body: &Value) -> Option<(&'static str, String)> {
    if body.get("capture_overlays_supplement").is_some() { return None; }
    let values = ["overlays/scene", "windows/captureOverlays"].into_iter().filter_map(|key| {
        body["deferred"][key]["value"].as_str().map(|value| (key.to_owned(), value.to_owned()))
    }).collect();
    legacy_overlays(&values)
}

fn check_record(record: &Snapshot) -> io::Result<Value> {
    record.require_single_link()?;
    let body: Value = serde_json::from_str(&read_text(&record.file)?)?;
    let string_list = |key: &str| body[key].as_array().is_some_and(|items| items.iter().all(Value::is_string));
    if body["version"].as_u64() == Some(1)
        && body["source"].as_str().is_some_and(|source| !source.is_empty())
        && string_list("applied") && string_list("kept")
        && body["skipped"].is_array() && body["deferred"].is_object()
    {
        Ok(body)
    } else {
        Err(io::Error::new(io::ErrorKind::InvalidData, "invalid migration completion record"))
    }
}

pub(crate) fn migrate_audio_modes_on_start(path: &Path) -> io::Result<()> {
    if FAILED_IMPORT.lock().unwrap().as_deref() == Some(path) {
        return Ok(());
    }
    migrate_audio_modes(path)
}

/// Called with the Core profile lock, after any 0.3 settings and deferred inputs have been imported.
fn migrate_audio_modes(path: &Path) -> io::Result<()> {
    let destination = Snapshot::read(path)?;
    let settings = match &destination {
        Some(file) => {
            file.require_single_link()?;
            Settings::parse_audio_migration_input(&read_text(&file.file)?)?
        }
        None => Settings::default(),
    };
    if settings.audio.mode.is_some() {
        return Ok(());
    }
    let record = record_path(path);
    let record_file = Snapshot::read(&record)?;
    let mut body = record_file.as_ref().map(check_record).transpose()?;
    if body.as_ref().is_some_and(|body| body.get("supplement").is_none() || needs_windows_routing_supplement(body)) {
        // A pending 0.3 import may still provide the layout or the source enables.
        return Ok(());
    }
    let legacy_source = body.as_ref().and_then(|body| body["source"].as_str())
        .filter(|_| body.as_ref().is_some_and(|body| body["source_kind"] != "core"));
    let platform = match legacy_source {
        Some(source) if windows::is_windows_source(Path::new(source)) => audio_modes::ProfileKind::Windows,
        Some(_) => audio_modes::ProfileKind::Linux,
        None if cfg!(windows) => audio_modes::ProfileKind::Windows,
        None => audio_modes::ProfileKind::Linux,
    };
    let deferred = body.as_ref().and_then(|body| body["deferred"].as_object()).map(|entries| {
        entries.iter().filter_map(|(key, entry)| Some((key.clone(), entry["value"].as_str()?.to_owned())))
            .collect::<BTreeMap<_, _>>()
    });
    let legacy = legacy_source.and(deferred.as_ref());
    let conversion = audio_modes::convert(&settings, platform, legacy, destination.is_none() && legacy.is_none());
    let formatted = conversion.separate.format();
    let mut fields = vec![("audio_mode", conversion.mode.as_str())];
    if settings.audio.separate.is_none() {
        fields.push(("audio_separate", &formatted));
    }
    for (key, value) in [
        ("system_audio", conversion.system.filter(|_| settings.audio.system_enabled.is_none())),
        ("mic", conversion.mic.filter(|_| settings.mic.is_none())),
    ] {
        if let Some(enabled) = value {
            fields.push((key, if enabled { "on" } else { "off" }));
        }
    }
    let staged = Settings::stage_audio_fields(path, &fields)?;
    Snapshot::verify(destination.as_ref(), path)?;
    // Record any losses before publishing the mode marker. If interrupted, the same inputs can be converted again.
    if !conversion.notices.is_empty() {
        let body = body.get_or_insert_with(|| json!({
            "version": 1, "source": path.to_string_lossy(), "source_kind": "core", "supplement": {},
            "applied": [], "kept": [], "skipped": [], "deferred": {},
        }));
        body["audio_modes"] = json!({"notices": conversion.notices});
        write_record(&record, record_file.as_ref(), &serde_json::to_vec_pretty(body)?)?;
    }
    staged.commit()
}

pub(crate) fn audio_mode_notices(path: &Path) -> Option<Value> {
    let record = Snapshot::read(&record_path(path)).ok().flatten()?;
    check_record(&record).ok()?["audio_modes"]["notices"].as_array().cloned().map(Value::Array)
}

/// A profile migrated by an earlier 0.4.0 build (record without `supplement`) adopts, once, the audio choices that build could
/// not: per-application choices it skipped. Keep the original dynamic-audio switch as conversion evidence. Same rules as the first run: only
/// settings not explicitly set now, never one that build already applied (the user may have changed it since), the
/// 0.3 file only read. Without a readable 0.3 file the record is upgraded with nothing adopted.
fn supplement(record_file: Snapshot, mut body: Value, settings_path: &Path, folders: &Folders) -> Outcome {
    let record = record_path(settings_path);
    let applied_before = |key: &str| body["applied"].as_array().is_some_and(|keys| keys.iter().any(|k| k == key));
    let source = PathBuf::from(body["source"].as_str().unwrap_or_default());
    let windows_routing = needs_windows_routing_supplement(&body);
    let overlay_supplement = deferred_overlays(&body);
    let base_supplement = body.get("supplement").is_none();
    let adopt = |key: &str| !applied_before(key) && (
        base_supplement && SUPPLEMENT_KEYS.contains(&key) || windows_routing && key == windows::ROUTING_KEY
    );
    // Same order as the first migration: the recorded file, then (Windows) its `config.json.bak` copy.
    // Absent everywhere: nothing left to adopt. Unreadable with no intact copy: fail and retry at the next start.
    let mut candidates = vec![source.clone()];
    if windows::is_windows_source(&source) && source.file_name().is_some_and(|n| n.eq_ignore_ascii_case("config.json")) {
        candidates.push(source.with_file_name("config.json.bak"));
    }
    let mut failure = None;
    let mut legacy = None;
    let mut source = source;
    for path in candidates {
        match Snapshot::read(&path) {
            Ok(None) => {}
            Ok(Some(snapshot)) => match read_open(&path, &snapshot.file) {
                Ok(values) => { legacy = Some((snapshot, values)); source = path; break; }
                Err(err) => { failure.get_or_insert(err); }
            },
            Err(err) => { failure.get_or_insert(err); }
        }
    }
    if let (None, Some(err)) = (&legacy, failure) {
        return Outcome::Failed(format!("Could not read the previous Shadowless settings: {err}"));
    }
    let destination = match Snapshot::read(settings_path) {
        Ok(file) => file,
        Err(err) => return Outcome::Failed(format!("Could not open the current settings: {err}")),
    };
    let current = match &destination {
        Some(file) => match file.require_single_link().and_then(|()| read_text(&file.file)).and_then(|text| Settings::parse_migration_input(&text)) {
            Ok(settings) => settings,
            Err(err) => return Outcome::Failed(format!("Could not read the current settings: {err}")),
        },
        None => Settings::default(),
    };
    let mut adopted = Vec::new();
    let mut fields = Vec::new();
    let mut kept = Vec::new();
    let mut next = current.clone();
    let mut restored_routes = false;
    let restore_overlays = !applied_before("capture_overlays") && !is_set(&current, "capture_overlays");
    if let Some((_, legacy)) = &legacy {
        let plan = match plan(legacy, &current, folders) {
            Ok(plan) => plan,
            Err(error) => return Outcome::Failed(error),
        };
        for (key, value) in plan.apply.iter().filter(|(key, _)| adopt(key)) {
            if let Err(err) = next.set(key, value) {
                return Outcome::Failed(format!("A previous setting could not be applied ({key}): {err}"));
            }
            adopted.push(key.clone());
            fields.push((key.clone(), value.clone()));
            if key == windows::ROUTING_KEY {
                restored_routes = !plan.deferred.contains_key(windows::ROUTES_SOURCE);
            }
        }
        kept.extend(plan.kept.into_iter().filter(|key| adopt(key)));
        if body["deferred"].get("audio/dynamicApplicationMode").is_none() {
            if let Some(value) = plan.deferred.get("audio/dynamicApplicationMode") {
                body["deferred"]["audio/dynamicApplicationMode"] = json!({"value": value.0, "reason": value.1});
            }
        }
    } else if windows_routing && body["deferred"].get(windows::ROUTES_SOURCE).is_some()
        && !is_set(&current, windows::ROUTING_KEY)
    {
        if let Err(err) = next.set(windows::ROUTING_KEY, &windows::review_required_token()) {
            return Outcome::Failed(format!("Could not record the unavailable Windows audio layout: {err}"));
        }
        adopted.push(windows::ROUTING_KEY.into());
        fields.push((windows::ROUTING_KEY.into(), windows::review_required_token()));
    }
    if let Some((old, fallback)) = overlay_supplement {
        let key = "capture_overlays";
        if restore_overlays {
            let value = legacy.as_ref().and_then(|(_, settings)| legacy_overlays(settings))
                .map_or(fallback, |(_, value)| value);
            if let Err(error) = next.set(key, &value) {
                return Outcome::Failed(format!("Could not restore the capture overlay scene: {error}"));
            }
            adopted.push(key.into());
            fields.push((key.into(), value));
            body["deferred"].as_object_mut().unwrap().remove(old);
        }
        body["capture_overlays_supplement"] = json!({ "applied": restore_overlays });
    }
    let verify = || {
        if let Some((snapshot, _)) = &legacy {
            Snapshot::verify(Some(snapshot), &source)?;
        }
        Snapshot::verify(destination.as_ref(), settings_path)?;
        Snapshot::verify(Some(&record_file), &record)
    };
    if next != current {
        let fields = fields.iter().map(|(key, value)| (key.as_str(), value.as_str())).collect::<Vec<_>>();
        if let Err(err) = Settings::stage_audio_fields(settings_path, &fields).and_then(|staged| { verify()?; staged.commit() }) {
            return Outcome::Failed(format!("Could not save the migrated settings: {err}"));
        }
        if Settings::load(settings_path) != next {
            return Outcome::Failed("The migrated settings did not read back correctly.".into());
        }
    } else if let Err(err) = verify() {
        return Outcome::Failed(format!("Could not verify settings before recording migration: {err}"));
    }
    if base_supplement {
        body["supplement"] = json!({ "applied": adopted, "kept": kept, "source_read": legacy.is_some() });
    }
    if windows_routing {
        body["windows_audio_supplement"] = json!({ "applied": adopted.iter().any(|key| key == windows::ROUTING_KEY),
            "source_read": legacy.is_some() });
        if restored_routes {
            body["deferred"].as_object_mut().unwrap().remove(windows::ROUTES_SOURCE);
        }
    }
    match write_record(&record, Some(&record_file), &serde_json::to_vec_pretty(&body).unwrap_or_default()) {
        Ok(()) => Outcome::Migrated(adopted.len()),
        Err(err) => Outcome::Failed(format!("Could not record the migration: {err}")),
    }
}

/// Atomically write the record; `expected` is the record being replaced (None: none may exist yet).
fn write_record(path: &Path, expected: Option<&Snapshot>, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&tmp)?;
    let result = file.write_all(bytes).and_then(|()| file.sync_all())
        .map(|()| drop(file))
        .and_then(|()| Snapshot::verify(expected, path))
        .and_then(|()| std::fs::rename(&tmp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
#[path = "legacy_migration_tests.rs"]
mod tests;

impl Settings {
    /// Lock a startup profile and refuse a confirmed alias of any known legacy source.
    /// Unreadable candidates are left to migration's own source selection.
    pub fn lock_profile_refusing_legacy(
        path: &Path,
        legacy: &[PathBuf],
    ) -> io::Result<crate::settings::SettingsProfile> {
        let profile = Self::lock_profile(path)?;
        if !legacy.is_empty() {
            if let Some(settings) = Snapshot::read(&profile.path)? {
                for candidate in legacy {
                    if Snapshot::read(candidate).ok().flatten().is_some_and(|source| source.aliases(&settings)) {
                        return Err(legacy_alias());
                    }
                }
            }
        }
        Ok(profile)
    }
}

fn legacy_alias() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "the previous and current settings refer to the same file")
}

impl crate::settings::SettingsProfile {
    /// Refuse to start Core on a settings path that refers to the legacy file.
    pub fn ensure_distinct_legacy_source(&self, legacy: &Path) -> io::Result<()> {
        if let (Some(source), Some(settings)) = (Snapshot::read(legacy)?, Snapshot::read(&self.path)?) {
            if source.aliases(&settings) {
                return Err(legacy_alias());
            }
        }
        Ok(())
    }

    /// Migrate with the profile lock held. The source is chosen by the production entry point.
    pub fn migrate_legacy(&self, legacy: &Path, default_clips: Option<&Path>) -> String {
        self.migrate_legacy_candidates(std::iter::once(legacy), default_clips)
    }

    pub(crate) fn migrate_legacy_candidates<'a>(
        &self,
        candidates: impl IntoIterator<Item = &'a Path>,
        default_clips: Option<&Path>,
    ) -> String {
        #[cfg(target_os = "linux")]
        let autostart_entry = crate::autostart::release_login_enabled(
            crate::paths::xdg(&|name| std::env::var_os(name), "XDG_CONFIG_HOME", ".config").as_deref());
        #[cfg(windows)]
        let autostart_entry = crate::autostart::release_run_entry_present();
        #[cfg(not(any(target_os = "linux", windows)))]
        let autostart_entry = false;
        let folders = Folders { videos: videos_dir(), default_clips: default_clips.map(Path::to_owned), autostart_entry };
        let outcome = migrate_candidates(candidates, &self.path, &folders);
        let mut failed_import = FAILED_IMPORT.lock().unwrap();
        if matches!(outcome, Outcome::Failed(_)) {
            *failed_import = Some(self.path.clone());
        } else if failed_import.as_deref() == Some(&self.path) {
            *failed_import = None;
        }
        drop(failed_import);
        let (state, detail) = match outcome {
            Outcome::NoLegacy => ("none", String::new()),
            Outcome::AlreadyDone => ("done", String::new()),
            Outcome::Migrated(n) => ("migrated", n.to_string()),
            Outcome::Failed(why) => ("failed", why),
        };
        let _ = crate::MIGRATION.set(json!({ "state": state, "detail": detail }).to_string());
        format!("legacy migration: {state} {detail}")
    }
}
