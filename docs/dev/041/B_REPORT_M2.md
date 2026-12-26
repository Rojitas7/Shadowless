# Worker B Milestone 2 Report (Shadowless 0.4.1)

## 1. What Changed
- **Shared Mixer & Worker A Layout Spec Integration (Task 1)**:
  - Updated `apps/shadowless-app/src/mixer.rs` against Worker A's merged `## Recorded audio layout` section in `docs/design/MIXER_INTERFACE_041.md`:
    - Maps `v1`, `v2` (destructive Groups), `mixed`, `pc-other`, RC16 2-track, and legacy 1-track clips in canonical order `Game`, `Chat`, `Music`, `PC`, `Microphone`.
    - Destructive group mixes (`v2` or `c` / `individual == false`) populate `contributing_apps` → `MixerRowView::detail` as read-only text with **no sliders** and `expandable == false`.
    - Individual (`v1`, `i`) clips strip `app:` prefixes, ignore `off:` stems, and expose per-app volume/mute under `Chat`, `Music`, and `PC`.
    - Added `SharedMixerPrefs` (`snapshot_prefs` / `apply_prefs`) for per-clip persistence, `MpvMixRoute` (`mpv_route` generating `Silent` / `DirectTrack` / `LavfiComplex` with `alimiter`), and row-index UI dispatchers (`toggle_row_expand`, `toggle_row_mute`, `set_row_volume`).
  - Updated `apps/shadowless-app/ui/mixer.slint`: added `detail` field on `SharedMixerRow` to render read-only contributing app attribution under destructive group rows.
- **Real FFmpeg Export Validation (Task 4)**:
  - Added `crates/media/tests/composition_export.rs`: generates a 3 s H.264 + 2-audio-stream fixture clip and a 0.6 s 1 kHz sine WAV, runs `build_export_plan` + real `ffmpeg`, and verifies with `ffprobe`/`ffmpeg`:
    - Video stream copied (`h264`, identical packet count, identical `framemd5` checksums).
    - Audio mix present (1 output audio stream).
    - Imported tone onset detected at ~1200 ms (±150 ms AAC framing tolerance).
    - Original fixture clip byte-for-byte unchanged.
    - Cleanly skips with a message if `ffmpeg`/`ffprobe` are absent.
- **Imported Audio & Compose Lane (Tasks 2–3)**:
  - Added `dialogs::pick_audio` in `apps/shadowless-app/src/dialogs.rs` reusing the existing native file dialog (no new dependencies).
  - Extended `ImportedAudioRow` and Compose lane in `apps/shadowless-app/ui/pages/editor.slint` with drag-to-position (`TouchArea`), trim/volume/fade/mute/remove callbacks.
  - Synchronized mpv preview approach (`--audio-files` + `lavfi-complex` with `atrim`/`adelay`/`volume`/`afade`/`amix`/`alimiter`, rebuilt on edit) is documented in `docs/design/QUICK_EDITOR_041.md`.
- **Visual-Verification Hook (Task 5)**:
  - Added `--open-player <clip>` and `--open-editor <clip>` CLI flags to `apps/shadowless-app/src/launch.rs` (`Options::parse` + `USAGE`).
  - Command for host GUI harness:
    - `shadowless-app --open-player /path/to/clip.mp4`
    - `shadowless-app --open-editor /path/to/clip.mp4` (landscape Quick Editor window).

## 2. Tests Run & Results
- `RUSTUP_TOOLCHAIN=stable cargo test -p shadowless-media --test composition_export`: **1 passed, 0 failed** (real FFmpeg + ffprobe validation).
- `RUSTUP_TOOLCHAIN=stable cargo test -p shadowless-media --lib`: **45 passed, 0 failed**.
- `RUSTUP_TOOLCHAIN=stable cargo test --manifest-path apps/shadowless-app/Cargo.toml --bin shadowless-app mixer::tests`: **7 passed, 0 failed** (includes `v2` destructive group attribution, `mpv_route`, and `SharedMixerPrefs` round-trip).

## 3. Open Issues / Remaining Integration
- Live `player.rs` / `main.rs` glue connecting `SharedMixer::mpv_route`, `dialogs::pick_audio`, `--open-player`/`--open-editor` startup dispatch, and live `audio-add` + `lavfi-complex` synchronized preview for imported audio remains to be wired into the `mpv`-feature runtime path (requires host OpenGL/libmpv environment for end-to-end GUI verification).

