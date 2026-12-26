# Core editor backend (independent of the editor page)

Reuses `crates/media` (FFmpeg) behind the existing Core media commands; no second editing backend. One export runs at a time (shared `trim` slot) and survives a requester disconnect; progress/outcome use the `trim-progress|trim-done|trim-failed` events.

| Need | Wire | Client |
|---|---|---|
| Video info (codec, size, fps, bitrate) | `probe <name>` JSON now includes `bit_rate` per stream; `ClipInfo::video()` -> `VideoInfo{codec,width,height,bitrate_kbps,fps}` | `Client::probe` |
| Export with output settings, mixed audio, overwrite | `trim <name> <start_ms> <end_ms> [all\|none\|i,j] [fast\|precise] [merge] [overwrite\|replace] [vcodec=h264\|hevc] [acodec=aac\|opus] [height=N] [kbps=N]` (options in any order after the range) -> `ok <name>` | `Client::export(name, start, end, tracks, &ExportOptions)` or `Client::replace` |
| Waveform of one audio track | `waveform <name> <audio_stream> <width> [height]` -> `waveform <escaped png path>` (cached, keyed by file identity/size/mtime/stream/size) | `Client::waveform` |
| Add a recording marker | `marker [label]` → `marker <JSON object>` | `Client::marker(Option<&str>)` |
| Read markers for a clip or recording | `markers <escaped-path> [offset]` → `markers <JSON page>` | `Client::markers(&str)` |
| Write a marker export | `export-markers <escaped-path> <json\|csv\|edl>` → `ok <escaped sibling name>` | `Client::export_markers(&str, MarkerFormat)` |

Rules
- Fast export copies selected streams and retimes source chapters. A video option (codec, height, kbps) re-encodes video. An audio option, `merge` or `precise` re-encodes audio. Height only scales down. WebM keeps its codecs. Minimum height is 16 because libx265 crashes on tiny frames.
- `merge` mixes the selected tracks (>= 2) into one with `amix normalize=0`; each source keeps its level.
- `overwrite`: the result is written to a temporary file next to the original, flushed, then renamed over it. Any failure or cancellation leaves the original untouched and no work files behind. A replace blocked by another process (Windows sharing violation) reports "The original clip is in use ... it was not changed". Overwrite waits for chapter finalization when a recording journal is pending. Thumbnails and waveforms are keyed by file identity and mtime.
- Save as new remains the default. Both `replace` and the legacy `overwrite`
  flag publish the verified result at the original path and keep the prior file
  in the recovery store. `export` is a wire alias for `trim`. A failed or cancelled
  replacement rolls back before publication. A Windows sharing violation during
  replacement reports that the clip is in use. Thumbnails and waveforms are keyed
  by path, size, and modification time.
- Recovery commands, retention, typed low-space errors, and on-disk recovery
  are documented in [Core recovery store](CORE_RECOVERY_STORE.md).
- Stored settings, file names and paths stay inside the clips directory (same resolver as `trim`).

Tests: `crates/media/tests/editor_export.rs` (real FFmpeg: video info, settings, mixdown, overwrite atomicity and failure, waveform cache), `core/src/ipc/media.rs` (option parser, overwrite + waveform through the service).
Not done: UI (output-settings popup, overwrite dialog, waveform rows), clip metadata columns (`game`, `mode`) for the sidebar, preview proxy (not needed with libmpv).

## Recording markers

`marker` stores an empty label when omitted. Labels can contain spaces and
UTF-8 text, up to 512 bytes, on a single line. The reply and the control
subscription's `event marker-added` carry the same object, for example
`{"path":"/clips/Recording.mp4","t":12.375,"label":"Highlight","index":0}`.
`t` is in seconds on the recording file's playback timeline and excludes
paused spans. Attempts while paused return `Recording paused`. With no
active recording, including replay alone, the command returns `err NotRecording`.
`index` is zero-based in creation order. An event is sent after a journal
append has been flushed. The Rust client decodes it as `CoreEvent::MarkerAdded`.

`markers` takes a percent-escaped library name, including a game folder if
applicable, or absolute path within the current clips directory. Each page
contains `markers` (an array of `{"t":12.375,"label":"Highlight"}`) and `next`
(the next offset or `null`). Omit the offset to start at zero. The client follows
all pages for you.

Core reads the active or pending journal when present and reads container
chapters otherwise. MKV, MP4, MOV and WebM inputs use the existing library
path rules. Core performs chapter probes and export serialization on a worker.
The journal is removed after verified finalization. A subscribed control client
can receive `event chapters-failed <message>` on a finalization failure.

`export-markers` creates a sibling such as `Recording.mp4.markers-export.csv`
and returns its percent-escaped path relative to the library. Existing exports
are preserved by numbering a new name. JSON is a UTF-8 array of `{t,label}`
rows. CSV adds a `t,label` header and uses seconds with quoted labels. EDL uses
a zero-origin, non-drop timeline and the source's average video frame rate.
Editor import remains untested.

See [Chapter design and evidence](CORE_MARKERS_CHAPTERS.md) for container
behavior, recovery, trim and merge retiming, and secondary formats. See
[Recording and replay](CORE_RECORDING_REPLAY.md) for capture support and
`clip_while_recording`.
