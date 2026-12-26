use crate::layout::Layout;
use crate::types::{valid_input_id, valid_layout_id, InputEvent, InputState};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const MAX_EVENTS: usize = 200_000;
pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

pub fn sidecar_path(clip: &Path) -> PathBuf {
    let mut name = clip.as_os_str().to_owned();
    name.push(".inputs.json");
    PathBuf::from(name)
}

/// Reader for sidecar v1. Strict: malformed files are rejected whole, and ids outside the recorded layout's
/// allowlist are dropped even if present, so a tampered file cannot inject arbitrary identifiers.
#[derive(Clone, Debug)]
pub struct InputTimeline {
    layout: String,
    duration_ms: i64,
    truncated: bool,
    events: Vec<InputEvent>,
}

impl InputTimeline {
    pub fn load(file: &Path) -> Result<InputTimeline, String> {
        let meta = std::fs::metadata(file).map_err(|_| "no input events for this clip".to_string())?;
        if meta.len() > MAX_FILE_BYTES {
            return Err("input events file too large".into());
        }
        let bytes = std::fs::read(file).map_err(|_| "no input events for this clip".to_string())?;
        let json: Value = serde_json::from_slice(&bytes).map_err(|_| "input events file is not valid JSON".to_string())?;
        InputTimeline::from_json(&json)
    }

    pub fn from_json(json: &Value) -> Result<InputTimeline, String> {
        if json.get("schema").and_then(Value::as_i64) != Some(1) {
            return Err("unsupported input events schema".into());
        }
        let layout = json.get("layout").and_then(Value::as_str).unwrap_or_default().to_owned();
        if !valid_layout_id(&layout) {
            return Err("invalid layout in input events".into());
        }
        let duration_ms = json.get("durationMs").and_then(Value::as_f64).map_or(0, |v| (v as i64).max(0));
        let truncated = json.get("truncated").and_then(Value::as_bool).unwrap_or(false);
        // Only built-in layouts have a known allowlist; for others nothing can be verified, so refuse.
        let allowed = Layout::builtin(&layout).map_err(|_| "unknown layout in input events".to_string())?.allowlist();
        let rows = json.get("events").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        if rows.len() > MAX_EVENTS {
            return Err("too many input events".into());
        }
        let mut events = Vec::with_capacity(rows.len());
        for row in rows {
            let malformed = || "malformed input event".to_string();
            let e = row.as_array().filter(|e| e.len() == 3).ok_or_else(malformed)?;
            let ms = e[0].as_f64().ok_or_else(malformed)?;
            let id = e[1].as_str().ok_or_else(malformed)?;
            let down = match e[2].as_f64() {
                Some(v) if v == 0.0 => false,
                Some(v) if v == 1.0 => true,
                _ => return Err(malformed()),
            };
            if !(ms >= 0.0 && ms < 1e11) || !valid_input_id(id) {
                return Err(malformed());
            }
            if !allowed.contains(id) {
                continue; // not part of the recorded layout
            }
            events.push(InputEvent { id: id.to_owned(), down, t_ms: ms as i64 });
        }
        events.sort_by_key(|e| e.t_ms); // stable
        Ok(InputTimeline { layout, duration_ms, truncated, events })
    }

    pub fn layout_id(&self) -> &str {
        &self.layout
    }
    pub fn duration_ms(&self) -> i64 {
        self.duration_ms
    }
    pub fn truncated(&self) -> bool {
        self.truncated
    }
    pub fn event_count(&self) -> usize {
        self.events.len()
    }

    /// Keys held at `ms` from the start of the clip (binary search; seeks cost O(log n + held)).
    pub fn state_at(&self, ms: i64) -> InputState {
        let end = self.events.partition_point(|e| e.t_ms <= ms);
        let mut state = InputState::default();
        for event in &self.events[..end] {
            state.apply(event);
        }
        state
    }
}

/// Which part of the input history a saved clip covers, as `monotonic_ms()` values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClipWindow {
    pub start_ms: i64,
    pub end_ms: i64,
    pub valid: bool,
}

/// Replay clip: ends when the save was requested and is `buffer_ms` long, or shorter when capture started more
/// recently than that.
pub fn replay_clip_window(request_ms: i64, buffer_ms: i64, capture_start_ms: i64) -> ClipWindow {
    if request_ms <= 0 || capture_start_ms <= 0 || request_ms < capture_start_ms || buffer_ms <= 0 {
        return ClipWindow::default();
    }
    let length = buffer_ms.min(request_ms - capture_start_ms);
    ClipWindow { start_ms: request_ms - length, end_ms: request_ms, valid: true }
}

/// Recording: everything since it started. Invalid after a pause, because paused time is cut from the video and
/// the events could no longer be aligned with it.
pub fn recording_clip_window(start_ms: i64, end_ms: i64, paused_once: bool) -> ClipWindow {
    if start_ms <= 0 || end_ms < start_ms || paused_once {
        return ClipWindow::default();
    }
    ClipWindow { start_ms, end_ms, valid: true }
}
