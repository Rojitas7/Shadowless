# Quick Editor Design (Shadowless 0.4.1)

## Visual Direction & Layout
- **Window**: Landscape proportions (wider than tall), following the Shadowless Settings visual language (`Theme.bg`, `Theme.card`, `Theme.accent`, ≥ 32 px hit targets, restrained motion).
- **Header**: Back button, `Quick Editor` title + clip name on the left; `Compose` / `Trim` mode toggle and primary `Export` button on the top-right.
- **Body (landscape)**:
  - **Left (dominant)**: Large video preview with overlaid `Transport` bar.
  - **Right (264 px, independently scrollable)**: Shared `AudioMixer` component (`apps/shadowless-app/ui/mixer.slint`).
- **Bottom (full-width)**:
  - **Trim mode (default)**: Full-width video thumbnail timeline with trim handles and keyframe-copy indicator.
  - **Compose mode (optional)**: Adds an imported audio lane below the video timeline (`+ Add audio`, `Hide/Show media`, per-clip mute and remove).
- **Recorded audio rule**: Original recorded audio stays synchronized with the video and has **no movable timeline lanes**; it is controlled exclusively via the shared `AudioMixer`.

## Non-Destructive Composition Model
Implemented in `crates/media/src/composition.rs`:
- `ImportedAudioItem`: `id`, `source_path`, `timeline_start_ms`, `in_trim_ms`, `out_trim_ms`, `volume` (`0.0..=2.0`), `muted`, `fade_in_ms`, `fade_out_ms`.
- `AudioComposition`: `add`, `move_item`, `trim_item`, `set_volume`, `set_muted`, `set_fades`, `remove`.
- `build_export_plan`:
  - Rejects `output_path == source_video` (original clip is never overwritten).
  - Preserves `-c:v copy` when keyframe-aligned trim allows stream copy.
  - Builds `-filter_complex` with `atrim` + `asetpts`, `volume`, `afade` (in/out), `adelay`, `amix=inputs=N:duration=first:dropout_transition=0:normalize=0`, and `alimiter=limit=0.95:attack=5:release=50`.
  - Excludes muted or zero-volume imported items from FFmpeg inputs and filtergraph.

## Synchronized Preview via mpv (Approach)
Not yet wired to live `player.rs` in this pass. Planned approach:
1. Load each audible `ImportedAudioItem` into libmpv via `audio-add <path> auto` (or pass a `lavfi-complex` graph referencing the extra audio inputs with `atrim`, `adelay`, `volume`, `afade`, `amix`, `alimiter`).
2. On item add/move/trim/volume/mute change, rebuild `lavfi-complex` and re-seek to current playhead so preview stays sample-synchronized with the video.
3. On clip close or Trim-only mode, clear extra audio tracks and restore the recorded-only mixer graph.
