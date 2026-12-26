# Audio layout + grouped export contract (FROZEN 2026-12-09, base e79f249)

Owner decisions: independent source streams stay in original recordings; layout is stored at recording time, never reconstructed from current settings; no sidecar files unless justified.

## 1. Recording-time layout (embedded, versioned)
Type (owned by `crates/media`, new file `crates/media/src/audio_layout.rs`, re-exported from lib.rs):
```rust
pub struct AudioLayout { pub version: u8 /* 1 */, pub groups: Vec<LayoutGroup>, pub streams: Vec<LayoutStream> }
pub struct LayoutGroup { pub id: String /* stable slug */, pub name: String /* display, may change */, pub individual: bool }
pub struct LayoutStream {
    pub audio_index: u32,          // ordinal among AUDIO streams of the file (0-based), output order
    pub group_id: String,
    pub sources: Vec<String>,      // source keys: "app:NAME", "mic", "system"; >1 means ALREADY MIXED inside this stream
}
```
- `ClipInfo` gains `pub audio_layout: Option<AudioLayout>` (None = old recording: no groups, UI shows plain streams).
- The global `shadowless_audio_layout` tag has the form `v1;<records>;E:<byte count of records>`. Percent-escaped `G:<id>,<name>,<c|i>` and `S:<ordinal>,<group>,<source>+<source>` records are separated by semicolons. The end record is required because a truncated combined stream can otherwise look like a complete single-source stream. Unknown versions, earlier unsealed tags, invalid or incomplete records, and mismatches with the physical audio stream count or ordered titles all fall back to plain tracks. MP4 stores the tag with `use_metadata_tags` and exposes audio titles as handler names. MKV stores the tag globally and exposes both the track title and handler name.
- Core compiles the layout when capture starts, using the actual requested track assignments after per-source filtering. Active group tracks are numbered consecutively and their names follow the same numbering. On backends that reserve the first free slot for system audio, a group that shares that slot with another source is rejected with an explicit error. Finalization writes the layout only when the backend reports the expected assignments and the file has the expected number of audio streams. Imported clips and existing recordings without a validated tag expose plain tracks. Probe never uses current settings to label a recording.
- Preservation: trim/export/Replace/Restore/library filing keep the tag (re-written for the selected streams, re-indexed, mixed streams keep `sources`). Merge of clips: layout dropped unless identical.

## 2. Export modes
`ExportSettings` gains `audio_mode: AudioExportMode { Streams /* default = today's behaviour */, Grouped, Individual, SingleMix }` and `group_gain_tenths_db: Vec<(String /*group id*/, i16)>`, `source_gain_tenths_db: Vec<(String /*source key*/, i16)>`, `muted_groups: Vec<String>`, `muted_sources: Vec<String>`. Existing `master_gain_tenths_db`, `track_gain_tenths_db`, `limiter` keep their meaning for `Streams` mode.
- Requires `audio_layout`; without it only `Streams` is allowed (others -> `MediaError::Invalid`).
- `Grouped`: one output track per ENABLED group, named by the group. A group whose streams are separate (individual) is mixed (amix, normalize=0) into one track; a combined group is its single stream. Streams of muted groups/sources are dropped; a group with nothing left yields no track.
- `Individual`: every stream kept as-is (one per source); source gain applied per stream; group gain also applied to its streams (once).
- `SingleMix`: all remaining streams mixed into one track named "Mix".
- Gain semantics, applied exactly once per original stream, use `stream_gain = source_gain + group_gain + master_gain`. Each contribution is in -300..=120 tenths of a dB and the sum is clamped to -600..=240. Source gain precedes the group mix, group gain follows it, and master gain follows the final mix. In `Individual` mode the gains are summed for each stream. The grouped-export limiter applies to mixed tracks or tracks with positive total gain and compensates its lookahead latency. When Fast copies video and processes audio, a packet-copy stage establishes their shared timeline before any filtering. See [Export sync and publication](EXPORT_SYNC_AND_PUBLICATION.md).
- A mix converts each input explicitly to the highest source sample rate and the widest channel layout before summing with `amix=normalize=0`. An unreported sample rate uses 48 kHz. Mono is copied to both channels when the mix is stereo. A mix retains its language when every input agrees, and otherwise uses `und`. The first exported audio track is default in MP4 and MKV.
- Output layout: the exported file receives a NEW layout (v1) describing its tracks (grouped: one stream per group with `sources` = the original sources; so already-mixed streams are never presented as individual afterwards).
- Chapters, markers, stream names/handler names, trim modes, Save-as-new and Replace (recovery store) behave as today. Replace with `Grouped` or `SingleMix` destroys independent source streams: Core/UI must flag it (`ExportSettings::destroys_sources() -> bool`) so the UI can ask confirmation; Core refuses `overwrite` + that mode unless `confirm_destructive_audio: bool` is true.

## 3. Wire (Core <-> client) -- owned by Codex, kept backwards compatible
`trim`/`replace` requests accept `amode=grouped|individual|mix`, `ggain=<id>:<tenths>,...`, `sgain=<escaped key>:<tenths>,...`, `gmute=<id>,...`, `smute=<escaped key>,...`, `confirm-audio`. A source mute that names only part of an already-mixed stream fails explicitly. Mute the whole group or name every source in the shared stream to remove it. Clip probe (`probe`) JSON exposes `audio_layout` (null when absent). `shadowless_client::ExportOptions` mirrors the fields and `ClipInfo` exposes `audio_layout`.

## 4. Ownership (no overlap)
Codex: `crates/media/**`, `crates/core/src/ipc/media.rs`, the finalize hook in `crates/core/src/ipc/core.rs`/`markers.rs` (minimal), `crates/client/src/lib.rs` (ExportOptions + probe decode only).
Claude: `apps/shadowless-app/**` (Quick Editor UI, Settings), docs. Claude does not edit media/Core/client during the task.
Tests (Codex): synthetic FFmpeg clips with distinct tones per stream; tag round trip + unknown version + truncated tag; MP4 and MKV; grouped/individual/mix correctness measured with `astats`/`volumedetect`; gain applied once (compare dB deltas); video packets identical (md5) when stream-copied; chapters/markers kept; Replace guard; old clip without layout rejects non-Streams modes.
