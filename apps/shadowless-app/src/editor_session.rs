//! Editing session continuity across overlay hide/show (Alt+Z).
//!
//! Hiding the overlay only parks the session: the editor page (trim, zoom, panels, audio gains, export profile)
//! stays alive in the hidden window, the preview player is released and Core keeps running any export. When the
//! overlay shows again this module decides whether the parked session is still valid for the clip on disk.

/// What was true about the clip when the overlay was hidden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parked {
    pub name: String,
    /// `size|modified` of the clip row (see `clip_identity`).
    pub identity: String,
    pub playhead_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resume {
    /// Same clip, unchanged: keep every edit, reload the player paused at `playhead_ms`.
    Keep { playhead_ms: u64 },
    /// The file changed while hidden (Replace/Restore/external): edits and the destructive acknowledgement are stale.
    Reload,
    /// The clip is gone: nothing to edit any more.
    Drop,
}

/// `current` is the identity of the clip's row now, `None` when the library no longer lists it.
pub fn decide(parked: &Parked, current: Option<&str>) -> Resume {
    match current {
        None => Resume::Drop,
        Some(id) if id != parked.identity => Resume::Reload,
        Some(_) => Resume::Keep { playhead_ms: parked.playhead_ms },
    }
}

/// The editor playhead follows the player only once the player has actually arrived at a restored position.
/// A reloaded player first reports time-pos 0 (or a stale value) while it is still opening the file and seeking to
/// `pending`; adopting that would overwrite the saved playhead. `waited_ms` bounds the guard (clip shorter than
/// the saved position, or a player that never reaches it).
/// `loaded` is false while the player holds no file (released while the overlay is hidden, or still opening): in that
/// state mpv reports a bogus position 0 that must never reach the playhead.
pub fn follow_player(loaded: bool, paused: bool, time_pos: f64, pending: &mut Option<f64>, waited_ms: u64) -> Option<f32> {
    if !loaded || paused || !time_pos.is_finite() { return None; }
    if let Some(target) = *pending {
        if time_pos + 0.25 < target && waited_ms < 5000 { return None; }
        *pending = None;
    }
    Some((time_pos * 1000.0) as f32)
}

/// Editor playback stays inside the trim selection `[start_ms, end_ms)`.
/// Play pressed at `at_ms`: Some(in point) to seek to first when outside the selection (or right at its out point).
pub fn play_from(at_ms: f64, start_ms: f64, end_ms: f64) -> Option<f64> {
    const EDGE_MS: f64 = 30.0;
    (end_ms > start_ms && (at_ms < start_ms || at_ms >= end_ms - EDGE_MS)).then_some(start_ms)
}

/// While playing: pause once playback CROSSES the out point between two ticks. A stale position still at or past the
/// out point right after Play seeked back (mpv publishes the seek a tick later) is not a crossing.
pub fn crossed_out_point(prev_ms: f64, at_ms: f64, start_ms: f64, end_ms: f64) -> bool {
    end_ms > start_ms && prev_ms < end_ms && at_ms >= end_ms
}

/// Legacy parity (0.3 `MpvPlayer::seek`): every editor seek (bar, timeline, steps) lands inside a valid selection.
pub fn clamp_seek(ms: f64, start_ms: f64, end_ms: f64) -> f64 {
    if end_ms > start_ms { ms.clamp(start_ms, end_ms) } else { ms }
}

