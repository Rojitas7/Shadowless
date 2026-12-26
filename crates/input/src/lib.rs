//! Peripheral input overlay contract v1 (platform independent).
//!
//! Identifiers are stable strings (`key.w`, `mouse.left`, `pad.south`) shared by evdev on Linux, hooks on Windows,
//! the renderer, the sidecar recorder (`<clip>.inputs.json`, schema 1) and the editor. Privacy: only identifiers
//! in a layout's allowlist ever leave a source; no text, scan codes, device names or wall-clock times are part of
//! the contract. Ported from the legacy `linux/overlays/input/{core,source}` modules with the same file formats.

#[cfg(target_os = "linux")]
mod evdev;
#[cfg(unix)]
mod access;
mod keymap;
mod layout;
mod recorder;
mod session;
mod timeline;
mod types;

pub use layout::{Layout, LayoutElement, BUILTIN_LAYOUT_IDS, MAX_ELEMENTS};
pub use recorder::InputRecorder;
pub use session::{Outcome, SessionState, SidecarSession};
pub use timeline::{
    recording_clip_window, replay_clip_window, sidecar_path, ClipWindow, InputTimeline, MAX_EVENTS,
    MAX_FILE_BYTES,
};
pub use types::{is_known_prefix, monotonic_ms, InputEvent, InputId, InputState};
pub use keymap::{key_id, Aggregator, DeviceState, RawEvent, TriggerRanges};
#[cfg(target_os = "linux")]
pub use evdev::{encode_event, Backend, EvdevSource, Probe, RetryPolicy, SourceStatus};
#[cfg(unix)]
pub use access::{all_readable, enumerate, group_devices, message_for, primary_nodes, result_for_exit, root_controlled, triples, valid_triple, AccessDevice, AccessOutcome, AccessResult, Class, InputAccess, RULE_FILE};
