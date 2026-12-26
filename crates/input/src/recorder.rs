use crate::layout::Layout;
use crate::timeline::{sidecar_path, MAX_EVENTS};
use crate::types::{monotonic_ms, InputEvent, InputId, InputState};
use std::collections::{BTreeSet, VecDeque};
use std::io::Write;
use std::path::Path;

/// Keeps a rolling history of allowlisted input edges and writes clip windows as `<clip>.inputs.json` (schema 1).
pub struct InputRecorder {
    layout_id: String,
    retention_ms: i64,
    allowlist: BTreeSet<InputId>,
    layout_valid: bool,
    started: bool,
    /// Newest event lost to the hard cap; windows starting after it are complete.
    truncated_until_ms: i64,
    latest_ms: i64,
    events: VecDeque<InputEvent>,
    /// Held state just before the retained events.
    before_buffer: InputState,
}

impl InputRecorder {
    pub fn new(layout_id: &str, retention_ms: i64) -> InputRecorder {
        let layout = Layout::builtin(layout_id).ok();
        InputRecorder {
            layout_id: layout_id.to_owned(),
            retention_ms,
            allowlist: layout.as_ref().map(Layout::allowlist).unwrap_or_default(),
            layout_valid: layout.is_some(),
            started: false,
            truncated_until_ms: -1,
            latest_ms: 0,
            events: VecDeque::new(),
            before_buffer: InputState::default(),
        }
    }

    pub fn layout_id(&self) -> &str {
        &self.layout_id
    }
    pub fn allowlist(&self) -> &BTreeSet<InputId> {
        &self.allowlist
    }

    /// Starts a fresh recording session.
    pub fn start(&mut self) {
        if self.started {
            return;
        }
        self.events.clear();
        self.before_buffer.clear();
        self.truncated_until_ms = -1;
        self.latest_ms = 0;
        self.started = true;
    }
    pub fn stop(&mut self) {
        self.started = false;
    }

    /// Replay-only capture needs just the buffer length; a recording needs everything since it started (<= 0).
    pub fn set_retention_ms(&mut self, retention_ms: i64, now_ms: i64) {
        self.retention_ms = retention_ms;
        self.evict(now_ms.max(self.latest_ms));
    }

    fn drop_oldest(&mut self) {
        if let Some(front) = self.events.pop_front() {
            self.before_buffer.apply(&front);
        }
    }

    fn evict(&mut self, now_ms: i64) {
        if self.retention_ms <= 0 {
            return;
        }
        let cutoff = now_ms - self.retention_ms;
        while self.events.front().is_some_and(|e| e.t_ms < cutoff) {
            self.drop_oldest();
        }
    }

    pub fn record(&mut self, event: InputEvent) {
        if !self.started || !self.allowlist.contains(&event.id) {
            return;
        }
        self.latest_ms = self.latest_ms.max(event.t_ms);
        self.events.push_back(event);
        self.evict(self.latest_ms);
        while self.events.len() > MAX_EVENTS {
            self.truncated_until_ms = self.truncated_until_ms.max(self.events.front().map_or(0, |e| e.t_ms));
            self.drop_oldest();
        }
    }

    pub fn write_window(&mut self, clip: &Path, start_ms: i64, end_ms: i64) -> Result<(), String> {
        self.write_window_at(clip, start_ms, end_ms, monotonic_ms())
    }

    pub fn write_window_at(&mut self, clip: &Path, start_ms: i64, end_ms: i64, now_ms: i64) -> Result<(), String> {
        if !self.layout_valid {
            return Err("Unknown input recording layout".into());
        }
        if start_ms < 0 || end_ms < start_ms {
            return Err("Invalid input recording window".into());
        }
        if clip.as_os_str().is_empty() {
            return Err("Empty clip path".into());
        }
        self.evict(now_ms.max(self.latest_ms));
        let mut held = self.before_buffer.clone();
        let first = self.events.iter().take_while(|e| e.t_ms < start_ms).inspect(|e| held.apply(e)).count();
        let mut rows: Vec<(i64, &str, bool)> = held.pressed().map(|id| (0, id.as_str(), true)).collect();
        let initial = rows.len();
        for event in self.events.iter().skip(first).take_while(|e| e.t_ms <= end_ms) {
            let time = event.t_ms - start_ms;
            if time >= 100_000_000_000 {
                return Err("Input recording event exceeds the v1 time limit".into());
            }
            rows.push((time, event.id.as_str(), event.down));
        }
        // The cap flag only applies when the lost events could have belonged to this window.
        let mut truncated = start_ms <= self.truncated_until_ms;
        if rows.len() > MAX_EVENTS {
            // Keep the required initial held state; drop the oldest real edges.
            let excess = rows.len() - MAX_EVENTS;
            rows.drain(initial..initial + excess);
            truncated = true;
        }
        let mut out = format!(
            "{{\"schema\":1,\"layout\":\"{}\",\"durationMs\":{}",
            self.layout_id,
            end_ms - start_ms
        );
        if truncated {
            out.push_str(",\"truncated\":true");
        }
        out.push_str(",\"events\":[");
        for (i, (t, id, down)) in rows.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            // Ids are allowlisted `[a-z0-9.]` strings, so no escaping is needed.
            out.push_str(&format!("[{t},\"{id}\",{}]", u8::from(*down)));
        }
        out.push_str("]}");
        atomic_write(&sidecar_path(clip), out.as_bytes())
    }
}

/// Temporary file in the destination directory, synced, then renamed; never falls back to writing the target.
fn atomic_write(target: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = target.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let name = target.file_name().ok_or("Empty clip path")?.to_string_lossy().into_owned();
    let temp = dir.join(format!(".{name}.tmp-{}", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temp).map_err(|error| format!("Cannot write input sidecar: {error}"))?;
    let result = (|| -> std::io::Result<()> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, target)
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("Cannot write input sidecar: {error}"));
    }
    Ok(())
}