/// Legacy parity (0.3 `setPlaybackRange`): after the selection changed, a playhead left outside it moves back inside.
/// Some((target, pause)): seek to `target`, and pause when playback would otherwise run on past the out point.
pub fn range_changed(at_ms: f64, start_ms: f64, end_ms: f64, playing: bool) -> Option<(f64, bool)> {
    let to = clamp_seek(at_ms, start_ms, end_ms);
    // Review: the out handle dropped exactly on the playing playhead is not a crossing either: pause there too.
    let pause = playing && end_ms > start_ms && to >= end_ms;
    (to != at_ms || pause).then_some((to, pause))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_playback_starts_at_the_in_point_and_stops_at_the_out_point() {
        // Play from before, inside, at the end of and after the selection 51 s..80 s.
        assert_eq!(play_from(7_000.0, 51_000.0, 80_000.0), Some(51_000.0));
        assert_eq!(play_from(60_000.0, 51_000.0, 80_000.0), None);
        assert_eq!(play_from(79_990.0, 51_000.0, 80_000.0), Some(51_000.0));
        assert_eq!(play_from(95_000.0, 51_000.0, 80_000.0), Some(51_000.0));
        assert_eq!(play_from(10.0, 0.0, 0.0), None);
        // Crossing the out point pauses; inside does not.
        assert!(!crossed_out_point(79_800.0, 79_900.0, 51_000.0, 80_000.0));
        assert!(crossed_out_point(79_950.0, 80_040.0, 51_000.0, 80_000.0));
        // Review rc9fixrev #3: after Play seeked back from the out point, the first ticks may still report it.
        assert!(!crossed_out_point(80_000.0, 80_000.0, 51_000.0, 80_000.0));
        assert!(!crossed_out_point(80_000.0, 51_100.0, 51_000.0, 80_000.0));
    }

    #[test]
    fn seeks_stay_inside_the_selection_like_legacy() {
        // Session A (c7301f5): clicking the bar before the in point or past the out point played outside the cut.
        assert_eq!(clamp_seek(2_000.0, 51_000.0, 80_000.0), 51_000.0);
        assert_eq!(clamp_seek(60_000.0, 51_000.0, 80_000.0), 60_000.0);
        assert_eq!(clamp_seek(95_000.0, 51_000.0, 80_000.0), 80_000.0);
        assert_eq!(clamp_seek(95_000.0, 0.0, 0.0), 95_000.0, "no selection yet: free seek");
    }

    #[test]
    fn moving_a_handle_past_the_playhead_brings_it_back_inside() {
        assert_eq!(range_changed(40_000.0, 51_000.0, 80_000.0, true), Some((51_000.0, false)));
        assert_eq!(range_changed(90_000.0, 51_000.0, 80_000.0, true), Some((80_000.0, true)), "past the out point while playing pauses there");
        assert_eq!(range_changed(90_000.0, 51_000.0, 80_000.0, false), Some((80_000.0, false)));
        assert_eq!(range_changed(60_000.0, 51_000.0, 80_000.0, true), None);
        assert_eq!(range_changed(80_000.0, 51_000.0, 80_000.0, true), Some((80_000.0, true)), "out handle onto the playhead");
        assert_eq!(range_changed(80_000.0, 51_000.0, 80_000.0, false), None);
        assert_eq!(range_changed(60_000.0, 0.0, 0.0, true), None);
    }

    fn parked() -> Parked { Parked { name: "Game/a.mp4".into(), identity: "100|7".into(), playhead_ms: 4200 } }

    #[test]
    fn unchanged_clip_keeps_the_session_at_the_playhead() {
        assert_eq!(decide(&parked(), Some("100|7")), Resume::Keep { playhead_ms: 4200 });
    }

    #[test]
    fn replaced_clip_invalidates_edits() {
        assert_eq!(decide(&parked(), Some("90|8")), Resume::Reload);
        assert_eq!(decide(&parked(), Some("100|8")), Resume::Reload);
    }

    #[test]
    fn deleted_clip_drops_the_session() {
        assert_eq!(decide(&parked(), None), Resume::Drop);
    }

    #[test]
    fn a_reloaded_player_never_overwrites_the_saved_playhead_with_its_initial_zero() {
        let mut pending = Some(4.2);
        // A released player (no file, e.g. while hidden) reports 0: never adopted.
        assert_eq!(follow_player(false, false, 0.0, &mut pending, 100), None);
        // Opening: zero or stale positions, paused or not, are ignored.
        assert_eq!(follow_player(true, false, 0.0, &mut pending, 100), None);
        assert_eq!(follow_player(true, false, f64::NAN, &mut pending, 200), None);
        assert_eq!(follow_player(true, true, 4.2, &mut pending, 300), None, "paused never moves the playhead");
        assert_eq!(pending, Some(4.2));
        // Arrived at the restored position: follow again and drop the guard.
        assert_eq!(follow_player(true, false, 4.2, &mut pending, 600), Some(4200.0));
        assert_eq!(pending, None);
        assert_eq!(follow_player(true, false, 5.0, &mut pending, 700), Some(5000.0));
        // Ordinary playback without a restore follows immediately, including real time 0.
        let mut none = None;
        assert_eq!(follow_player(true, false, 0.0, &mut none, 0), Some(0.0));
        // The guard expires if the player can never reach the position.
        let mut stuck = Some(900.0);
        assert_eq!(follow_player(true, false, 1.0, &mut stuck, 4999), None);
        assert_eq!(follow_player(true, false, 1.0, &mut stuck, 5000), Some(1000.0));
        assert_eq!(stuck, None);
    }
}
