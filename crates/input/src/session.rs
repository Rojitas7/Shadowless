use crate::layout::Layout;
use crate::recorder::InputRecorder;
use crate::timeline::{recording_clip_window, replay_clip_window};
use crate::types::{monotonic_ms, InputEvent, InputId};
use std::collections::BTreeSet;
use std::path::Path;

/// What the controller knows right now. Passing the same state again is a no-op.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionState {
    /// Saved events switched on and an overlay layout chosen.
    pub enabled: bool,
    pub layout: String,
    /// The capture engine process is running (also while it finishes saving).
    pub capture_active: bool,
    /// Continuous recording, or a recording next to the replay buffer.
    pub recording_output: bool,
    /// Replay buffer length.
    pub buffer_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Written,
    /// Nothing to write (inactive, paused or unknown timing).
    Skipped,
    /// The file could not be written; the clip itself is never affected.
    Failed(String),
}

/// Owns the sidecar lifecycle for one capture: when the recorder exists, how timing marks map to the window of
/// a saved clip, and when a clip must NOT get a sidecar. Rules live here so they can be tested with a fake clock.
pub struct SidecarSession {
    clock: Box<dyn Fn() -> i64 + Send>,
    recorder: Option<InputRecorder>,
    layout: String,
    buffer_ms: i64,
    clip_buffer_ms: i64,
    capture_start_ms: i64,
    clip_request_ms: i64,
    recording_start_ms: i64,
    recording_stop_ms: i64,
    recording_paused_once: bool,
    closed: bool,
}

impl SidecarSession {
    pub fn new() -> SidecarSession {
        SidecarSession::with_clock(monotonic_ms)
    }
    pub fn with_clock(clock: impl Fn() -> i64 + Send + 'static) -> SidecarSession {
        SidecarSession {
            clock: Box::new(clock),
            recorder: None,
            layout: String::new(),
            buffer_ms: 0,
            clip_buffer_ms: 0,
            capture_start_ms: 0,
            clip_request_ms: 0,
            recording_start_ms: 0,
            recording_stop_ms: 0,
            recording_paused_once: false,
            closed: false,
        }
    }

    pub fn update(&mut self, state: &SessionState) {
        if self.closed {
            return;
        }
        if !(state.enabled && state.capture_active) {
            self.clear_history(); // inactive, but usable again later
            return;
        }
        if self.recorder.is_none() || self.layout != state.layout {
            // A new layout starts with an empty history: events recorded for another layout never leak into it.
            let mut recorder = InputRecorder::new(&state.layout, 0);
            recorder.start();
            self.recorder = Some(recorder);
            self.layout = state.layout.clone();
        }
        self.buffer_ms = state.buffer_ms;
        let now = (self.clock)();
        // Replay-only capture needs just the buffer; a recording needs everything since its first frame.
        let retention = if state.recording_output { 0 } else { state.buffer_ms + 10_000 };
        if let Some(recorder) = &mut self.recorder {
            recorder.set_retention_ms(retention, now);
        }
    }

    pub fn active(&self) -> bool {
        self.recorder.is_some()
    }

    /// Ids the shared source must emit for this session; empty while inactive.
    pub fn allowlist(&self) -> BTreeSet<InputId> {
        self.recorder.as_ref().map(|r| r.allowlist().clone()).unwrap_or_default()
    }

    /// Allowlist of a built-in layout. Empty for unknown ids.
    pub fn allowlist_for(layout_id: &str) -> BTreeSet<InputId> {
        Layout::builtin(layout_id).map(|l| l.allowlist()).unwrap_or_default()
    }

    /// Feed a source edge. Ignored while inactive; ids outside the allowlist are dropped by the recorder.
    pub fn record(&mut self, event: InputEvent) {
        if let Some(recorder) = &mut self.recorder {
            recorder.record(event);
        }
    }

    pub fn capture_started(&mut self, continuous_recording: bool) {
        self.capture_start_ms = (self.clock)();
        if continuous_recording {
            self.recording_start_ms = self.capture_start_ms;
            self.recording_stop_ms = 0;
            self.recording_paused_once = false;
        }
    }
    pub fn recording_requested(&mut self) {
        self.recording_stop_ms = 0;
    }
    pub fn recording_started(&mut self) {
        self.recording_start_ms = (self.clock)();
        self.recording_stop_ms = 0;
        self.recording_paused_once = false;
    }
    /// Paused time is cut from the video: the recording can no longer be aligned.
    pub fn recording_paused(&mut self) {
        self.recording_paused_once = true;
    }
    pub fn recording_stop_requested(&mut self) {
        self.recording_stop_ms = (self.clock)();
    }
    /// `buffer_ms < 0` uses the buffer length of the last `update()`.
    pub fn replay_save_requested(&mut self, buffer_ms: i64) {
        self.clip_request_ms = (self.clock)();
        self.clip_buffer_ms = if buffer_ms >= 0 { buffer_ms } else { self.buffer_ms };
    }

    pub fn write_clip(&mut self, clip: &Path, recording: bool) -> Outcome {
        let now = (self.clock)();
        let Some(recorder) = &mut self.recorder else { return Outcome::Skipped };
        let window = if recording {
            recording_clip_window(
                self.recording_start_ms,
                if self.recording_stop_ms > 0 { self.recording_stop_ms } else { now },
                self.recording_paused_once,
            )
        } else {
            let request = if self.clip_request_ms > 0 { self.clip_request_ms } else { now };
            let buffer = if self.clip_request_ms > 0 { self.clip_buffer_ms } else { self.buffer_ms };
            replay_clip_window(request, buffer, self.capture_start_ms)
        };
        if !window.valid {
            return Outcome::Skipped;
        }
        match recorder.write_window_at(clip, window.start_ms, window.end_ms, now) {
            Ok(()) => Outcome::Written,
            Err(error) => Outcome::Failed(error),
        }
    }

    /// Drops held inputs and history while keeping capture timing intact.
    pub fn clear_history(&mut self) {
        if let Some(recorder) = &mut self.recorder {
            recorder.stop();
        }
        self.recorder = None;
        self.layout.clear();
    }

    /// Stops recording and drops the history. Idempotent; later calls to `update()` stay inactive.
    pub fn shutdown(&mut self) {
        self.clear_history();
        self.closed = true;
    }
}

impl Default for SidecarSession {
    fn default() -> Self {
        SidecarSession::new()
    }
}
