# Clip editor: original inventory and contracts (U4/U5)

Source of truth: `src/Shadowless/ClipEditorWindow.xaml` (1158 lines) + `.xaml.cs` (3468) and `ReplayLibrary.cs` (WPF); the Qt app has **no** editor (only `clip_player.cpp` + `library.cpp`). Prepared in gaming mode: inventory and contracts only, no editor code written, because the previous port (shell, settings, player) is still unvalidated.

## 1. Original components (WPF) and where they go in Slint

| Original element | Behaviour (source) | Slint component (module) | State |
|---|---|---|---|
| Header: trim/preview icon, title, clip name, help button | `EditorHeader`, `PlayerHelpPopup` | `pages/editor.slint` header + `player-parts.slint PlayerHelpPopup` | help popup written (lint only) |
| Preview surface + loading overlay + click to play/pause + wheel volume | `PreviewSurface`, `PreviewLoadingOverlay`, `:579-607` | shared `VideoSurface` (libmpv margin contract, see section 3) | not written |
| Playback bar: prev/next replay, play, time, volume, speed, fullscreen | `NormalPlaybackBar`, `:1559-1620`, `:2855-2940` | `PlayerPage` transport (written) + fullscreen bar | transport written; fullscreen not |
| Fullscreen control bar with 2.4 s auto-hide, speed feedback | `FullscreenControlBar`, `:2438-2630` | `FullscreenBar` + `SpeedFeedback` (written) | not connected |
| Range timeline: thumbnail strip, left/right shade, selection border, start/end thumbs, playhead, click-to-seek, time labels | `RangeTimeline`, `:1654-1750`, `:1911-1950` | `Timeline` (custom, TouchArea drags, pixel<->seconds helpers) | not written (prototype has two sliders) |
| Timeline thumbnails | `GetTimelineThumbnailsAsync` | `Image` strip fed by Core `thumb` (8 images today) | works through `worker::THUMBS` |
| Audio track rows with waveform, toggle keep/drop, count badge, scroll | `AudioTrackRows`, `:1374-1470` | `AudioTrackRow` (label, waveform image, toggle) | rows without waveform exist (prototype) |
| Merge audio tracks checkbox | `MergeAudioCheckBox`, `:2074` | row in `OutputSettingsPopup` / actions panel | popup written; Core support missing |
| Status panel, clip info (codec, size), range duration | `EditorStatusPanel`, `:1951` | `ClipInfo` text block | partial |
| Actions: output settings, Cancel, Overwrite, Save trimmed copy, Export as | `EditorActionButtons`, `:2084-2350` | `EditorActions` + `ConfirmDialog` (written) + `SavingOverlay` (written) | partial |
| Output settings popup: video codec, audio codec, resolution, bitrate, reset | `OutputSettingsPopup`, `:3082-3270` | `OutputSettingsPopup` (written, not embedded) | Core support missing |
| Overwrite confirmation (original replaced; message differs when audio merged) | `OverwriteConfirmOverlay`, `:2226-2350` | `ConfirmDialog` | Core support missing |
| Sidebar: recent replays list, game filter, recording-mode filter, select all / delete selected, per-item delete | `RecentReplaySidebar`, `:188-570` | `ReplaySidebar` (list + two `DarkCombo` filters) | not written; list data = Core library |
| Prev/next replay navigation inside the editor | `:352-405` | transport buttons (written, need `has-previous/next`) | not connected |
| Keyboard: Space, Left/Right (5 s), Up/Down (speed), +/- (volume), F (fullscreen), Esc (layered close) | `Window_PreviewKeyDown :2743-2855` | `FocusScope` in editor/player page | not written |
| Animations: loading overlay fade, popup fades, speed feedback fade, fullscreen bar fade, saving backdrop | various | `animate` blocks | fades in written parts |
| "Filters" | sidebar game / mode filters only (no video filters exist in the original) | `ReplaySidebar` | not written |

## 2. Core/Rust capabilities that already exist (reuse, do not duplicate)

`crates/client` + `apps/shadowless-app/src/worker.rs`: `probe` (duration, audio tracks with index/label), `thumb` (JPEG at ms), `trim_mode` (fast keyframe / precise re-encode, track subset or none, result is a **new file**), `merge` (2-16 clips), `cancel-trim`, `delete` (to Trash), clip listing. Progress arrives as `EditorUpdate::Progress/Done/Failed`. The page contract (`editor-*` properties in `main.slint`) already carries start/end, tracks, precise, busy, progress, thumbs.

## 3. Missing APIs (Core, owner X unless noted) — needed for fidelity

| Need | Original | Proposed Core command / event | Priority |
|---|---|---|---|
| ~~Overwrite original with the trimmed result~~ DONE (CORE_EDITOR_API.md) (atomic replace, sharing-violation message) | `TrimOverwriteAsync`, `IsSharingViolation` | `trim ... overwrite` (write temp, fsync, rename; error `InUse`) | P1 |
| Export with output settings (video codec, audio codec, resolution, bitrate) | `ExportTranscodedAsync` | `export <name> <start> <end> <tracks> vcodec= acodec= res= kbps= [merge]` | P1 |
| Merge selected audio tracks into one | `MergeAudioTracks:true` | `merge_audio` flag on trim/export | P1 |
| Video stream info (codec, w, h, bitrate) for the "Current · {0}" option values and clip info | `GetVideoInfoAsync` | extend `probe` reply (already JSON) with `video{codec,width,height,bitrate_kbps}` | P1 |
| Audio waveform image per track | `GetAudioWaveformAsync` | `waveform <name> <track> <width>` -> cached PNG path (like `thumb`) | P2 |
| Preview proxy for non-seekable formats | `GetPreviewProxyAsync` | only if libmpv cannot play the clip directly: not needed on Linux (libmpv plays the file) | P3 |
| Per-clip metadata for sidebar filters (game, recording mode) | `ReplayClip.RecordingMode`, game folder | add `game`, `mode` columns to the clip list reply (mode from `Recording_` prefix, game from folder) | P2 |

UI-side (owner C, no Core change): timeline component, fullscreen bar, keyboard map, sidebar, wiring of existing popups, playback volume persistence (original stores volume), speed steps (`ChangePlaybackSpeed`) in `player.rs` through mpv `speed`.

## 4. mpv geometry contract (shell + player)

mpv draws under a transparent page area. Margins (ratio of window size, `video-margin-ratio-*`): left 0; top = (80 shell header + 44 player header) / h; bottom = (190 transport + 52 footer) / h. The editor page needs its own contract: timeline + audio rows are taller than the player transport, so the bottom margin must come from a Slint property (`video-margin-bottom`) the page reports and `player.rs` reads, instead of constants. Not implemented; required before the editor.

## 5. Proposed order after gaming-mode (smallest verified steps first)

1. Validate shell/settings/player on the real build (integration round). 2. `video-margin-*` as page-reported properties. 3. `Timeline` component + keyboard map using only existing `probe`/`thumb`/`trim_mode`. 4. Sidebar with filters (needs clip list metadata). 5. Core: `probe` video info, then overwrite, then export + merge-audio. 6. Output settings popup + overwrite dialog wiring. 7. Waveforms. 8. Fullscreen bar.
