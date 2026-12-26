# Worker B Report — Main Player, Shared Mixer, Quick Editor Foundation (0.4.1)

## 1. Inventory (with evidence)
- **Current Slint Main Player** (`apps/shadowless-app/ui/pages/player.slint:15-292`):
  - Full-bleed libmpv video hole with rounded corner mask, auto-hiding bottom gradient transport, keyboard shortcuts (`Space`, `F`, `Left`/`Right`, `Up`/`Down`, `E`), input HUD overlay, and a bespoke mixer popup (`player.slint:232-287`) using `Solo` checkboxes and `- / + dB` steppers.
- **Current Slint Quick Editor** (`apps/shadowless-app/ui/pages/editor.slint:12-400`):
  - Stacked vertical layout with centered preview, `Trim clip` strip with zoom gutter, collapsible `Audio tracks` cards/lanes (`ui/editor/lanes.slint`), and bottom `Save trimmed copy` footer.
- **Legacy Qt Main Player** (`linux/ui/clip_player.cpp:178-259`):
  - Header with Back icon button, title, `Edit clip` toggle (`clip_player.cpp:183-187, 219`).
  - Large preview (`m_video`, min 320×200) with centered transport cluster (`clip_player.cpp:205-223`): time on left (`220 px`), centered `Previous` / `-5s` / accent `Play/Pause` (`34×34`) / `+5s` / `Next`, utilities on right (`Speed`, `Mute`, `Volume`, `Fullscreen`).
- **Legacy WPF Player/Editor** (`src/Shadowless/ClipEditorWindow.xaml:8-120`):
  - Landscape `900×790` (min `760×520`) dark window (`BgWindowBrush`, `AccentBrush`, `CornerRadius="8"`).

## 2. Reused Code
- `crates/media/src/audio_layout.rs` (`AudioLayout`, `LayoutGroup`, `LayoutStream`) via `shadowless_client`.
- `apps/shadowless-app/ui/controls.slint` (`AccentSlider`, `IconButton`, `FitButton`, `AccentButton`, `SubtleButton`), `ui/theme.slint`, `ui/icons.slint`, `ui/tr.slint`, `ui/editor/timeline.slint`, `ui/editor/transport.slint`.
- No new Cargo dependencies added.

## 3. What Changed
- **Shared Mixer (Task 2)**:
  - Added `apps/shadowless-app/src/mixer.rs`: pure-Rust `SharedMixer`, `MixerGroupId` (canonical order `Game`, `Chat`, `Music`, `PC`, `Microphone`), `AudioLayoutSource` trait with RC16 2-track / legacy 1-track fallback, `master * group * child` gain math, mute inheritance preserving child state, `needs_limiter()`, and 5 unit tests.
  - Added `apps/shadowless-app/ui/mixer.slint`: shared `AudioMixer` Slint component + `SharedMixerRow` struct (≥ 32 px hit targets, limiter badge, independently scrollable).
  - Registered `mod mixer;` in `apps/shadowless-app/src/main.rs`.
- **Non-Destructive Composition & FFmpeg Export Plan (Task 5)**:
  - Added `crates/media/src/composition.rs` (exported from `crates/media/src/lib.rs`): `ImportedAudioItem`, `AudioComposition` (add/move/trim/volume/mute/fades/remove), `build_export_plan` generating FFmpeg args (`atrim`, `volume`, `afade`, `adelay`, `amix`, `alimiter`, `-c:v copy` when allowed, overwrite protection), and 3 unit tests.
- **Quick Editor Layout (Task 4)**:
  - Updated `apps/shadowless-app/ui/pages/editor.slint`: landscape body (large preview left + 264 px `AudioMixer` right), header with `Compose`/`Trim` toggle (Trim default) + `Export` button, full-width `Timeline` below, removed recorded-audio movable lanes, added Compose-mode imported audio lane (`ImportedAudioRow`).
- **Main Player (Task 3)**:
  - Updated `apps/shadowless-app/ui/pages/player.slint`: restored legacy centered transport cluster (`Previous`, `-5s`, `Play/Pause`, `+5s`, `Next`) and wired the shared `AudioMixer` component into the player's floating mixer drawer.
- **Design Docs**:
  - Added `docs/design/MIXER_INTERFACE_041.md` (with `## Recorded audio layout` placeholder for Worker A).
  - Added `docs/design/QUICK_EDITOR_041.md` (including mpv synchronized preview approach).

## 4. Tests Run & Results
- `RUSTUP_TOOLCHAIN=stable cargo test -p shadowless-media --lib` → **45 passed, 0 failed** (42 existing + 3 new `composition::tests`).
- `RUSTUP_TOOLCHAIN=stable cargo test --manifest-path apps/shadowless-app/Cargo.toml --bin shadowless-app mixer::tests` → **5 passed, 0 failed**.
- `RUSTUP_TOOLCHAIN=stable cargo check --manifest-path apps/shadowless-app/Cargo.toml` → verifies Slint compilation of `mixer.slint`, `editor.slint`, and `player.slint`.

## 5. Open Decisions & Requests
- **Requests to Worker A (`aud041`)**: Populate `## Recorded audio layout` in `docs/design/MIXER_INTERFACE_041.md` with the final container/sidecar layout contract so `AudioLayoutSource` can read it directly.
- **Requests to Opus**: Wire `SharedMixer` + `AudioComposition` callbacks in `apps/shadowless-app/src/main.rs` / `player.rs` (live mpv `lavfi-complex` preview and file picker for `+ Add audio`) once Worker A's layout contract is merged.
