//! The 0.4.0 audio recording mode: the single source of truth for how a capture lays out its audio tracks.
//! Settings store `audio_mode` and `audio_separate`. Everything else (plan, routing, titles) is derived from them.
//! See docs/release/AUDIO_MODES_040.md "Decisions".

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AudioMode {
    /// Everything enabled in one mixed track.
    Single,
    /// Desktop/application audio on one track, the microphone on its own.
    #[default]
    Dual,
    /// Automatic categories (Game, Chat, Music, Microphone) on their own tracks, everything else in PC.
    Groups,
    /// One track per application, plus PC (other) and the microphone.
    Individual,
}

impl AudioMode {
    pub const ALL: [Self; 4] = [Self::Single, Self::Dual, Self::Groups, Self::Individual];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Dual => "dual",
            Self::Groups => "groups",
            Self::Individual => "individual",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.as_str() == value)
    }
}

/// Groups mode: which categories get their own track. A category without one is MERGED into PC, never muted.
/// PC has no switch: it always exists and receives everything that is not separated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Separation {
    pub game: bool,
    pub chat: bool,
    pub music: bool,
    pub mic: bool,
}

impl Default for Separation {
    fn default() -> Self {
        Self { game: true, chat: true, music: true, mic: true }
    }
}

impl Separation {
    /// Output bus for an application already classified for Groups mode.
    pub fn category_track(self, group: crate::AppAudioGroup) -> PlannedTrack {
        match group {
            crate::AppAudioGroup::Game if self.game => PlannedTrack::Game,
            crate::AppAudioGroup::Chat if self.chat => PlannedTrack::Chat,
            crate::AppAudioGroup::Music if self.music => PlannedTrack::Music,
            _ => PlannedTrack::Pc,
        }
    }

    /// Wire form: comma-separated subset of `game,chat,music,mic` in that order; `-` when nothing is separated.
    pub fn format(self) -> String {
        let ids: Vec<&str> = [("game", self.game), ("chat", self.chat), ("music", self.music), ("mic", self.mic)]
            .into_iter().filter(|(_, on)| *on).map(|(id, _)| id).collect();
        if ids.is_empty() { "-".into() } else { ids.join(",") }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let mut set = Self { game: false, chat: false, music: false, mic: false };
        if value == "-" {
            return Some(set);
        }
        for id in value.split(',') {
            let slot = match id {
                "game" => &mut set.game,
                "chat" => &mut set.chat,
                "music" => &mut set.music,
                "mic" => &mut set.mic,
                _ => return None,
            };
            if std::mem::replace(slot, true) {
                return None;
            }
        }
        Some(set)
    }
}

/// What a planned output track carries. Applications are only known at capture time (Individual).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlannedTrack {
    /// Single mode: every enabled source.
    Mixed,
    /// Desktop audio not captured by another track (all of it in Dual). In Groups it also carries merged categories.
    Pc,
    Game,
    Chat,
    Music,
    Microphone,
}

impl PlannedTrack {
    /// Title written into the clip and shown in Settings, the player and the editor.
    pub fn title(self, mode: AudioMode) -> &'static str {
        match self {
            Self::Mixed => "Mixed audio",
            Self::Pc if mode == AudioMode::Individual => "PC (other)",
            Self::Pc => "PC",
            Self::Game => "Game",
            Self::Chat => "Chat",
            Self::Music => "Music",
            Self::Microphone => "Microphone",
        }
    }
}

/// The fixed tracks a mode produces, in clip order (PC first). Individual adds one track per application at
/// capture time after these. `system` = desktop/application audio enabled, `mic` = microphone enabled.
/// With desktop audio off no application audio is recorded in any mode.
pub fn planned_tracks(mode: AudioMode, separate: Separation, system: bool, mic: bool) -> Vec<PlannedTrack> {
    let mut tracks = Vec::new();
    match mode {
        AudioMode::Single => {
            if system || mic {
                tracks.push(PlannedTrack::Mixed);
            }
        }
        AudioMode::Dual | AudioMode::Individual => {
            if system {
                tracks.push(PlannedTrack::Pc);
            }
            if mic {
                tracks.push(PlannedTrack::Microphone);
            }
        }
        AudioMode::Groups => {
            let mic_merged = mic && !separate.mic;
            if system || mic_merged {
                tracks.push(PlannedTrack::Pc);
            }
            if system {
                for (on, track) in [(separate.game, PlannedTrack::Game), (separate.chat, PlannedTrack::Chat),
                    (separate.music, PlannedTrack::Music)] {
                    if on {
                        tracks.push(track);
                    }
                }
            }
            if mic && separate.mic {
                tracks.push(PlannedTrack::Microphone);
            }
        }
    }
    tracks
}

#[cfg(test)]
mod tests {
    use super::*;
    use PlannedTrack::*;

    #[test]
    fn modes_and_separation_round_trip_and_reject_junk() {
        for mode in AudioMode::ALL {
            assert_eq!(AudioMode::parse(mode.as_str()), Some(mode));
        }
        assert_eq!(AudioMode::parse("auto"), None);
        let all = Separation::default();
        assert_eq!(all.format(), "game,chat,music,mic");
        assert_eq!(Separation::parse("game,chat,music,mic"), Some(all));
        let none = Separation::parse("-").unwrap();
        assert_eq!(none.format(), "-");
        assert_eq!(Separation::parse("chat,game"), Some(Separation { game: true, chat: true, music: false, mic: false }));
        for bad in ["", "pc", "game,game", "game,", "Game"] {
            assert_eq!(Separation::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn planned_tracks_follow_the_owner_examples() {
        let all = Separation::default();
        assert_eq!(planned_tracks(AudioMode::Groups, all, true, true), [Pc, Game, Chat, Music, Microphone]);
        let no_music = Separation { music: false, ..all };
        assert_eq!(planned_tracks(AudioMode::Groups, no_music, true, true), [Pc, Game, Chat, Microphone]);
        let music_only = Separation { game: false, chat: false, ..all };
        assert_eq!(planned_tracks(AudioMode::Groups, music_only, true, true), [Pc, Music, Microphone]);
        // A merged microphone feeds PC once and takes no track of its own.
        let mic_merged = Separation { mic: false, ..all };
        assert_eq!(planned_tracks(AudioMode::Groups, mic_merged, false, true), [Pc]);
        assert_eq!(planned_tracks(AudioMode::Groups, all, false, true), [Microphone]);
        assert_eq!(planned_tracks(AudioMode::Groups, all, true, false), [Pc, Game, Chat, Music]);
        assert_eq!(planned_tracks(AudioMode::Single, all, true, true), [Mixed]);
        assert_eq!(planned_tracks(AudioMode::Single, all, false, false), []);
        assert_eq!(planned_tracks(AudioMode::Dual, all, true, true), [Pc, Microphone]);
        assert_eq!(planned_tracks(AudioMode::Individual, all, true, false), [Pc]);
        assert_eq!(Pc.title(AudioMode::Individual), "PC (other)");
        assert_eq!(Pc.title(AudioMode::Groups), "PC");
    }
}
