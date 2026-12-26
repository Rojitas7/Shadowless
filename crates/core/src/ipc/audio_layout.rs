use contracts::{
    planned_tracks, AppAudioGroup, AppAudioPreferences, AudioMode, AudioPlan, AudioRouting,
    DynamicAudioEvent, EffectiveAudio, GroupSet, PlannedTrack, Separation, TrackRole,
};
use serde_json::{json, Value};
use shadowless_media::{AudioLayout, CancellationToken, ClipInfo, LayoutGroup, LayoutStream, MediaError, MediaService, StreamKind};
#[cfg(any(target_os = "linux", test))]
use std::{fs::{self, File}, io::Read};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub(super) enum LayoutSource {
    Configured(AudioLayout),
    Observed(ObservedLayout),
}

impl LayoutSource {
    pub fn needs_category_mix(&self) -> bool {
        matches!(self, Self::Observed(observed) if observed.needs_category_mix())
    }
}

pub(super) struct RecordedAudio {
    pub started: SystemTime,
    pub prefs: AppAudioPreferences,
    routing: AudioRouting,
    mode: AudioMode,
    separate: Separation,
    system: bool,
    mic: bool,
    bitrate_kbps: Option<u32>,
    base_titles: Vec<String>,
    assigned_apps: BTreeMap<usize, String>,
    spool: Option<PathBuf>,
    manifest: Option<(PathBuf, Vec<Stem>)>,
    pub microphone: Option<Value>,
    pub details: super::audio::AudioNotices,
    pub overflow_omitted: u64,
    pub dynamic_evidence: bool,
    pub ready_acknowledged: bool,
    /// Verified-by-adapter inventories awaiting their clip.
    inventories: std::collections::VecDeque<contracts::TerminalInventory>,
    registered: BTreeMap<String, (String, bool)>,
    overflow: BTreeSet<String>,
}

impl RecordedAudio {
    pub fn new(effective: &EffectiveAudio, started: SystemTime) -> Option<Self> {
        let config = &effective.config;
        let system = config.system_enabled != Some(false);
        let mic = config.mic_enabled == Some(true);
        let base_titles = if config.mode == AudioMode::Individual {
            let mut titles: Vec<String> = planned_tracks(config.mode, config.separate, system, mic).into_iter()
                .map(|track| track.title(config.mode).into()).collect();
            // In the order the recorder writes them (GSR: Microphone before PC (other)); unknown titles keep plan order.
            titles.sort_by_key(|title| config.track_names.iter().position(|(_, name)| name == title).unwrap_or(usize::MAX));
            titles
        } else {
            config.track_names.iter().map(|(_, name)| name.clone()).collect()
        };
        let assigned_apps = match &config.plan {
            AudioPlan::Tracks(tracks) if config.mode == AudioMode::Individual => tracks.iter()
                .filter_map(|track| match &track.role {
                    TrackRole::Application(app) => Some((usize::from(track.number.get() - 1), app.0.clone())),
                    _ => None,
                }).collect(),
            _ => BTreeMap::new(),
        };
        Some(Self {
            started,
            prefs: config.apps.clone(),
            routing: config.routing,
            mode: config.mode,
            separate: config.separate,
            system,
            mic,
            bitrate_kbps: config.bitrate_kbps,
            base_titles,
            assigned_apps,
            spool: None,
            manifest: None,
            microphone: None,
            details: Default::default(),
            overflow_omitted: 0,
            dynamic_evidence: false,
            ready_acknowledged: false,
            inventories: Default::default(),
            registered: BTreeMap::new(),
            overflow: BTreeSet::new(),
        })
    }

