//! Media Player: replays a clip's recorded input (`<clip>.inputs.json`, the legacy sidecar format) in sync with the
//! picture. A missing or invalid sidecar shows nothing and never affects playback.

use shadowless_input::{sidecar_path, InputTimeline, Layout};
use std::cell::RefCell;
use std::path::Path;

pub struct Playback {
    timeline: InputTimeline,
    /// (id, key) in layout order; `id` is empty for decoration.
    keys: Vec<(String, crate::HudKey)>,
    pub width: f32,
    pub height: f32,
    last_down: Vec<bool>,
}

/// The HUD keys of a layout, in layout units, none held.
pub fn hud_keys(layout: &Layout) -> Vec<(String, crate::HudKey)> {
    layout.elements.iter().map(|e| (e.id.clone(), crate::HudKey {
        label: e.label.as_str().into(), shape: e.shape.as_str().into(),
        x: e.x as f32, y: e.y as f32, w: e.w as f32, h: e.h as f32,
        decoration: !e.interactive(), down: false,
    })).collect()
}

impl Playback {
    /// `Ok(None)` when the clip has no sidecar; `Err` for an unreadable or tampered one.
    pub fn load(clip: &Path) -> Result<Option<Playback>, String> {
        let file = sidecar_path(clip);
        if file.symlink_metadata().is_err() {
            return Ok(None);
        }
        let timeline = InputTimeline::load(&file)?;
        let layout = Layout::builtin(timeline.layout_id())?;
        let keys = hud_keys(&layout);
        let last_down = vec![false; keys.len()];
        Ok(Some(Playback { timeline, keys, width: layout.width as f32, height: layout.height as f32, last_down }))
    }

    /// Keys at `seconds` into the clip; `None` when nothing changed since the previous call.
    pub fn frame(&mut self, seconds: f64) -> Option<Vec<crate::HudKey>> {
        let state = self.timeline.state_at((seconds.max(0.0) * 1000.0) as i64);
        let down: Vec<bool> = self.keys.iter().map(|(id, _)| !id.is_empty() && state.is_down(id)).collect();
        if down == self.last_down {
            return None;
        }
        self.last_down = down;
        Some(self.keys.iter().zip(&self.last_down).map(|((_, k), d)| crate::HudKey { down: *d, ..k.clone() }).collect())
    }

    pub fn keys(&self) -> Vec<crate::HudKey> {
        self.keys.iter().map(|(_, k)| k.clone()).collect()
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Playback>> = const { RefCell::new(None) };
}

/// Called when the player opens a clip (or `None` when it shows none).
#[cfg_attr(not(feature = "mpv"), allow(dead_code))]
pub fn open(window: &crate::MainWindow, clip: Option<&Path>) {
    let clip = clip.filter(|_| shadowless_client::INPUT_OVERLAY);
    let playback = clip.and_then(|clip| Playback::load(clip).unwrap_or_else(|why| {
        eprintln!("player: recorded inputs ignored: {why}");
        None
    }));
    match &playback {
        Some(p) => {
            window.set_player_input_w(p.width);
            window.set_player_input_h(p.height);
            window.set_player_input_keys(slint::ModelRc::new(slint::VecModel::from(p.keys())));
        }
        None => window.set_player_input_keys(slint::ModelRc::default()),
    }
    CURRENT.with(|c| *c.borrow_mut() = playback);
}

/// Called on every player position update.
#[cfg_attr(not(feature = "mpv"), allow(dead_code))]
pub fn tick(window: &crate::MainWindow, seconds: f64) {
    let keys = CURRENT.with(|c| c.borrow_mut().as_mut().and_then(|p| p.frame(seconds)));
    if let Some(keys) = keys {
        window.set_player_input_keys(slint::ModelRc::new(slint::VecModel::from(keys)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replays_a_legacy_sidecar_in_sync_and_ignores_bad_files() {
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("Replay 2026-12-01.mp4");
        assert!(Playback::load(&clip).unwrap().is_none(), "no sidecar: nothing to show");
        std::fs::write(sidecar_path(&clip), r#"{"schema":1,"layout":"qwerty","durationMs":5000,"truncated":false,
            "events":[[1000,"key.w",1],[2500,"key.w",0],[1200,"mouse.left",1],[1300,"key.unknown",1]]}"#).unwrap();
        let mut p = Playback::load(&clip).unwrap().unwrap();
        let held = |keys: &[crate::HudKey]| keys.iter().filter(|k| k.down).map(|k| k.label.to_string()).collect::<Vec<_>>();
        assert!(p.frame(0.5).is_none(), "nothing held yet and nothing changed");
        assert_eq!(held(&p.frame(1.25).unwrap()), ["W", ""], "W and the (unlabelled) left button");
        assert!(p.frame(1.3).is_none());
        assert_eq!(held(&p.frame(3.0).unwrap()), [""], "W released at 2.5 s");
        assert_eq!(held(&p.frame(1.1).unwrap()), ["W"], "seeking back recomputes the state");

        std::fs::write(sidecar_path(&clip), r#"{"schema":1,"layout":"../etc","events":[]}"#).unwrap();
        assert!(Playback::load(&clip).is_err());
    }
}
