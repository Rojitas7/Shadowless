//! Passive indicator and notification state for both overlay processes.
use std::time::{Duration, Instant};

pub(crate) const SAVED_WAV: &[u8] = include_bytes!("../overlay-layer/ui/assets/ReplaySaved.wav");
pub(crate) const INDICATOR_SIZE: u32 = 30;
pub(crate) const MARGIN: u32 = 12;
const FEEDBACK: Duration = Duration::from_millis(1600);
const MAX_TOASTS: usize = 4;
const TOAST_LEAVE: Duration = Duration::from_millis(220);

pub(crate) struct Config {
    pub indicator: bool,
    pub ipos: String,
    pub nstyle: String,
    pub nsize: String,
    pub npos: String,
    pub nms: u32,
    pub sound: bool,
    pub accent: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            indicator: true,
            ipos: "top-right".into(),
            nstyle: "tile".into(),
            nsize: "compact".into(),
            npos: "top-right".into(),
            nms: 3200,
            sound: true,
            accent: "violet".into(),
        }
    }
}

pub(crate) struct Toast {
    pub id: i32,
    key: String,
    pub kind: String,
    pub title: String,
    pub detail: String,
    born: Instant,
    life: Duration,
    pub out_since: Option<Instant>,
}

#[derive(Default)]
pub(crate) struct State {
    pub cfg: Config,
    pub replay: bool,
    pub recording: bool,
    pub paused: bool,
    pub mic_muted: bool,
    feedback: Option<(Instant, &'static str)>,
    pub toasts: Vec<Toast>,
    next_id: i32,
}

/// Bottom and left anchors for a configured corner. Defaults to top-right.
pub(crate) fn corner_axes(name: &str) -> (bool, bool) {
    match name {
        "top-left" => (false, true),
        "bottom-left" => (true, true),
        "bottom-right" => (true, false),
        _ => (false, false),
    }
}

impl State {
    pub fn indicator_visible(&self) -> bool {
        self.cfg.indicator && (self.replay || self.recording || self.feedback.is_some())
    }

    pub fn indicator_feedback(&self) -> &'static str {
        self.feedback.map_or("", |(_, feedback)| feedback)
    }

    /// RGB of the user's configured accent palette (matches `apps/shadowless-app/ui/theme.slint`).
    pub fn accent_rgb(&self) -> (u8, u8, u8) {
        match self.cfg.accent.as_str() {
            "mint" => (0x63, 0xe0, 0xbd),
            "blue" => (0x64, 0xb5, 0xf6),
            "rose" => (0xff, 0x66, 0x66),
            "amber" => (0xf5, 0xb9, 0x4c),
            _ => (0xb6, 0x9a, 0xf7), // violet
        }
    }

    pub fn large_toasts(&self) -> bool {
        self.cfg.nsize == "large"
    }

    pub fn toast_size(&self) -> (u32, u32) {
        let (w, h) = if self.large_toasts() {
            (400, 88)
        } else {
            (320, 56)
        };
        (w + 20, MAX_TOASTS as u32 * (h + 10) + 10)
    }

    pub fn toast_margin(&self) -> u32 {
        if self.cfg.indicator && self.cfg.ipos == self.cfg.npos {
            MARGIN + INDICATOR_SIZE + 4
        } else {
            MARGIN
        }
    }

    #[cfg(test)]
    pub fn apply(&mut self, line: &str, now: Instant) -> bool {
        self.apply_event(&jstr(line, "ev").unwrap_or_default(), line, now)
    }

