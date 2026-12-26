//! Settings -> Audio: what the saved recording mode will put in the clip, and any platform limit that applies.
//! Pure (no UI, no I/O). The track list itself comes from `contracts::planned_tracks`, the same function Core uses.
use shadowless_client::{planned_tracks, AudioMode, Separation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Tracks the recorder can write (Windows OBS: 6).
    pub max_tracks: u8,
    /// The recorder can capture applications separately right now.
    pub per_app: bool,
    pub windows: bool,
}

/// Separation for a category id, as the switches show it: game, chat, music, mic.
pub fn switches(separate: Separation) -> [bool; 4] {
    [separate.game, separate.chat, separate.music, separate.mic]
}

/// The saved separation with one category switched. Unknown ids leave it unchanged.
pub fn toggle(mut separate: Separation, id: &str, on: bool) -> Separation {
    match id {
        "game" => separate.game = on,
        "chat" => separate.chat = on,
        "music" => separate.music = on,
        "mic" => separate.mic = on,
        _ => {}
    }
    separate
}

/// ("Clip tracks (n): A · B", notice). The notice is empty unless a limit or fallback applies to this mode.
pub fn summary(mode: AudioMode, separate: Separation, system: bool, mic: bool, limits: Limits) -> (String, String) {
    let fixed = planned_tracks(mode, separate, system, mic);
    let mut titles: Vec<&str> = fixed.iter().map(|t| t.title(mode)).collect();
    let line = if titles.is_empty() {
        "No audio is recorded: system audio and the microphone are off.".to_owned()
    } else if mode == AudioMode::Individual && system {
        titles.push("one per application");
        format!("Clip tracks: {}", titles.join(" · "))
    } else {
        format!("Clip tracks ({}): {}", titles.len(), titles.join(" · "))
    };
    let apps_needed = system && matches!(mode, AudioMode::Groups | AudioMode::Individual);
    let notice = if apps_needed && !limits.per_app {
        let what = if limits.windows {
            "This PC cannot record applications separately (it needs Windows 11, or the capture component is missing)."
        } else {
            "The recorder cannot capture applications separately on this system."
        };
        let fallback = if mode == AudioMode::Groups {
            "Game, Chat and Music are recorded in PC until it can."
        } else {
            "Clips use PC and Microphone tracks until it can."
        };
        format!("{what} {fallback}")
    } else if mode == AudioMode::Individual && system && limits.windows {
        let apps = usize::from(limits.max_tracks).saturating_sub(fixed.len());
        format!("Windows records at most {} tracks: up to {apps} applications get their own track. Any further \
            application stays audible in PC (other).", limits.max_tracks)
    } else {
        String::new()
    };
    (line, notice)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINUX: Limits = Limits { max_tracks: 64, per_app: true, windows: false };
    const WIN11: Limits = Limits { max_tracks: 6, per_app: true, windows: true };
    const WIN10: Limits = Limits { max_tracks: 6, per_app: false, windows: true };

    #[test]
    fn summaries_name_the_tracks_the_clip_gets() {
        let all = Separation::default();
        assert_eq!(summary(AudioMode::Groups, all, true, true, LINUX),
            ("Clip tracks (5): PC · Game · Chat · Music · Microphone".into(), String::new()));
        let no_music = toggle(all, "music", false);
        assert_eq!(summary(AudioMode::Groups, no_music, true, true, LINUX).0, "Clip tracks (4): PC · Game · Chat · Microphone");
        assert_eq!(summary(AudioMode::Dual, all, true, false, LINUX).0, "Clip tracks (1): PC");
        assert_eq!(summary(AudioMode::Single, all, true, true, LINUX).0, "Clip tracks (1): Mixed audio");
        assert_eq!(summary(AudioMode::Individual, all, true, true, LINUX),
            ("Clip tracks: PC (other) · Microphone · one per application".into(), String::new()));
        assert!(summary(AudioMode::Single, all, false, false, LINUX).0.starts_with("No audio"));
    }

    #[test]
    fn windows_limits_and_fallbacks_are_stated_only_where_they_apply() {
        let all = Separation::default();
        assert!(summary(AudioMode::Individual, all, true, true, WIN11).1.contains("up to 4 applications"));
        assert!(summary(AudioMode::Individual, all, true, false, WIN11).1.contains("up to 5 applications"));
        assert!(summary(AudioMode::Groups, all, true, true, WIN10).1.contains("recorded in PC"));
        assert!(summary(AudioMode::Individual, all, true, true, WIN10).1.contains("PC and Microphone"));
        assert_eq!(summary(AudioMode::Groups, all, true, true, WIN11).1, "");
        assert_eq!(summary(AudioMode::Dual, all, true, true, WIN10).1, "");
    }

    #[test]
    fn toggling_one_category_keeps_the_others() {
        let all = Separation::default();
        assert_eq!(switches(toggle(all, "chat", false)), [true, false, true, true]);
        assert_eq!(toggle(all, "pc", false), all);
    }
}