    pub fn event(&mut self, event: DynamicAudioEvent) -> Option<String> {
        let (name, data) = match event {
            DynamicAudioEvent::SpoolOpened(path) => {
                self.spool = Some(path);
                return None;
            }
            DynamicAudioEvent::App { name, game } => {
                if !self.system && matches!(self.mode, AudioMode::Groups | AudioMode::Individual) {
                    return None;
                }
                self.dynamic_evidence = true;
                let key = name.to_ascii_lowercase();
                if self.registered.contains_key(&key) || self.registered.len() >= 64 {
                    return None;
                }
                self.overflow.remove(&key);
                self.registered.insert(key, (name.clone(), game));
                let (group, choice) = self.prefs.classify(&name);
                let group = if self.mode == AudioMode::Groups {
                    match self.separate.category_track(if game { AppAudioGroup::Game } else { group }) {
                        PlannedTrack::Game => AppAudioGroup::Game,
                        PlannedTrack::Chat => AppAudioGroup::Chat,
                        PlannedTrack::Music => AppAudioGroup::Music,
                        _ => AppAudioGroup::Pc,
                    }
                } else {
                    group
                };
                (
                    "audio-app",
                    json!({"name":name,"game":game,"group":group.id(),"included":
                        matches!(self.mode, AudioMode::Groups | AudioMode::Individual) || choice.included}),
                )
            }
            DynamicAudioEvent::AppFailed { name, reason } => {
                let data = json!({"name":super::audio::short_text(&name),"reason":super::audio::short_text(&reason)});
                self.details.record("audio-app-failed", &data);
                ("audio-app-failed", data)
            }
            DynamicAudioEvent::Overflow { name } => {
                self.dynamic_evidence = true;
                let key = name.to_ascii_lowercase();
                if self.registered.contains_key(&key) || self.overflow.contains(&key) {
                    return None;
                }
                if self.overflow.len() >= 64 {
                    self.overflow_omitted = self.overflow_omitted.saturating_add(1);
                    return (self.overflow_omitted == 1).then(|| r#"event audio-degraded {"reason":"OverflowIdentitiesOmitted"}"#.into());
                }
                self.overflow.insert(key);
                ("audio-overflow", json!({"name":super::audio::short_text(&name)}))
            }
            DynamicAudioEvent::Finalized { path, streams } => {
                self.dynamic_evidence = true;
                ("audio-finalized", json!({"path":path,"streams":streams}))
            }
            DynamicAudioEvent::FinalizeFailed { path } => {
                let data = json!({"path":super::audio::short_text(&path.to_string_lossy())});
                self.details.record("audio-finalize-failed", &data);
                ("audio-finalize-failed", data)
            }
            DynamicAudioEvent::Microphone { available, source } => {
                let data = json!({"available":available,"source":super::audio::short_text(&source)});
                self.microphone = Some(data.clone());
                ("audio-mic", data)
            }
            DynamicAudioEvent::Ready { .. } => {
                // Positive engine acknowledgement (`shadowless_audio_ready|1`); the adapter already matched it.
                self.dynamic_evidence = true;
                self.ready_acknowledged = true;
                return None;
            }
            // Successful terminal inventories wait here for their clip.
            // If a replay save succeeded with per-app route-unavailable warnings, keep the
            // inventory for clip verification and surface the warning with the affected sources.
            DynamicAudioEvent::Terminal(inventory) => {
                if inventory.success {
                    let warning = inventory.has_route_warnings().then(|| {
                        let sources: Vec<Value> = inventory.omitted.iter()
                            .map(|(title, reason)| json!({
                                "name": super::audio::short_text(title),
                                "reason": super::audio::short_text(reason),
                            }))
                            .collect();
                        let path = inventory.path.as_ref().map(|p| p.to_string_lossy().into_owned());
                        json!({"reason": "ReplayAudioRouteUnavailable", "path": path, "sources": sources})
                    });
                    if self.inventories.len() >= 4 {
                        self.inventories.pop_front();
                    }
                    self.inventories.push_back(*inventory);
                    if let Some(data) = warning {
                        self.details.record("audio-degraded", &data);
                        return Some(format!("event audio-degraded {data}"));
                    }
                }
                return None;
            }
            DynamicAudioEvent::Degraded { reason } => {
                let data = json!({"reason":reason});
                self.details.record("audio-degraded", &data);
                ("audio-degraded", data)
            }
        };
        Some(format!("event {name} {data}"))
    }

    #[cfg(target_os = "linux")]
    pub fn snapshot_manifests(&mut self) {
        let Some(entries) = self.spool.as_ref().and_then(|path| fs::read_dir(path).ok()) else {
            return;
        };
        // Called before verified cleanup. Only one finalization can be
        // outstanding, and only its output can consume the snapshot.
        let mut latest = None;
        for entry in entries.flatten() {
            if !entry.file_name().to_string_lossy().starts_with("shadowless-audio-")
                || !entry.file_type().is_ok_and(|kind| kind.is_dir())
            {
                continue;
            }
            let path = entry.path().join("manifest.json");
            let Some(time) = path.metadata().ok().and_then(|meta| meta.modified().ok()) else { continue };
            if latest.as_ref().is_none_or(|(previous, _)| time > *previous) {
                if let Some(manifest) = read_manifest(&path) {
                    latest = Some((time, manifest));
                }
            }
        }
        self.manifest = latest.map(|(_, manifest)| manifest);
    }

    pub fn for_clip(&mut self, path: &Path) -> Option<ObservedLayout> {
        if !matches!(self.routing, AudioRouting::Dynamic | AudioRouting::Static)
            && !(self.mode == AudioMode::Single && !self.base_titles.is_empty())
        {
            return None;
        }
        let manifest = self.manifest.as_ref().is_some_and(|(base, _)| base == path)
            .then(|| self.manifest.take().expect("matching snapshot").1);
        let inventory = self.inventories.iter()
            .position(|inventory| inventory.path.as_deref().is_some_and(|reported| {
                reported == path || reported.canonicalize().is_ok_and(|reported| reported == path)
            }))
            .and_then(|index| self.inventories.remove(index));
        Some(ObservedLayout {
            dynamic: self.routing == AudioRouting::Dynamic,
            modes: Some(ModeLayout {
                mode: self.mode, separate: self.separate, system: self.system, mic: self.mic,
                bitrate_kbps: self.bitrate_kbps,
                registered: self.registered.clone(), assigned_apps: self.assigned_apps.clone(),
            }),
            base_titles: self.base_titles.clone(),
            prefs: self.prefs.clone(),
            manifest,
            inventory,
        })
    }

    pub fn overflow_count(&self) -> usize {
        self.overflow.len()
    }

    pub fn registered_count(&self) -> usize {
        self.registered.len()
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Stem {
    stream_index: u32,
    title: String,
    app: Option<String>,
}

#[cfg(any(target_os = "linux", test))]
fn read_manifest(path: &Path) -> Option<(PathBuf, Vec<Stem>)> {
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(256 * 1024)
        .read_to_end(&mut bytes)
        .ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    if value["version"].as_u64()? != 1 {
        return None;
    }
    let base = PathBuf::from(value["base"].as_str()?);
    if !base.is_absolute() {
        return None;
    }
    let mut stems = BTreeMap::new();
    let entries = value["stems"].as_array()?;
    if entries.len() > 66 { return None; }
    for stem in entries {
        let index = stem["index"].as_u64()?;
        let name = stem["name"].as_str()?;
        let kind = stem["kind"].as_str()?;
        let app = stem["app"].as_str().filter(|_| kind == "app");
        let valid = match kind {
            "app" => app.is_some_and(|app| valid_app_name(app)
                && (app == name || app_title(name).is_some_and(|(legacy, _, _)| app == legacy))),
            "category" => matches!(name, "Game" | "Chat" | "Music"),
            "pc" => name == "PC",
            "remainder" => matches!(name, "PC" | "PC (other)"),
            "microphone" => name == "Microphone",
            _ => false,
        };
        let stream_index = u32::try_from(stem["stream_index"].as_u64()?).ok()?;
        if !valid || stem["state"] == "pending"
            || stems.insert(index, Stem { stream_index, title: name.into(), app: app.map(str::to_owned) }).is_some()
        {
            return None;
        }
    }
    Some((base.canonicalize().ok()?, stems.into_values().collect()))
}

/// Layout-worker error for a clip whose audio contradicts the recorder's terminal inventory.
pub(super) const INVENTORY_MISMATCH: &str = "Replay audio does not match the recorder's terminal inventory";

pub(super) struct ObservedLayout {
    dynamic: bool,
    modes: Option<ModeLayout>,
    base_titles: Vec<String>,
    prefs: AppAudioPreferences,
    manifest: Option<Vec<Stem>>,
    inventory: Option<contracts::TerminalInventory>,
}

struct ModeLayout {
    mode: AudioMode,
    separate: Separation,
    system: bool,
    mic: bool,
    bitrate_kbps: Option<u32>,
    registered: BTreeMap<String, (String, bool)>,
    assigned_apps: BTreeMap<usize, String>,
}

impl ObservedLayout {
    /// An application stem the user excluded: never kept in a saved clip (the recorder still captures it while the
    /// dynamic session runs; see AUDIO_MODES_040.md "Exclusions").
    fn excluded_stem(&self, title: Option<&str>, app: Option<&str>) -> bool {
        let legacy = title.and_then(app_title);
        legacy.is_some_and(|(_, _, included)| !included)
            || app.or(legacy.map(|(name, _, _)| name)).is_some_and(|name| !self.prefs.classify(name).1.included)
    }

    /// Individual (or any non-category dynamic) clip that contains excluded stems: the same layout without them.
    /// Returns the filtered layout and the kept stream indexes, one per output track (stream copy only).
    pub fn without_excluded(&self, info: &shadowless_media::ClipInfo, layout: &AudioLayout)
        -> Option<(AudioLayout, Vec<Vec<u32>>)>
    {
        let audio: Vec<_> = info.streams.iter().filter(|s| s.kind == StreamKind::Audio).collect();
        let excluded: Vec<bool> = audio.iter().map(|stream| {
            let stem = self.manifest.as_ref().and_then(|stems| stems.iter().find(|stem| stem.stream_index == stream.index));
            self.excluded_stem(stream.recorded_title(), stem.and_then(|stem| stem.app.as_deref()))
        }).collect();
        if !excluded.contains(&true) {
            return None;
        }
        let mut filtered = AudioLayout { version: layout.version, groups: Vec::new(), streams: Vec::new() };
        let mut inputs = Vec::new();
        for stream in &layout.streams {
            let position = stream.audio_index as usize;
            if excluded.get(position).copied().unwrap_or(true) {
                continue;
            }
            filtered.streams.push(shadowless_media::LayoutStream { audio_index: inputs.len() as u32, ..stream.clone() });
            inputs.push(vec![audio[position].index]);
        }
        filtered.groups = layout.groups.iter()
            .filter(|group| filtered.streams.iter().any(|stream| stream.group_id == group.id)).cloned().collect();
        Some((filtered, inputs))
    }

    pub fn needs_category_mix(&self) -> bool {
        cfg!(target_os = "linux")
            && self.modes.as_ref().is_some_and(|mode| {
                mode.mode == AudioMode::Groups && (self.dynamic || !mode.system)
            })
    }

    pub fn mix_categories(
        &self,
        service: &MediaService,
        path: &Path,
        info: &ClipInfo,
        cancel: &CancellationToken,
        progress: &mut dyn FnMut(f64),
    ) -> Result<(), MediaError> {
        let audio: Vec<_> = info
            .streams
            .iter()
            .filter(|track| track.kind == StreamKind::Audio)
            .collect();
        let tracks: Vec<_> = audio
            .iter()
            .map(|track| (track.index, track.recorded_title()))
            .collect();
        let (layout, inputs) = self
            .category_tracks(&tracks)
            .ok_or(MediaError::InvalidSource(
                "Audio stems do not match the recording categories",
            ))?;
        // GSR's automatic encoder targets. Matroska usually omits stream bitrate,
        // and a probed average for VBR audio is different from the encoder target.
        let bitrate = self
            .modes
            .as_ref()
            .and_then(|mode| mode.bitrate_kbps)
            .filter(|&rate| rate > 0)
            .unwrap_or_else(|| {
                if audio
                    .first()
                    .is_some_and(|track| track.codec.as_deref() == Some("aac"))
                {
                    160
                } else {
                    128
                }
            });
        service.mix_recording_categories_with_progress(path, info, &layout, &inputs, bitrate, cancel, progress)
    }

    fn category_tracks(
        &self,
        tracks: &[(u32, Option<&str>)],
    ) -> Option<(AudioLayout, Vec<Vec<u32>>)> {
        let mode = self.modes.as_ref()?;
        let buses = planned_tracks(AudioMode::Groups, mode.separate, mode.system, mode.mic);
        let mut layout = AudioLayout {
            version: AudioLayout::RECORDING_CATEGORIES_VERSION,
            groups: Vec::new(),
            streams: Vec::new(),
        };
        for (index, bus) in buses.iter().enumerate() {
            let group = LayoutGroup::recording_category(bus.title(AudioMode::Groups))?;
            layout.streams.push(LayoutStream {
                audio_index: index as u32,
                group_id: group.id.clone(),
                sources: Vec::new(),
            });
            layout.groups.push(group);
        }

        let mut inputs = vec![Vec::new(); buses.len()];
        let mut seen_mic = false;
        for (ordinal, &(index, actual)) in tracks.iter().enumerate() {
            let stem = self
                .manifest
                .as_ref()
                .and_then(|stems| stems.iter().find(|stem| stem.stream_index == index));
            let reported = self
                .inventory
                .as_ref()
                .and_then(|inventory| inventory.stems.iter().find(|stem| stem.index == index));
            let title = actual
                .or_else(|| reported.map(|stem| stem.title.as_str()))
                .or_else(|| stem.map(|stem| stem.title.as_str()))
                .or_else(|| {
                    (!self.dynamic)
                        .then(|| self.base_titles.get(ordinal).map(String::as_str))
                        .flatten()
                });
            if reported.is_some_and(|stem| Some(stem.title.as_str()) != title)
                || stem.is_some_and(|stem| Some(stem.title.as_str()) != title)
            {
                return None;
            }

            let app = stem.and_then(|stem| stem.app.as_deref());
            if app.is_some() || title.and_then(app_title).is_some() {
                if self.excluded_stem(title, app) {
                    continue; // Excluded: left out of every category, so it is not in the clip.
                }
            }
            let (bus, source) = match title {
                Some("Microphone") if app.is_none() && mode.mic && !seen_mic => {
                    seen_mic = true;
                    (
                        if mode.separate.mic {
                            PlannedTrack::Microphone
                        } else {
                            PlannedTrack::Pc
                        },
                        Some("mic".into()),
                    )
                }
                Some("PC (other)" | "PC") if app.is_none() && mode.system => {
                    (PlannedTrack::Pc, Some("system".into()))
                }
                _ if mode.system => {
                    let legacy = title.and_then(app_title);
                    let name = app
                        .or_else(|| legacy.map(|(name, _, _)| name))
                        .or(title)
                        .unwrap_or_default();
                    let game = legacy.is_some_and(|(identity, game, _)| identity == name && game);
                    let registered_game = mode
                        .registered
                        .get(&name.to_ascii_lowercase())
                        .is_some_and(|(_, game)| *game);
                    let category = if game || registered_game {
                        AppAudioGroup::Game
                    } else {
                        self.prefs.classify(name).0
                    };
                    let source = valid_app_name(name).then(|| format!("app:{name}"));
                    (mode.separate.category_track(category), source)
                }
                _ => return None,
            };
            let position = buses.iter().position(|&planned| planned == bus)?;
            inputs[position].push(index);
            layout.streams[position].sources.extend(source);
        }
        if mode.mic != seen_mic {
            return None;
        }
        Some((layout, inputs))
    }

    /// H5 for replay saves: the engine's terminal inventory must describe the probed clip (stream count, one
    /// entry per audio stream at its index, packet spans within the file plus 250 ms). Runs on the probe the
    /// layout worker performs anyway, so it adds no extra file read to the save.
    pub fn verify_inventory(&self, info: &shadowless_media::ClipInfo) -> Result<(), &'static str> {
        let Some(inventory) = &self.inventory else { return Ok(()) };
        let audio: Vec<u32> = info.streams.iter().filter(|stream| stream.kind == StreamKind::Audio).map(|stream| stream.index).collect();
        let limit = info.duration.as_micros().saturating_add(250_000);
        let indexed: BTreeSet<_> = inventory.stems.iter().map(|stem| stem.index).collect();
        if inventory.streams as usize != info.streams.len()
            || inventory.stems.len() != audio.len()
            || indexed.len() != audio.len()
            || inventory.stems.iter().any(|stem| !audio.contains(&stem.index) || stem.packets == 0 || u128::from(stem.duration_us) > limit)
        {
            return Err(INVENTORY_MISMATCH);
        }
        Ok(())
    }

    pub fn build(&self, info: &shadowless_media::ClipInfo) -> Option<AudioLayout> {
        let tracks = info.streams.iter().filter(|stream| stream.kind == StreamKind::Audio)
            .map(|stream| (stream.index, stream.recorded_title())).collect::<Vec<_>>();
        if let Some(stems) = &self.manifest {
            let base = info.streams.len().checked_sub(stems.len())?;
            for (stem, stream) in stems.iter().zip(&info.streams[base..]) {
                if stream.kind != StreamKind::Audio || stream.index != stem.stream_index {
                    return None;
                }
            }
        }
        self.build_from_tracks(&tracks)
    }

    fn build_from_tracks(&self, tracks: &[(u32, Option<&str>)]) -> Option<AudioLayout> {
        if let Some(modes) = &self.modes {
            match modes.mode {
                AudioMode::Groups | AudioMode::Single => return self.build_fixed_tracks(tracks, modes),
                _ => {}
            }
        }
        let individual = self.modes.as_ref().filter(|modes| modes.mode == AudioMode::Individual);
        let base_titles: Vec<_> = self.base_titles.iter().filter(|title| {
            self.manifest.as_ref().is_none_or(|stems| !stems.iter().any(|stem| &stem.title == *title))
        }).collect();
        let base = if let Some(stems) = &self.manifest {
            let base = tracks.len().checked_sub(stems.len())?;
            if base != base_titles.len() { return None; }
            base
        } else if individual.is_some() {
            if tracks.len() < base_titles.len() { return None; }
            base_titles.len()
        } else if self.dynamic {
            0
        } else {
            if tracks.len() != self.base_titles.len() { return None; }
            tracks.len()
        };
        let mut streams = Vec::new();
        let mut has_remainder = false;
        for (index, &(absolute, actual)) in tracks.iter().enumerate() {
            let expected = if index < base {
                Some(base_titles.get(index)?.as_str())
            } else if let Some(stem) = self.manifest.as_ref().and_then(|stems| stems.get(index - base)) {
                if absolute != stem.stream_index { return None; }
                Some(stem.title.as_str())
            } else if individual.is_some() {
                self.inventory.as_ref().and_then(|inventory| inventory.stems.iter()
                    .find(|stem| stem.index == absolute).map(|stem| stem.title.as_str()))
            } else {
                None
            };
            let title = match (expected, actual) {
                (Some(expected), Some(actual)) if expected != actual => return None,
                (Some(expected), _) => expected,
                (None, Some(actual)) => actual,
                (None, None) => return None,
            };
            let app_slot = index >= base && self.manifest.as_ref().is_none_or(|stems| {
                stems.get(index - base).is_some_and(|stem| stem.app.is_some())
            });
            let (group, sources) = match title {
                _ if individual.is_some() && app_slot => self.individual_source(individual?, index, absolute, title)?,
                "Microphone" => ("mic", vec!["mic".into()]),
                "PC" if !self.dynamic => ("pc", vec!["system".into()]),
                "PC (other)" if self.dynamic || individual.is_some() => {
                    has_remainder = true;
                    ("pc-other", vec!["system".into(), "unknown mixed sources".into()])
                }
                _ if self.dynamic => {
                    let (app, game, included) = app_title(title)?;
                    let (group, _) = self.prefs.classify(app);
                    // The file wins over the desired game flag if the engine
                    // had not applied a live change when the clip was saved.
                    let group = if game {
                        AppAudioGroup::Game
                    } else if group == AppAudioGroup::Game {
                        AppAudioGroup::Pc
                    } else {
                        group
                    };
                    // v1 derives the stream title from the source key. Use a
                    // dedicated namespace so an actual app named like an off
                    // title cannot collide with the disabled stem.
                    let source = if included { format!("app:{app}") } else { format!("off:{title}") };
                    (group.id(), vec![source])
                }
                _ => return None,
            };
            streams.push(LayoutStream {
                audio_index: index as u32,
                group_id: group.into(),
                sources,
            });
        }
        // Keep legacy source labels for ordinary clips. Only use the separate
        // namespace if an actual application has the same name as the off title.
        let enabled: BTreeSet<_> = streams.iter().flat_map(|stream| &stream.sources)
            .filter(|source| source.starts_with("app:"))
            .map(|source| source.to_ascii_lowercase()).collect();
        for source in streams.iter_mut().flat_map(|stream| &mut stream.sources) {
            if let Some(title) = source.strip_prefix("off:") {
                let legacy = format!("app:{title}");
                if !enabled.contains(&legacy.to_ascii_lowercase()) {
                    *source = legacy;
                }
            }
        }
        let extra_group = has_remainder.then(|| LayoutGroup {
            id: "pc-other".into(),
            name: "PC (other)".into(),
            individual: false,
        });
        let groups = GroupSet::defaults()
            .groups
            .into_iter()
            .filter_map(|group| {
                let members = streams
                    .iter()
                    .filter(|stream| stream.group_id == group.id)
                    .collect::<Vec<_>>();
                (!members.is_empty()).then(|| LayoutGroup {
                    individual: members.iter().all(|stream| stream.sources.len() == 1),
                    name: group.name,
                    id: group.id,
                })
            })
            .chain(extra_group)
            .collect();
        let layout = AudioLayout {
            version: 1,
            groups,
            streams,
        };
        (AudioLayout::from_tag(&layout.to_tag()).as_ref() == Some(&layout)).then_some(layout)
    }

    fn individual_source(
        &self, mode: &ModeLayout, index: usize, absolute: u32, title: &str,
    ) -> Option<(&'static str, Vec<String>)> {
        // An exact-name title needs evidence of an application assignment. Legacy prefixed titles carry that
        // evidence themselves. The fixed PC and mic tracks are handled before looking at any app titles.
        if !mode.system { return None; }
        let identity = self.manifest.as_ref().and_then(|stems| stems.iter()
            .find(|stem| stem.stream_index == absolute).and_then(|stem| stem.app.as_deref()))
            .or_else(|| mode.assigned_apps.get(&index).map(String::as_str))
            .or_else(|| mode.registered.get(&title.to_ascii_lowercase()).map(|(name, _)| name.as_str()));
        if let Some(identity) = identity.filter(|_| valid_app_name(title)) {
            if app_title(title).is_none_or(|(legacy, _, _)| legacy != identity) {
                return Some((self.prefs.classify(identity).0.id(), vec![format!("app:{title}")]));
            }
        }
        let (app, game, included) = app_title(title)?;
        let group = if game { AppAudioGroup::Game } else { self.prefs.classify(app).0 };
        Some((group.id(), vec![if included { format!("app:{app}") } else { format!("off:{title}") }]))
    }

    fn build_fixed_tracks(&self, tracks: &[(u32, Option<&str>)], mode: &ModeLayout) -> Option<AudioLayout> {
        if tracks.len() != self.base_titles.len() { return None; }
        let mut layout = AudioLayout {
            version: if mode.mode == AudioMode::Groups { AudioLayout::RECORDING_CATEGORIES_VERSION } else { 1 },
            groups: Vec::new(), streams: Vec::new(),
        };
        for (index, ((absolute, actual), title)) in tracks.iter().zip(&self.base_titles).enumerate() {
            let reported = self.inventory.as_ref().and_then(|inventory| inventory.stems.iter()
                .find(|stem| stem.index == *absolute));
            if actual.is_some_and(|actual| actual != title) || reported.is_some_and(|stem| stem.title != *title) {
                return None;
            }
            let bus = match title.as_str() {
                "Mixed audio" if mode.mode == AudioMode::Single => PlannedTrack::Mixed,
                "PC" => PlannedTrack::Pc,
                "Game" => PlannedTrack::Game,
                "Chat" => PlannedTrack::Chat,
                "Music" => PlannedTrack::Music,
                "Microphone" => PlannedTrack::Microphone,
                _ => return None,
            };
            let mut sources = Vec::new();
            if mode.system && matches!(bus, PlannedTrack::Pc | PlannedTrack::Mixed) {
                sources.push("system".into());
            }
            if mode.mic && (matches!(bus, PlannedTrack::Microphone | PlannedTrack::Mixed)
                || bus == PlannedTrack::Pc && !mode.separate.mic)
            {
                sources.push("mic".into());
            }
            if mode.system && !matches!(bus, PlannedTrack::Mixed | PlannedTrack::Microphone) {
                sources.extend(mode.registered.values().filter_map(|(app, game)| {
                    let classified = if *game { AppAudioGroup::Game } else { self.prefs.classify(app).0 };
                    (mode.separate.category_track(classified) == bus).then(|| format!("app:{app}"))
                }));
            }
            let group = if mode.mode == AudioMode::Groups {
                LayoutGroup::recording_category(title)?
            } else {
                if sources.is_empty() { sources.push("unknown mixed sources".into()); }
                LayoutGroup { id: "mixed".into(), name: title.clone(), individual: false }
            };
            layout.streams.push(LayoutStream { audio_index: index as u32, group_id: group.id.clone(), sources });
            layout.groups.push(group);
        }
        (AudioLayout::from_tag(&layout.to_tag()).as_ref() == Some(&layout)).then_some(layout)
    }
}

fn valid_app_name(name: &str) -> bool {
    !name.trim().is_empty() && !name.chars().any(char::is_control)
}

fn app_title(title: &str) -> Option<(&str, bool, bool)> {
    let (prefix, name) = title.split_once(": ")?;
    if !valid_app_name(name) {
        return None;
    }
    match prefix {
        "App" => Some((name, false, true)),
        "App (off)" => Some((name, false, false)),
        "Game" => Some((name, true, true)),
        "Game (off)" => Some((name, true, false)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode_metadata(mode: AudioMode, separate: Separation) -> RecordedAudio {
        let mut config = contracts::AudioConfig { system_enabled: Some(true), mic_enabled: Some(true), ..Default::default() };
        config.set_mode_layout(mode, separate);
        RecordedAudio::new(&EffectiveAudio { config, fallback: vec![], skipped_apps: vec![] }, SystemTime::now()).unwrap()
    }

    /// Exclusion is not separation: for every separation mask, excluded stems (recorder "(off)" titles, a user
    /// exclusion, the own player) land on no track, while merged categories still land on PC.
    #[test]
    fn linux_groups_leaves_excluded_stems_out_for_every_separation_mask() {
        for mask in 0..16 {
            let separate = Separation { game: mask & 1 != 0, chat: mask & 2 != 0, music: mask & 4 != 0, mic: mask & 8 != 0 };
            let mut audio = mode_metadata(AudioMode::Groups, separate);
            audio.prefs.choices.insert("Chromium".into(), contracts::AppAudioChoice { game: false, included: false });
            let observed = audio.for_clip(Path::new("clip.mkv")).unwrap();
            let (_, inputs) = observed.category_tracks(&[
                (1, Some("Microphone")),
                (2, Some("PC (other)")),
                (3, Some("App (off): Discord")),
                (4, Some("App: Chromium")),
                (5, Some("App: Shadowless player")),
                (6, Some("App: Spotify")),
            ]).unwrap();
            let mut kept: Vec<u32> = inputs.iter().flatten().copied().collect();
            kept.sort_unstable();
            assert_eq!(kept, [1, 2, 6], "mask {mask}");
            assert!(inputs[0].contains(&2), "PC (other) always lands on PC");
            assert_eq!(inputs[0].contains(&6), !separate.music, "merged Music goes to PC, never dropped");
        }
    }

    #[test]
    fn linux_groups_maps_each_stem_once_for_every_separation_mask() {
        use PlannedTrack::*;
        for mask in 0..16 {
            let separate = Separation {
                game: mask & 1 != 0,
                chat: mask & 2 != 0,
                music: mask & 4 != 0,
                mic: mask & 8 != 0,
            };
            let mut audio = mode_metadata(AudioMode::Groups, separate);
            // The registration identifies this Discord instance as the game.
            audio.event(DynamicAudioEvent::App {
                name: "Discord Game".into(),
                game: true,
            });
            audio.event(DynamicAudioEvent::App {
                name: "TeamSpeak".into(),
                game: false,
            });
            audio.prefs.selected_game = Some("The detected game".into());
            let observed = audio.for_clip(Path::new("clip.mkv")).unwrap();
            let (layout, inputs) = observed
                .category_tracks(&[
                    (1, Some("Microphone")),
                    (2, Some("PC (other)")),
                    (3, Some("App: Discord Game")),
                    (4, Some("TeamSpeak")),
                    (5, Some("App: Spotify")),
                    (6, Some("App: Unknown")),
                    (7, Some("App: The detected game")),
                    (8, Some("Game: Old title")),
                ])
                .unwrap();

            let mut expected = vec![(Pc, vec![2, 6])];
            for (enabled, bus, indexes) in [
                (separate.game, Game, &[3, 7, 8][..]),
                (separate.chat, Chat, &[4]),
                (separate.music, Music, &[5]),
                (separate.mic, Microphone, &[1]),
            ] {
                if enabled {
                    expected.push((bus, indexes.to_vec()));
                } else {
                    expected[0].1.extend_from_slice(indexes);
                }
            }
            assert_eq!(
                layout
                    .groups
                    .iter()
                    .map(|group| group.name.as_str())
                    .collect::<Vec<_>>(),
                expected
                    .iter()
                    .map(|(bus, _)| bus.title(AudioMode::Groups))
                    .collect::<Vec<_>>()
            );
            for (mut actual, (_, mut expected)) in inputs.into_iter().zip(expected) {
                actual.sort_unstable();
                expected.sort_unstable();
                assert_eq!(actual, expected, "mask {mask}");
            }
        }
    }

    #[test]
    fn linux_groups_with_desktop_off_uses_only_the_mic() {
        for (separated, title) in [(true, "Microphone"), (false, "PC")] {
            let mut audio = mode_metadata(
                AudioMode::Groups,
                Separation {
                    mic: separated,
                    ..Default::default()
                },
            );
            audio.system = false;
            let observed = audio.for_clip(Path::new("clip.mkv")).unwrap();
            let (layout, inputs) = observed
                .category_tracks(&[(1, Some("Microphone"))])
                .unwrap();
            assert_eq!(inputs, [vec![1]]);
            assert_eq!(layout.groups[0].name, title);
            assert_eq!(layout.streams[0].sources, ["mic"]);
            assert!(observed
                .category_tracks(&[(1, Some("Microphone")), (2, Some("App: Spotify"))])
                .is_none());
        }
    }

    #[test]
    fn groups_keep_empty_buses_and_only_attribute_observed_apps() {
        let separate = Separation { music: false, mic: false, ..Default::default() };
        let mut audio = mode_metadata(AudioMode::Groups, separate);
        let clip = Path::new("clip.mkv");
        let tracks = [(1, Some("PC")), (2, Some("Game")), (3, Some("Chat"))];
        let empty = audio.for_clip(clip).unwrap().build_from_tracks(&tracks).unwrap();
        assert!(empty.streams[1..].iter().all(|stream| stream.sources.is_empty()));
        assert_eq!(empty.streams[0].sources, ["system", "mic"]);
        for name in ["Discord", "TeamSpeak", "Spotify"] {
            audio.event(DynamicAudioEvent::App { name: name.into(), game: false });
        }
        let layout = audio.for_clip(clip).unwrap().build_from_tracks(&tracks).unwrap();
        assert_eq!(layout.groups.iter().map(|group| group.name.as_str()).collect::<Vec<_>>(), ["PC", "Game", "Chat"]);
        assert_eq!(layout.streams[0].sources, ["system", "mic", "app:Spotify"]);
        assert!(layout.streams[1].sources.is_empty());
        assert_eq!(layout.streams[2].sources, ["app:Discord", "app:TeamSpeak"]);
        assert!(audio.for_clip(clip).unwrap().build_from_tracks(&[(1, Some("PC (other)"))]).is_none());
    }

    #[test]
    fn individual_assigns_exact_and_legacy_titles_only_to_dedicated_app_slots() {
        let mut audio = mode_metadata(AudioMode::Individual, Separation::default());
        for name in ["Spotify", "Microphone"] {
            audio.event(DynamicAudioEvent::App { name: name.into(), game: false });
        }
        let observed = audio.for_clip(Path::new("clip.mkv")).unwrap();
        let tracks = [(1, Some("PC (other)")), (2, Some("Microphone")), (3, Some("Spotify")),
            (4, Some("Game: Old Game")), (5, Some("Microphone"))];
        let layout = observed.build_from_tracks(&tracks).unwrap();
        assert_eq!(layout.streams[0].sources, ["system", "unknown mixed sources"]);
        assert_eq!(layout.streams[1].sources, ["mic"]);
        assert_eq!(layout.streams[2].sources, ["app:Spotify"]);
        assert_eq!(layout.streams[3].sources, ["app:Old Game"]);
        assert_eq!(layout.streams[4].sources, ["app:Microphone"]);
        assert_eq!(layout.streams[2].group_id, "music");
        let mut unknown = tracks;
        unknown[2].1 = Some("A title without an app assignment");
        assert!(observed.build_from_tracks(&unknown).is_none());
    }

    /// GSR writes the microphone before "PC (other)"; the effective track names say so and Individual clips match.
    #[test]
    fn individual_follows_the_recorders_base_track_order() {
        let mut config = contracts::AudioConfig { system_enabled: Some(true), mic_enabled: Some(true), ..Default::default() };
        config.set_mode_layout(AudioMode::Individual, Separation::default());
        config.track_names = vec![(std::num::NonZeroU8::new(1).unwrap(), "Microphone".into()), (std::num::NonZeroU8::new(2).unwrap(), "PC (other)".into())];
        let mut audio = RecordedAudio::new(&EffectiveAudio { config, fallback: vec![], skipped_apps: vec![] }, SystemTime::now()).unwrap();
        audio.event(DynamicAudioEvent::App { name: "spotify".into(), game: false });
        let observed = audio.for_clip(Path::new("clip.mkv")).unwrap();
        let layout = observed.build_from_tracks(&[(1, Some("Microphone")), (2, Some("PC (other)")), (3, Some("App: spotify"))]).unwrap();
        assert_eq!(layout.streams[0].sources, ["mic"]);
        assert_eq!(layout.streams[1].sources, ["system", "unknown mixed sources"]);
        assert_eq!(layout.streams[2].sources, ["app:spotify"]);
    }

    #[test]
    fn layout_matches_manifest_order_and_embeds_shared_remainder() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("clip.mkv");
        fs::write(&base, []).unwrap();
        let manifest = dir.path().join("manifest.json");
        fs::write(
            &manifest,
            json!({
                "version": 1, "base": base, "origin_us": 0, "stems": [
                    {"index": 9, "stream_index": 4, "kind": "app", "name": "App: Browser", "app": "Browser"},
                    {"index": 6, "stream_index": 3, "kind": "app", "name": "App (off): Discord", "app": "Discord"}
                ]
            })
            .to_string(),
        )
        .unwrap();
        let (parsed_path, stems) = read_manifest(&manifest).unwrap();
        assert_eq!(parsed_path, base.canonicalize().unwrap());
        assert_eq!(stems.iter().map(|stem| stem.stream_index).collect::<Vec<_>>(), [3, 4]);
        let observed = ObservedLayout {
            dynamic: true,
            modes: None,
            base_titles: vec!["Microphone".into(), "PC (other)".into()],
            prefs: AppAudioPreferences::default(),
            manifest: Some(stems),
            inventory: None,
        };
        let tracks = [
            (1, Some("Microphone")),
            (2, Some("PC (other)")),
            (3, Some("App (off): Discord")),
            (4, Some("App: Browser")),
        ];
        let layout = observed.build_from_tracks(&tracks).unwrap();
        assert_eq!(
            layout
                .streams
                .iter()
                .map(|stream| stream.group_id.as_str())
                .collect::<Vec<_>>(),
            ["mic", "pc-other", "chat", "pc"]
        );
        assert_eq!(layout.streams[1].sources, ["system", "unknown mixed sources"]);
        assert_eq!(layout.streams[2].sources, ["app:App (off): Discord"]);
        assert_eq!(AudioLayout::from_tag(&layout.to_tag()).as_ref(), Some(&layout));
        let mut wrong = tracks;
        wrong[2].0 = 2;
        assert!(observed.build_from_tracks(&wrong).is_none());
        wrong = tracks;
        wrong[2].1 = Some("App: Discord");
        assert!(observed.build_from_tracks(&wrong).is_none());
        wrong[2] = (3, None);
        assert_eq!(observed.build_from_tracks(&wrong).unwrap(), layout);
    }

    #[test]
    fn disabled_stem_cannot_collide_with_an_app_named_like_the_off_title() {
        let observed = ObservedLayout {
            dynamic: true, modes: None, base_titles: vec![], prefs: AppAudioPreferences::default(), manifest: None, inventory: None,
        };
        let layout = observed.build_from_tracks(&[
            (1, Some("PC (other)")),
            (2, Some("App (off): Browser")),
            (3, Some("App: App (off): Browser")),
        ]).unwrap();
        assert_eq!(layout.streams[1].sources, ["off:App (off): Browser"]);
        assert_eq!(layout.streams[2].sources, ["app:App (off): Browser"]);
    }

    #[test]
    fn static_layout_uses_fixed_slots_if_stock_mp4_loses_titles() {
        let observed = ObservedLayout {
            dynamic: false,
            modes: None,
            base_titles: vec!["Microphone".into(), "PC".into()],
            prefs: AppAudioPreferences::default(),
            manifest: None,
            inventory: None,
        };
        let layout = observed.build_from_tracks(&[(1, None), (2, Some("PC"))]).unwrap();
        assert_eq!(layout.streams[0].sources, ["mic"]);
        assert_eq!(layout.streams[1].sources, ["system"]);
        assert!(observed.build_from_tracks(&[(1, Some("PC"))]).is_none());
        assert!(observed
            .build_from_tracks(&[(1, Some("PC")), (2, Some("Microphone"))])
            .is_none());
    }

    #[test]
    fn replay_inventory_is_checked_against_the_probed_clip() {
        use contracts::{AudioConfig, DynamicAudioEvent, EffectiveAudio, TerminalInventory, TerminalKind, TerminalStem};
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("Replay.mkv");
        let made = std::process::Command::new("ffmpeg").args(["-nostdin", "-v", "error",
            "-f", "lavfi", "-i", "color=size=64x64:rate=10:duration=1", "-f", "lavfi", "-i", "sine=duration=1",
            "-map", "0", "-map", "1", "-c:v", "ffv1", "-c:a", "pcm_s16le"]).arg(&clip).status();
        if !made.is_ok_and(|status| status.success()) {
            eprintln!("skipped: ffmpeg unavailable");
            return;
        }
        let clip = clip.canonicalize().unwrap();
        let info = shadowless_media::MediaService::new(dir.path(), Default::default()).unwrap()
            .probe(&clip, &shadowless_media::CancellationToken::new()).unwrap();
        let good = TerminalInventory {
            kind: TerminalKind::Replay, path: Some(clip.clone()), streams: 2, success: true, reason: None,
            stems: vec![TerminalStem { index: 1, title: "PC (other)".into(), spool: None, packets: 10, duration_us: 1_000_000, status: "included".into() }],
            omitted: vec![], additional_omissions: 0,
        };
        let effective = EffectiveAudio {
            config: AudioConfig { routing: AudioRouting::Dynamic, ..Default::default() }, fallback: vec![], skipped_apps: vec![],
        };
        let check = |inventory: TerminalInventory| {
            let mut audio = RecordedAudio::new(&effective, SystemTime::now()).unwrap();
            audio.event(DynamicAudioEvent::Terminal(Box::new(inventory)));
            audio.for_clip(&clip).unwrap().verify_inventory(&info)
        };
        assert_eq!(check(good.clone()), Ok(()));
        let mut extra = good.clone();
        extra.streams = 3;
        extra.stems.push(TerminalStem { index: 2, ..good.stems[0].clone() });
        assert!(check(extra).is_err());
        let mut misplaced = good.clone();
        misplaced.stems[0].index = 0;
        assert!(check(misplaced).is_err());
        let mut too_long = good.clone();
        too_long.stems[0].duration_us = 60_000_000;
        assert!(check(too_long).is_err());
        // An inventory for a different clip is not attached (the adapter already required one for this clip).
        let mut other = good;
        other.path = Some(dir.path().join("Other.mkv"));
        other.streams = 9;
        assert_eq!(check(other), Ok(()));
    }

    #[test]
    fn replay_route_warning_emits_degraded_notice_and_keeps_exclusion_safety() {
        use contracts::{
            AppAudioChoice, AudioConfig, DynamicAudioEvent, EffectiveAudio, TerminalInventory,
            TerminalKind, TerminalStem,
        };
        let clip = PathBuf::from("/tmp/Replay-route-warn.mkv");
        let mut prefs = AppAudioPreferences::default();
        prefs.choices.insert(
            "secret".into(),
            AppAudioChoice { included: false, game: false },
        );
        let effective = EffectiveAudio {
            config: AudioConfig {
                routing: AudioRouting::Dynamic,
                mode: AudioMode::Groups,
                separate: Separation::default(),
                system_enabled: Some(true),
                mic_enabled: Some(false),
                apps: prefs,
                ..Default::default()
            },
            fallback: vec![],
            skipped_apps: vec![],
        };
        let mut audio = RecordedAudio::new(&effective, SystemTime::now()).unwrap();
        let inventory = TerminalInventory {
            kind: TerminalKind::Replay,
            path: Some(clip.clone()),
            streams: 4,
            success: true,
            reason: None,
            stems: vec![
                TerminalStem { index: 1, title: "PC (other)".into(), spool: None, packets: 40, duration_us: 1_000_000, status: "included".into() },
                TerminalStem { index: 2, title: "App: Zen".into(), spool: None, packets: 40, duration_us: 1_000_000, status: "included".into() },
                TerminalStem { index: 3, title: "App (off): Secret".into(), spool: None, packets: 40, duration_us: 1_000_000, status: "included".into() },
            ],
            omitted: vec![
                ("Zen".into(), "route-unavailable".into()),
                ("Secret".into(), "route-unavailable".into()),
            ],
            additional_omissions: 0,
        };
        assert!(inventory.confirms(TerminalKind::Replay, &clip, 4).is_ok());
        let event = audio
            .event(DynamicAudioEvent::Terminal(Box::new(inventory)))
            .expect("route-unavailable warning must emit an audio-degraded event");
        let payload: Value = serde_json::from_str(event.strip_prefix("event audio-degraded ").unwrap()).unwrap();
        assert_eq!(payload["reason"], "ReplayAudioRouteUnavailable");
        assert_eq!(payload["sources"][0]["name"], "Zen");
        assert_eq!(payload["sources"][0]["reason"], "route-unavailable");
        assert_eq!(audio.details.snapshot()["recent"][0]["detail"]["reason"], "ReplayAudioRouteUnavailable");

        let observed = audio.for_clip(&clip).expect("inventory attached for clip");
        let (layout, inputs) = observed
            .category_tracks(&[
                (1, Some("PC (other)")),
                (2, Some("App: Zen")),
                (3, Some("App (off): Secret")),
            ])
            .expect("category tracks build cleanly with route warnings");
        // Hard rules: excluded app ("Secret") is never routed into any bus; "Zen" appears in PC once (no duplication).
        let all_sources: Vec<&str> = layout
            .streams
            .iter()
            .flat_map(|s| s.sources.iter().map(String::as_str))
            .collect();
        assert!(!all_sources.iter().any(|s| s.eq_ignore_ascii_case("app:secret")));
        assert_eq!(all_sources.iter().filter(|s| **s == "app:Zen").count(), 1);
        assert!(inputs.iter().all(|bus| !bus.contains(&3)));
    }
}
