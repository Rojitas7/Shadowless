# Worker B Milestone 3 Report (Shadowless 0.4.1 + 0.4.0 Backport Fixes)

## 1. Backport Map (PART 1: 0.4.0 Fixes — Cherry-Pick Guide for `rel/0.4.0-preview`)

| Fix | Root Cause | Files & Hunks | Old-Editor Adaptation (`rel/0.4.0-preview`) |
|---|---|---|---|
| **F1 Thumbnails** + **F4 Library Refresh** | Core broadcasts `event library-changed` (`crates/core/src/ipc/media.rs:453`), which triggers `Update::Clips` in `main.rs:659`. `Update::Clips` rebuilt `ALL_CLIPS` with `has_thumb: false` and never requested `Command::GalleryThumbs` until the user manually scrolled. | `apps/shadowless-app/src/main.rs` (`Update::Clips`, lines 659–676): immediately sends `Command::GalleryThumbs` for the top 24 clips via `staging::current_actions()`. | **None** — applies identically to `rel/0.4.0-preview` (`Update::Clips` and `GALLERY_GENERATION` are unchanged). |
| **F2 Replace Original** | Core (`crates/core/src/ipc/media.rs:88,312`) and `crates/media/src/recovery.rs` already implement atomic replace-original with temp-file staging, validation, and backup/recovery (42 existing `recovery::tests` cover crash/failure/rollback at every boundary). | Verified existing Core `ipc::media` + `crates/media/src/recovery.rs` tests pass cleanly. | Old editor already has `overwrite`/`replace` IPC wiring; no new UI hook needed. |
| **F3 Trim Handles** | `Timeline` (`ui/editor/timeline.slint:151-174`) updated `start-ms`/`end-ms` during drag without pausing playback, moving `playhead-ms`, seeking preview, or doing an exact seek on release. | `apps/shadowless-app/ui/editor/timeline.slint` (added `pause-for-trim`, `seek-exact`, scrub `seek` on down/move, exact seek on up); `apps/shadowless-app/ui/pages/editor.slint` + `ui/main.slint` (forwarded callbacks); `apps/shadowless-app/src/player.rs` (`on_pause_for_trim`, `on_seek_editor_exact`). | In `rel/0.4.0-preview:apps/shadowless-app/ui/pages/editor.slint`, forward `pause-for-trim()` and `seek-exact(ms)` on the `tl := Timeline` block (2 lines). |

## 2. PART 2 (0.4.1 Quick Editor & Mixer)
- **G1 Drag Coordinate Mapping & Release-Only Render**:
  - Root cause: `drag-ta` lived inside the moving pill `Rectangle`, so `(self.mouse-x - self.pressed-x)` shrank each time the pill's `x` moved.
  - Fixed in `apps/shadowless-app/ui/pages/editor.slint` using absolute lane coordinates (`self.absolute-position.x + self.mouse-x - imported-lane.absolute-position.x - grab-offset-px`).
  - Added pure `map_drag_pointer_to_ms` + unit test `drag_pointer_mapping_is_exact_across_window_widths` (800 / 1280 / 1920 px) in `apps/shadowless-app/src/mixer.rs`.
  - Split `move-imported-audio` (immediate UI/model update, no WAV render) from `commit-imported-audio-move` (on pointer release, triggers debounced preview WAV render once) in `player.rs`.
- **G2 Composition Export & Preview WAV Hash Cache**:
  - Added `composition_preview_hash` in `crates/media/src/composition.rs`; `player.rs` caches preview WAVs as `compose-{hash:016x}.wav` (reuses identical state without re-rendering) and cleans up only stale `compose-*.wav` files in `$TMPDIR/shadowless-compose-preview/`.
  - Added `export_verifies_trim_gain_fades_and_mute_on_imported_items` integration test in `crates/media/tests/composition_export.rs`.
- **G3 Audio-Degraded Notice**:
  - Added `audio-degraded-reason`, `audio-degraded-details`, and `audio-degraded-open` properties on `MainWindow` (`apps/shadowless-app/ui/main.slint`) ready for Worker A's `audio-degraded` client event.

## 3. Tests Run & Results
- `RUSTUP_TOOLCHAIN=stable cargo build --manifest-path apps/shadowless-app/Cargo.toml --features mpv`: **passed**.
- `RUSTUP_TOOLCHAIN=stable cargo test --manifest-path apps/shadowless-app/Cargo.toml`: **118 passed, 0 failed**.
- `RUSTUP_TOOLCHAIN=stable cargo test -p shadowless-media --lib`: **47 passed, 0 failed**.
- `RUSTUP_TOOLCHAIN=stable cargo test -p shadowless-media --test composition_export`: **3 passed, 0 failed**.
- `RUSTUP_TOOLCHAIN=stable cargo test -p shadowless-core-proto ipc::media::tests`: **passed**.

---

## Milestone 3b — `audio-degraded` Client Event Wiring
- **`apps/shadowless-app/src/worker.rs`**: added `Update::AudioDegraded { reason, path, sources }`, pure `parse_audio_degraded_event` (`event audio-degraded <json>`), and unit test `parse_audio_degraded_handles_valid_and_malformed_payloads` (malformed payloads safely ignored).
- **`apps/shadowless-app/src/main.rs` & `ui/main.slint`**: wired `Update::AudioDegraded` into `audio-degraded-reason/details/open` and rendered a non-blocking "Replay saved with audio warning" notice banner with a Details toggle listing each source and its reason, without blocking clip listing or playback.
- **Verification**: `cargo build --features mpv` passed; `cargo test` (app) 119 passed, 0 failed.

