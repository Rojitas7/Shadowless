//! Playback-only audio state. Track ordinals identify settings, while libmpv IDs route the current load.
use std::collections::HashMap;

use shadowless_client::AudioLayout;

use crate::editor_audio::FIXED;

#[derive(Clone)]
pub(crate) struct Track {
    pub id: i64,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Target {
    Group(String),
    Track(usize),
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Expand,
    Mute,
    Solo,
    Gain(i32),
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Level {
    pub mute: bool,
    pub solo: bool,
    pub gain: i32,
    pub open: bool,
}

#[derive(Clone, Default)]
pub(crate) struct MixPrefs(HashMap<Target, (Level, bool)>);

struct Group {
    id: String,
    name: String,
    tracks: Vec<usize>,
}

pub(crate) struct Row {
    pub target: Target,
    pub label: String,
    pub ordinal: Option<usize>,
    pub enabled: bool,
    pub level: Level,
}

pub(crate) struct Mixer {
    tracks: Vec<Track>,
    groups: Vec<Group>,
    parent: Vec<Option<usize>>,
    all_audio: bool,
    pub prefs: MixPrefs,
}

impl Mixer {
    pub fn grouped(&self) -> bool {
        !self.groups.is_empty()
    }

    pub fn new(mut tracks: Vec<Track>, layout: Option<&AudioLayout>, prefs: MixPrefs) -> Self {
        let mut parent = vec![None; tracks.len()];
        let mut groups = Vec::new();
        if let Some(layout) = layout.filter(|l| {
            l.streams.len() == tracks.len()
                && l.streams.iter().enumerate().all(|(i, s)| {
                    s.audio_index as usize == i && l.groups.iter().any(|g| g.id == s.group_id)
                })
        }) {
            for (track, stream) in tracks.iter_mut().zip(&layout.streams) {
                if track.title.is_empty() {
                    track.title = stream
                        .sources
                        .iter()
                        .map(|source| crate::editor_audio::source_label(source))
                        .collect::<Vec<_>>()
                        .join(" + ");
                }
            }
            let names = FIXED.iter().map(|&(id, name)| (id, name)).chain(
                layout
                    .groups
                    .iter()
                    .filter(|g| !FIXED.iter().any(|&(id, _)| g.id == id))
                    .map(|g| (g.id.as_str(), g.name.as_str())),
            );
            for (id, default_name) in names {
                let name = layout
                    .groups
                    .iter()
                    .find(|g| g.id == id)
                    .map_or(default_name, |g| &g.name);
                let members = layout
                    .streams
                    .iter()
                    .filter(|s| s.group_id == id)
                    .map(|s| s.audio_index as usize)
                    .collect::<Vec<_>>();
                for &i in &members {
                    parent[i] = Some(groups.len());
                }
                groups.push(Group {
                    id: id.into(),
                    name: name.into(),
                    tracks: members,
                });
            }
        }
        let all_audio = tracks.iter().any(|t| is_all_audio(&t.title));
        Self {
            tracks,
            groups,
            parent,
            all_audio,
            prefs,
        }
    }

    fn level(&self, target: &Target) -> Level {
        let (mut level, mute_edited) = self.prefs.0.get(target).copied().unwrap_or_default();
        if let Target::Track(i) = target {
            let title = &self.tracks[*i].title;
            if !mute_edited {
                level.mute = excluded_by_title(title) || (self.all_audio && is_app(title));
            }
        }
        level
    }

    pub fn edit(&mut self, target: &Target, action: Action) {
        let mut level = self.level(target);
        let mut mute_edited = self.prefs.0.get(target).is_some_and(|(_, edited)| *edited);
        match action {
            Action::Expand => level.open = !level.open,
            Action::Mute => {
                level.mute = !level.mute;
                mute_edited = true;
            }
            Action::Solo => level.solo = !level.solo,
            Action::Gain(delta) => level.gain = (level.gain + delta).clamp(-300, 120),
        }
        self.prefs.0.insert(target.clone(), (level, mute_edited));
    }

    pub fn rows(&self) -> Vec<Row> {
        let track_row = |i: usize| {
            let target = Target::Track(i);
            Row {
                level: self.level(&target),
                target,
                label: self.tracks[i].title.clone(),
                ordinal: Some(i),
                enabled: true,
            }
        };
        if self.groups.is_empty() {
            return (0..self.tracks.len()).map(track_row).collect();
        }
        let mut rows = Vec::new();
        for group in &self.groups {
            let target = Target::Group(group.id.clone());
            let level = self.level(&target);
            rows.push(Row {
                target,
                level,
                label: group.name.clone(),
                ordinal: None,
                enabled: !group.tracks.is_empty(),
            });
            if level.open {
                rows.extend(group.tracks.iter().copied().map(track_row));
            }
        }
        rows
    }

    fn audible_tracks(&self) -> impl Iterator<Item = (&Track, i32)> {
        let parent_levels = self
            .groups
            .iter()
            .map(|g| self.level(&Target::Group(g.id.clone())))
            .collect::<Vec<_>>();
        let track_levels = (0..self.tracks.len())
            .map(|i| self.level(&Target::Track(i)))
            .collect::<Vec<_>>();
        let has_solo = track_levels.iter().any(|l| l.solo)
            || self
                .groups
                .iter()
                .zip(&parent_levels)
                .any(|(g, l)| !g.tracks.is_empty() && l.solo);
        self.tracks
            .iter()
            .zip(track_levels)
            .zip(&self.parent)
            .filter_map(move |((t, child), parent)| {
                let group = parent.map_or(Level::default(), |i| parent_levels[i]);
                (!group.mute && !child.mute && (!has_solo || child.solo || group.solo))
                    .then_some((t, group.gain + child.gain))
            })
    }

    pub fn audible(&self) -> Vec<(i64, i32)> {
        self.audible_tracks()
            .map(|(t, gain)| (t.id, gain))
            .collect()
    }

    pub fn overlapping(&self) -> bool {
        let (all, app) = self
            .audible_tracks()
            .fold((false, false), |(all, app), (t, _)| {
                (all || is_all_audio(&t.title), app || is_app(&t.title))
            });
        all && app
    }
}

fn excluded_by_title(title: &str) -> bool {
    let title = title.trim().to_ascii_lowercase();
    title.starts_with("app (off):")
        || title.starts_with("game (off):")
        || (title.ends_with(" (off)") && (title.starts_with("app:") || title.starts_with("game:")))
}

fn is_all_audio(title: &str) -> bool {
    title.to_ascii_lowercase().contains("(all audio)")
}

fn is_app(title: &str) -> bool {
    title.to_ascii_lowercase().contains("(app)")
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Route {
    Silent,
    Direct(i64),
    Graph { graph: String, fallback: i64 },
}

impl Route {
    pub fn from_tracks(tracks: &[(i64, i32)]) -> Self {
        match tracks {
            [] => Self::Silent,
            &[(id, 0)] => Self::Direct(id),
            &[(id, gain)] => Self::Graph {
                graph: format!("[aid{id}]volume={:.1}dB[ao]", gain as f64 / 10.0),
                fallback: id,
            },
            _ => {
                let mut graph = String::new();
                for (i, (id, gain)) in tracks.iter().enumerate() {
                    graph.push_str(&format!(
                        "[aid{id}]aresample=async=1:first_pts=0,volume={:.1}dB[a{i}];",
                        *gain as f64 / 10.0
                    ));
                }
                for i in 0..tracks.len() {
                    graph.push_str(&format!("[a{i}]"));
                }
                graph.push_str(&format!(
                    "amix=inputs={}:normalize=0:dropout_transition=0,alimiter=limit=0.95:level=disabled[ao]",
                    tracks.len()
                ));
                Self::Graph {
                    graph,
                    fallback: tracks[0].0,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mixer(titles: &[&str], tagged: bool) -> Mixer {
        let tracks = titles
            .iter()
            .enumerate()
            .map(|(i, title)| Track {
                id: 10 + i as i64,
                title: (*title).into(),
            })
            .collect::<Vec<_>>();
        let layout = tagged.then(|| {
            let titles = titles
                .iter()
                .map(|title| Some((*title).to_owned()))
                .collect::<Vec<_>>();
            crate::editor_audio::infer_layout(&titles).unwrap()
        });
        Mixer::new(tracks, layout.as_ref(), MixPrefs::default())
    }

    #[test]
    fn legacy_defaults_keep_overlap_out_and_honor_explicit_exclusions() {
        let m = mixer(
            &[
                "System (all audio)",
                "Browser (app)",
                "Game (off): Celeste",
                "App: Spotify (off)",
                "Microphone",
                "",
            ],
            false,
        );
        assert_eq!(m.audible(), [(10, 0), (14, 0), (15, 0)]);
        assert!(!m.overlapping());
        assert_eq!(m.rows().last().unwrap().ordinal, Some(5));
    }

    #[test]
    fn group_and_track_controls_compose_without_changing_individual_choices() {
        let mut m = mixer(&["Game: A", "Game: B", "Microphone"], true);
        assert_eq!(m.rows().len(), 5);
        let game = Target::Group("game".into());
        let a = Target::Track(0);
        m.edit(&game, Action::Expand);
        assert_eq!(m.rows()[1].target, a);
        m.edit(&game, Action::Gain(-30));
        m.edit(&a, Action::Gain(60));
        assert_eq!(m.audible(), [(10, 30), (11, -30), (12, 0)]);
        m.edit(&a, Action::Solo);
        assert_eq!(m.audible(), [(10, 30)]);
        m.edit(&game, Action::Mute);
        assert!(m.audible().is_empty());
        m.edit(&game, Action::Mute);
        m.edit(&a, Action::Solo);
        m.edit(&a, Action::Mute);
        m.edit(&game, Action::Solo);
        assert_eq!(m.audible(), [(11, -30)]);
    }

    #[test]
    fn remembered_settings_use_clip_ordinals_instead_of_mpv_ids() {
        let mut m = mixer(&["Game: A", ""], true);
        m.edit(&Target::Track(1), Action::Gain(-70));
        let tracks = vec![
            Track {
                id: 1,
                title: "Game: A".into(),
            },
            Track {
                id: 8,
                title: "".into(),
            },
        ];
        let reopened = Mixer::new(tracks, None, m.prefs);
        assert_eq!(reopened.audible(), [(1, 0), (8, -70)]);
    }

    #[test]
    fn a_late_probe_updates_defaults_unless_the_track_mute_was_edited() {
        let mut m = mixer(&["", "", ""], false);
        m.edit(&Target::Track(1), Action::Gain(-70));
        m.edit(&Target::Track(2), Action::Mute);
        m.edit(&Target::Track(2), Action::Mute);
        let tracks = vec![
            Track {
                id: 1,
                title: "System (all audio)".into(),
            },
            Track {
                id: 2,
                title: "App (off): Spotify".into(),
            },
            Track {
                id: 3,
                title: "Browser (app)".into(),
            },
        ];
        let m = Mixer::new(tracks, None, m.prefs);
        assert_eq!(m.audible(), [(1, 0), (3, 0)]);
        assert!(m.overlapping());
        assert_eq!(m.rows()[1].level.gain, -70);
    }

    #[test]
    fn tagged_shared_stream_has_one_control_and_a_partial_map_falls_back() {
        let records = "G:pc,PC,c;S:0,pc,system+app:Firefox";
        let layout = AudioLayout::from_tag(&format!("v1;{records};E:{}", records.len())).unwrap();
        let track = Track {
            id: 7,
            title: String::new(),
        };
        let mut m = Mixer::new(vec![track.clone()], Some(&layout), MixPrefs::default());
        m.edit(&Target::Group("pc".into()), Action::Expand);
        assert_eq!(m.rows().len(), 6);
        assert_eq!(m.rows()[5].label, "PC audio + Firefox");
        assert_eq!(m.audible(), [(7, 0)]);
        let fallback = Mixer::new(
            vec![
                track,
                Track {
                    id: 8,
                    title: String::new(),
                },
            ],
            Some(&layout),
            MixPrefs::default(),
        );
        assert!(!fallback.grouped());
        assert_eq!(fallback.audible(), [(7, 0), (8, 0)]);
    }

    #[test]
    fn graph_uses_exact_ids_and_signed_gain_and_has_simple_native_routes() {
        assert_eq!(Route::from_tracks(&[]), Route::Silent);
        assert_eq!(Route::from_tracks(&[(7, 0)]), Route::Direct(7));
        let Route::Graph { graph, fallback } = Route::from_tracks(&[(4, -15), (9, 25)]) else {
            panic!("expected graph");
        };
        assert_eq!(fallback, 4);
        assert!(graph.contains("[aid4]aresample=async=1:first_pts=0,volume=-1.5dB[a0]"));
        assert!(graph.contains("[aid9]aresample=async=1:first_pts=0,volume=2.5dB[a1]"));
        assert!(graph.ends_with("[a0][a1]amix=inputs=2:normalize=0:dropout_transition=0,alimiter=limit=0.95:level=disabled[ao]"));
        assert_eq!(
            Route::from_tracks(&[(7, 10)]),
            Route::Graph {
                graph: "[aid7]volume=1.0dB[ao]".into(),
                fallback: 7,
            }
        );
    }
}