---

## Milestone 2b — Runtime Glue (player.rs, main.rs, main.slint)

### What Changed
- **`apps/shadowless-app/ui/main.slint`**: Exposed `shared-mixer-*` properties/callbacks and `imported-audio` / Compose callbacks on `MainWindow` and bound them to both `PlayerPage` and `EditorPage`.
- **`apps/shadowless-app/src/main.rs`**: Wired `--open-player <clip>` and `--open-editor <clip>` startup dispatch before `window.run()` (sets `CLIPS_ROOT` to parent directory, sets `current-name`/`editor-name` and `page`, and invokes `open_clip` / `open_editor`).
- **`apps/shadowless-app/src/player.rs`**:
  - Initialized `SharedMixer` in `Mpv::update_mixer` with per-clip `SharedMixerPrefs` persistence (`shared_prefs` keyed by file + `ClipRevision`) and UI sync (`sync_shared_mixer_ui`).
  - Wired all 5 `on_shared_mixer_*` callbacks (`toggle_row_expand`, `toggle_row_mute`, `set_row_volume`, `toggle_master_mute`, `set_master_volume`) with 60 ms debounced `apply_shared_route` (`Silent` → `aid=no`, `DirectTrack` → `aid=<id>`, `LavfiComplex` → `lavfi-complex`).
  - Wired `on_request_import_audio` → `dialogs::pick_audio` → `AudioComposition::add` + `mpv` `audio-add`, plus `on_move_imported_audio`, `on_trim_imported_audio`, `on_set_imported_audio_volume`, `on_set_imported_audio_fades`, `on_toggle_imported_audio_mute`, `on_remove_imported_audio`, rebuilding a combined `lavfi-complex` (`atrim`/`adelay`/`volume`/`afade`/`amix`/`alimiter`) debounced at 60 ms without blocking the UI thread.
  - Added `active_composition_export_plan` calling `shadowless_media::composition::build_export_plan` (video stream copy when allowed, original never overwritten).

### Verification & Results
- `RUSTUP_TOOLCHAIN=stable cargo build --manifest-path apps/shadowless-app/Cargo.toml --features mpv`: **passed** (0 errors, libmpv linked cleanly).
- `RUSTUP_TOOLCHAIN=stable cargo test --manifest-path apps/shadowless-app/Cargo.toml`: **116 passed, 0 failed**.
- `RUSTUP_TOOLCHAIN=stable cargo test -p shadowless-media --lib`: **45 passed, 0 failed**.
- `RUSTUP_TOOLCHAIN=stable cargo test -p shadowless-media --test composition_export`: **1 passed, 0 failed**.

### Open Issues
- End-to-end GUI visual verification on the host (`shadowless-app --open-player <clip>` and `shadowless-app --open-editor <clip>`) is ready for Opus.

---

## Milestone 2d — Host GUI Runtime Bug Fixes

### Root Causes & Fixes
1. **`--open-editor` & Player "Quick Edit" button (`apps/shadowless-app/src/main.rs`, `player.rs`)**:
   - `window.on_open_editor` was only registered inside `bind_actions()` (called on `Update::Connected` when Core connects), so standalone runs without Core had no `on_open_editor` handler at all.
   - Registered a standalone `window.on_open_editor` in `run()` before `start_worker` / CLI dispatch that switches to `"editor"` and calls `invoke_open_clip(name)`. Added mpv-observed duration fallback for `editor_duration_ms`/`editor_end_ms` in `player.rs` when Core is absent. (`bind_actions` still upgrades to the full Core-backed handler when Core connects.)