---

## Milestone 3c — Real-Core F1 Thumbnail Fix & F2 Replace Original UI
- **F1 (`apps/shadowless-app/src/main.rs`, `media_jobs.rs`)**: `Update::Clips` previously passed `{secs}:{bytes}` + `CLIP_GENERATION` instead of `clip_identity(&row)` + `worker::GALLERY_LATEST`, so `gallery_item_arrived` dropped every refreshed thumbnail. Fixed `Update::Clips` to use `clip_identity` + `worker::GALLERY_LATEST`, added an automatic retry in `gallery_item_arrived` when a clip's identity settles while in flight, and added `gallery_identity_mismatch_retry_delivers_thumb`. Backport: same hunk in `main.rs` (`Update::Clips` + `gallery_item_arrived`).
- **F2 (`apps/shadowless-app/ui/pages/editor.slint`, `ui/main.slint`, `src/main.rs`)**: added `Replace original…` secondary button + inline confirmation bar (`request-replace()` → `export-replace()` → `submit_export(..., overwrite: true)`) using Core's atomic temp+verify+recovery path. Backport: `rel/0.4.0-preview` old editor only had "Save trimmed copy", so add the same `Replace original…` button + `export-replace` callback there.
- **Verification**: `cargo build --features mpv` passed; `cargo test` (app) 120 passed, 0 failed.

---

## Milestone 3d — Replace Original Real-Core Fix (0.4.0 Backport)
- **Root cause**: `submit_export(..., overwrite: true)` left `quick_copy = true` (rejected by `crates/media` for `Destination::Overwrite`) and `confirm_destructive_audio = false` (rejected by Core `ipc/media.rs:378`); additionally `EditorUpdate::Outcome` cleared `editor_busy` but not `action_pending`, leaving Export/Replace buttons disabled if `ActionFinished` raced.
- **Repro**: `shadowless-core-proto req SOCK "trim clip.mkv 0 2000 all fast overwrite"` returned `ok clip.mkv` in <0.2 s (Core itself succeeds and keeps the recovery backup).
- **Fixes (`apps/shadowless-app/src/main.rs`, `worker.rs`)**: added `prepare_export_options` (`overwrite => quick_copy = false, confirm_destructive_audio = true`) + unit test `replace_export_options_use_fast_copy_and_confirm_destructive_audio`, cleared `action_pending` in `EditorUpdate::Outcome`, and added trim request/outcome logging in `worker.rs`. Backport: identical hunks apply cleanly to `rel/0.4.0-preview`.
- **Verification**: `cargo build --features mpv`, `cargo test` (app, 121 passed), `cargo test -p shadowless-media`, and `cargo test -p shadowless-core-proto --lib` all passed.

---

## Milestone 3e — Replace Original Refresh, Explicit Audio-Loss Confirm, Keyframe Bounds
- **Refresh after replace (`apps/shadowless-app/src/main.rs`)**: tracked `ACTIVE_JOB_OVERWRITE` and, on `EditorUpdate::Outcome { result: Ok(name) }` for Replace on the editor page, immediately reloaded the open clip via `FORCE_OPEN` + `window.invoke_open_editor(name)` (reusing the exact clip-open path for duration, thumbnails, trim range, mpv, mixer, and gallery).
- **Explicit audio-loss confirm (`main.rs`, `ui/pages/editor.slint`)**: reverted M3d's silent auto-confirm in `prepare_export_options(options, overwrite, explicit_confirm)`; playback mixer mute stays preview-only (never modifies `EDITOR_AUDIO` export selection); Replace confirmation bar displays the real keyframe start (`Starts at … keyframe`) before confirming.
- **Fast-mode keyframe test (`crates/media/tests/composition_export.rs`)**: added `fast_overwrite_starts_at_preceding_keyframe_and_matches_duration_within_one_gop` (real FFmpeg + ffprobe).
- **Backport map (`rel/0.4.0-preview`)**: `main.rs` (`ACTIVE_JOB_OVERWRITE`, `should_reload_editor_after_export`, `prepare_export_options`) applies directly; in the old `editor.slint`, show the keyframe start in the Replace confirmation bar and wire its confirm button to `export-replace`.
- **Verification**: `cargo build --features mpv`, `cargo test` (app), `cargo test -p shadowless-media`, and `cargo test -p shadowless-core-proto --lib` all passed.

---

## Milestone 3f — Explicit Audio-Loss Warning on Replace
- Added `Selection::replace_audio_loss(merge)` in `apps/shadowless-app/src/editor_audio.rs` (same `includes(ordinal)` state as `export(merge)`; `SharedMixer` playback mute never touches `EDITOR_AUDIO`) + 4 unit tests (mute alone, excluded track, merge, explicit confirm flag).
- Wired `editor-replace-loss` into `editor.slint`/`main.slint`/`main.rs`: non-empty loss shows `"This removes: <names>. The original stays in recovery."` with a danger-coloured `Replace anyway` button (`explicit_confirm=true`); empty loss uses normal `Replace` (`explicit_confirm=false`).
- Backport (`rel/0.4.0-preview`): old editor's track toggles already feed `EDITOR_AUDIO` via `audio-row-action`/`audio-merge-changed` → `refresh_editor_audio`; bind `editor-replace-loss` and `export-replace(bool)` on its Replace confirm bar.
- Verification: `cargo build --features mpv` passed; `cargo test` (app) 124 passed, 0 failed.