    /// Apply a Core frame. Returns true when the platform should play the saved sound.
    pub fn apply_event(&mut self, event: &str, line: &str, now: Instant) -> bool {
        match event {
            "replay" => self.replay = jbool(line, "on").unwrap_or(false),
            "recording" => {
                self.recording = jbool(line, "on").unwrap_or(false);
                if !self.recording {
                    self.paused = false;
                }
            }
            "saving" => self.feedback = Some((now + FEEDBACK, "saving")),
            "marker-added" => self.feedback = Some((now + Duration::from_millis(900), "marker")),
            "clip-saved" => self.feedback = Some((now + FEEDBACK, "saved")),
            "config" => {
                let c = &mut self.cfg;
                c.indicator = jbool(line, "indicator").unwrap_or(c.indicator);
                if let Some(v) = jstr(line, "ipos") {
                    c.ipos = v;
                }
                if let Some(v) = jstr(line, "nstyle") {
                    c.nstyle = v;
                }
                if let Some(v) = jstr(line, "nsize") {
                    c.nsize = v;
                }
                if let Some(v) = jstr(line, "npos") {
                    c.npos = v;
                }
                if let Some(v) = jnum(line, "nms") {
                    c.nms = v.clamp(1000, 15000) as u32;
                }
                c.sound = jbool(line, "sound").unwrap_or(c.sound);
                if let Some(v) = jstr(line, "icon") {
                    c.accent = v;
                }
                self.paused = jbool(line, "paused").unwrap_or(self.paused);
                self.mic_muted = jbool(line, "mic_muted").unwrap_or(self.mic_muted);
            }
            "toast" => {
                let kind = jstr(line, "kind").unwrap_or_default();
                let play_sound = kind == "saved" && self.cfg.sound;
                if kind == "error" {
                    self.feedback = Some((now + FEEDBACK, "error"));
                }
                // A keyed toast (progress) updates its live card in place instead of stacking a new one.
                let key = jstr(line, "key").unwrap_or_default();
                if let Some(live) = self.toasts.iter_mut().find(|t| !key.is_empty() && t.key == key && t.out_since.is_none()) {
                    live.kind = kind;
                    live.title = jstr(line, "title").unwrap_or_default();
                    live.detail = jstr(line, "detail").unwrap_or_default();
                    live.born = now;
                    return play_sound;
                }
                self.next_id += 1;
                self.toasts.push(Toast {
                    key,
                    id: self.next_id,
                    kind,
                    title: jstr(line, "title").unwrap_or_default(),
                    detail: jstr(line, "detail").unwrap_or_default(),
                    born: now,
                    life: Duration::from_millis(self.cfg.nms as u64),
                    out_since: None,
                });
                while self.toasts.len() > MAX_TOASTS {
                    self.toasts.remove(0);
                }
                return play_sound;
            }
            _ => {}
        }
        false
    }

    /// Update time-based transitions and return the next deadline.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut note = |t: Instant| {
            next = Some(next.map_or(t, |n| n.min(t)));
        };
        if let Some((until, _)) = self.feedback {
            if now >= until {
                self.feedback = None;
            } else {
                note(until);
            }
        }
        for t in &mut self.toasts {
            if t.out_since.is_none() && now >= t.born + t.life {
                t.out_since = Some(now);
            }
        }
        self.toasts
            .retain(|t| t.out_since.map_or(true, |o| now < o + TOAST_LEAVE));
        for t in &self.toasts {
            note(t.out_since.map_or(t.born + t.life, |o| o + TOAST_LEAVE));
        }
        next
    }
}

// ---------------------------------------------------------------- tiny JSON field readers (the Core emits flat, simple objects)
pub(crate) fn jstr(line: &str, key: &str) -> Option<String> {
    let k = format!("\"{key}\":\"");
    let rest = &line[line.find(&k)? + k.len()..];
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => out.push(chars.next()?),
            c => out.push(c),
        }
    }
    None
}
pub(crate) fn jbool(line: &str, key: &str) -> Option<bool> {
    let k = format!("\"{key}\":");
    let rest = &line[line.find(&k)? + k.len()..];
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}
pub(crate) fn jnum(line: &str, key: &str) -> Option<i64> {
    let k = format!("\"{key}\":");
    let rest = line[line.find(&k)? + k.len()..].trim_start_matches('"');
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}
#[cfg(test)]
#[path = "tests.rs"]
mod tests;