2. **Shared mixer empty in Player & Editor (`apps/shadowless-app/src/player.rs`, `mixer.rs`)**:
   - `Mpv::update_mixer` had a 3-second stall (`if probe.is_none() && self.opened.elapsed() < Duration::from_secs(3)`) while waiting for a Core/ffprobe result (which never runs in the editor and hadn't finished in standalone player).
   - Extracted `should_update_mixer` and removed the 3 s stall: builds `SharedMixer` + `Mixer` immediately on `FILE_LOADED` + `tracks`, and upgrades once if a validated probe arrives later.
   - Updated `build_fallback_groups` in `mixer.rs` so `"PC (other)"` + `"Microphone"` (no tag) maps to `PC` (read-only detail `"PC (other)"`) and `Microphone`.

### Verification
- `RUSTUP_TOOLCHAIN=stable cargo build --manifest-path apps/shadowless-app/Cargo.toml --features mpv`: **passed**.
- `RUSTUP_TOOLCHAIN=stable cargo test --manifest-path apps/shadowless-app/Cargo.toml`: **117 passed, 0 failed** (plus `player::tests::mixer_updates_immediately_without_probe_and_upgrades_when_probe_arrives` under `--features mpv`).
- `RUSTUP_TOOLCHAIN=stable cargo test -p shadowless-media --lib` + `--test composition_export`: **45 + 1 passed, 0 failed**.

---

## Milestone 2e — Quick Editor Tick Gate & Mixer Icon Fix
- **Root cause**: Both `m.update_mixer(&u)` and the standalone `editor_duration_ms`/`editor_end_ms` fallback in `apps/shadowless-app/src/player.rs` were inside `if u.get_page() == "player"` and therefore never executed in `"editor"` mode.
- **Fixes**:
  - `apps/shadowless-app/src/player.rs`: moved standalone `editor_duration_ms`/`editor_end_ms` fallback and `m.update_mixer(&u)` (gated by pure `should_run_editor_mixer_tick`) into the `"editor"` tick branch; added `editor_mixer_tick_gate_requires_editor_page_and_loaded_file` unit test.
  - `apps/shadowless-app/ui/icons.slint`: updated `Icons.sliders` to a 3-band vertical audio fader glyph (`M4 21v-7 M4 10V3 M12 21v-9 M12 8V3 M20 21v-5 M20 12V3 M1 14h6 M9 8h6 M17 16h6`).
- **Verification**: `cargo build --features mpv` passed; `cargo test --features mpv player::tests::editor_mixer_tick_gate` passed; `cargo test` (app) 117 passed; `cargo test -p shadowless-media` 45 lib + 1 `composition_export` passed.

---

## Milestone 2f — Editor Mixer Mute & Dev Import Hook
- **Root cause**: In editor mode, the legacy `editor-tracks` monitoring loop ran every tick with an empty `editor-tracks` list, computing `Route::Silent` and overwriting `SharedMixer`'s `aid`/`lavfi-complex` route with `aid=no`.
- **Fixes (`apps/shadowless-app/src/player.rs`)**:
  - Gated the legacy `editor-tracks` route with `should_use_legacy_editor_tracks_route(has_shared_mixer, editor_tracks_len)` so it never fights `SharedMixer` (still updates `video_aspect`).
  - Added `#[cfg(debug_assertions)]` `SHADOWLESS_DEV_IMPORT_AUDIO=<path>` hook in `on_request_import_audio` so "+ Add audio" bypasses the file dialog in debug builds for automated GUI testing.
  - Added `editor_two_track_pc_muted_keeps_microphone_audible_and_disables_legacy_route` unit test.
- **Verification**: `cargo build --features mpv`, `cargo test --features mpv player::tests::editor_two_track_pc_muted`, `cargo test` (app), and `cargo test -p shadowless-media` all passed.

---

## Milestone 2g — Compose Preview Sync, Real Item Duration, Level Strip
- **Compose preview audio (`apps/shadowless-app/src/player.rs`)**:
  - Replaced async `audio-add` + untagged `lavfi-complex` with atomic `audio-files` + `set_str_tagged("lavfi-complex", ..., TAG_MIX_FILTER)` + `aid=no` + `loadfile replace` (preserving playhead & pause state) so mpv loads all external audio tracks before initializing the filtergraph and keeps sync across seeks.
  - Logs `player: applying compose audio-files=... lavfi-complex=...` on apply; logs and sets `editor_monitor_error` visibly in the UI if `TAG_MIX_FILTER` fails.
  - Extracted pure `build_compose_lavfi` and added `compose_lavfi_two_tracks_plus_imported_item_at_35s` unit test.
- **Real item duration & level strip**: `probe_audio_duration_ms` (`ffprobe`) sets `out_trim_ms` on import so a 30 s WAV spans 30 s instead of falling back to 2 s (`min 120px`); added a lightweight level strip in `apps/shadowless-app/ui/pages/editor.slint`.
- **Export in Compose mode**: Yes, the Export button currently requires Core (`actions-enabled` and `cut-ready` / keyframe probe come from Core).
- **Verification**: `cargo build --features mpv`, `cargo test --features mpv player::tests::compose_lavfi`, `cargo test` (app), and `cargo test -p shadowless-media` all passed.

---

## Milestone 2h — Timeline-Aligned Pre-Rendered Preview WAV
- **`crates/media/src/composition.rs`**: extracted shared `build_item_filter` (used by both `build_export_plan` and preview) and added `build_preview_wav_plan` to pre-render a single timeline-aligned WAV (`0..clip_duration_ms`, `anullsrc` base + all audible items with `atrim`/`volume`/`afade`/`adelay` → `amix` → `alimiter`, `pcm_s16le` 48 kHz stereo); added unit test `preview_wav_plan_builds_timeline_aligned_args`.
- **`crates/media/tests/composition_export.rs`**: added `preview_wav_places_items_at_5s_and_35s` integration test verifying real FFmpeg onset alignment at 5000 ms and 35000 ms (±50 ms), skipping cleanly if `ffmpeg` is absent.
- **`apps/shadowless-app/src/player.rs`**: debounced Compose changes at 250 ms, pre-rendered the temp WAV under `$TMPDIR/shadowless-compose-preview/` (deleting stale WAVs), simplified `build_compose_lavfi` to mix recorded gains + `[aidN]anull[imp0]` → `amix` → `alimiter` (no `atrim`/`adelay` on mpv's external track), and preserved `%len%` per-file `loadfile` options so seeks stay in sync automatically.
- **Verification**: `cargo build --features mpv`, `cargo test` (app), and `cargo test -p shadowless-media` (including `preview_wav_places_items_at_5s_and_35s`) all passed.

---

## Milestone 2i — Quick Editor Seek Sync with Compose Preview
- **Root cause**: `on_seek_editor` in `apps/shadowless-app/src/player.rs` issued raw `seek <t> absolute+exact` (hr-seek), which leaves mpv's external `audio-files` + `lavfi-complex` audio buffer out of sync on backward seeks, whereas `seek <t> absolute` flushes and re-aligns immediately.
- **Fixes (`apps/shadowless-app/src/player.rs`)**:
  - Routed `on_seek_editor` through `Mpv::seek_to` using `editor_seek_mode(m.preview_wav.is_some())` (`"absolute"` when Compose preview WAV is active, `"absolute+exact"` otherwise).
  - Added info-level logging on every `seek_to` (`target`, `mode`, `cur_time_pos`) and `apply_shared_route` (`wav`, `start`, `paused`, `lavfi-complex`).
  - Added `editor_seek_uses_absolute_mode_when_compose_preview_is_active` unit test.
- **Verification**: `cargo build --features mpv`, `cargo test --features mpv player::tests::editor_seek_uses_absolute`, `cargo test` (app), and `cargo test -p shadowless-media` all passed.

---

## Milestone 2j — Full-Mix Pre-Rendered Preview WAV (No `lavfi-complex` with External Files)
- **`crates/media/src/composition.rs`**: extracted shared `build_recorded_filter` (used by both `build_export_plan` and preview) and added `build_full_mix_preview_wav_plan` to pre-render ONE timeline-aligned WAV (`0..clip_duration_ms`, `-vn`, recorded streams with effective `SharedMixer` gains + imported items via `build_item_filter` → `amix` → `alimiter`, `pcm_s16le` 48 kHz stereo); added unit test `full_mix_preview_wav_plan_includes_recorded_streams_with_effective_gains`.
- **`apps/shadowless-app/src/player.rs`**: debounced mixer/item edits at 300 ms, rendered the full-mix WAV off the UI thread (keeping the previous WAV playing until ready, discarding stale renders via `preview_gen`), logged render time, and loaded it as the sole audio track (`audio-files=%len%<wav>`, `aid=<external>`, `lavfi-complex=`) so seek, pause, and speed stay natively synchronized in mpv.
- **Measured 2-minute render time (sandbox, 2-track MKV + 30 s WAV)**: **165.8 ms**.
- **Verification**: `cargo build --features mpv`, `cargo test` (app), and `cargo test -p shadowless-media` all passed.
