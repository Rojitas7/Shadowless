# Editor redesign: architecture and phased plan (planning only, nothing implemented)

Baseline: `dev/0.4.0-unified` 7602c6b (code e8c2ab7, CI c537a8e green, installed bundle e8c2ab7). Written 2026-12-08.
This plan keeps the owner's decisions; it adds no requirement that is not in the sources below.

## 1. Sources of the requirements (nothing invented)
- Owner redesign list (HANDOFF "Future redesign ideas"): side gallery, larger central preview, collapsible side marker panel, bottom timeline with multitrack waveform, main controls without vertical scroll, recovery thumbnails + duration, resizable panels.
- Identity (approved, `proposal-0.4.0.html`, `Theme.xaml` port in `ui/theme.slint`): charcoal `#141719` + lavender `#B69AF7` accent (accent switchable by the existing Appearance setting), compact controls, no sidebar app shell: the original window is 1000x608 with an 80 px header and a 52 px footer. NO generic dashboard styling.
- Original editor behaviour (`UI_EDITOR_INVENTORY.md`, WPF `ClipEditorWindow.xaml`): recent-replays sidebar with game/mode filters, prev/next, fullscreen bar (2.4 s auto-hide), keyboard map, range timeline with thumbnails, audio rows with waveform.
- Marker/recovery UX (`recording-markers-design.html` section 3 and 7): lavender diamond = manual marker, grey = automatic; click jumps, "Previous versions (n)" opens the recovery panel filtered by clip.
- Owner gates: port-first fidelity; physical validation of the installed bundle is pending and may change priorities.

## 2. Current architecture (inspected)
- `ui/pages/editor.slint` (232 lines): ONE `Flickable` column: a fixed 200 px transparent strip (libmpv draws under it), title, Card with `Timeline`, a control row of text buttons, readout, marker list, precise switch, video info, one row per audio track (36 px), output settings row, Save/Cancel, status, recovery button, back button. Everything below the strip scrolls; the video is ~200 px high. Evidence: capture `captures-20261208-duo/editor-real-themed.png` (page cut off at the marker list).
- `ui/editor/timeline.slint` (137 lines): thumbnail strip (8 overview + zoom-aware detail tiles), shade, selection border, start/end thumbs, playhead, marker diamonds + hit areas, zoom 1-64 (ctrl+wheel, pan), drag state machine (start/end/seek). Fixed height 92 px. Per-track waveform is NOT in it: tracks are separate rows in `editor.slint` and re-draw their own range shade/playhead using the page's `editor-*-ms` (so zoom and pan do not apply to the waveforms: they always show the whole clip).
- Video geometry: `player.rs:176-185` hard-codes the editor video rectangle (`80 px` header, `220 px` strip) as `video-margin-ratio-*` of the window size, cached on (w, h, on_editor). The Slint page and Rust must agree on the numbers by convention.
- Page contract: `main.slint:275-330` forwards ~45 properties/callbacks to `EditorPage`. Rust side (`main.rs`, `worker.rs`, `media_jobs.rs`, `player.rs`) only knows property/callback names, not layout.
- Reusable, layout-independent: `controls.slint` (FitButton, AccentCheck, LabeledSwitch, IconButton...), `settings-controls.slint` (DarkCombo), `widgets.slint` (Card, Chip, Detail), `editor/marker-list.slint`, `editor/save-dialog.slint`, `recovery/recovery-panel.slint`, `popups.slint` (ConfirmDialog, OutputSettingsPopup, SavingOverlay, SpeedFeedback), `icons.slint`, `theme.slint`, `tr.slint`.

## 3. Must remain unchanged (logic) and must keep working (features)
Logic that is NOT part of the redesign (touch only through its existing interface):
`media_jobs.rs` (+ its 10 tests), `worker.rs`, the request-id/generation rules in `main.rs` (`CLIP_GENERATION`, `current_editor_request`), the player lifecycle (tick guard that stops mpv when the page is not editor/player, `pending` load/seek clearing, render-notifier consumption), `staging.rs`, all Core/client/media crates.
Features that need a regression check after every phase: play/pause (click on video, Space), seek (click/drag timeline, Left/Right 5 s, coalesced <= 1 per 40 ms), speed 0.25-2x (Up/Down), volume/mute (+/-), prev/next clip (buttons, PageUp/PageDown), fullscreen (F, Esc exits, Esc otherwise leaves), trim start/end drag with 500 ms minimum, timeline zoom x1-64 (ctrl+wheel, +/-/Fit, pan, follow playhead) with debounced detail tiles, markers (add at playhead `M`, previous/next `[` `]`, rename, delete, export, embedded-chapters badge, hidden for plain Replay clips), audio track keep/drop (absolute ffmpeg stream indexes), merge audio, precise cut, output settings (vcodec/acodec/height/kbps), Save changes -> space pre-flight -> Replace/new, busy/progress/Cancel, "Previous versions (n)" -> Restore / Save copy / Delete, leaving the editor by Back/header X/Esc stops audio, status/error text.

## 4. Target architecture
Page area (between the 80 px header and 52 px footer) becomes three regions, no page-level scrolling:
```
+--------------------------------------------------------------------+
| shell header (unchanged)                                           |
+----------+----------------------------------------+----------------+
| gallery  |  VIDEO (transparent hole, libmpv)      | markers panel  |
| rail     |                                        | (collapsible)  |
| (collaps-|                                        |  Markers /     |
|  ible)   +----------------------------------------+  Versions      |
|          | transport: play ‹ › time speed vol  FS |                |
+----------+----------------------------------------+----------------+
| bottom dock: ruler+zoom | video-thumb strip with trim handles       |
|              audio lanes (label+keep toggle | waveform) x N         |
|              actions: Precise cut · Output settings · Save changes… |
+--------------------------------------------------------------------+
| shell footer (unchanged)                                           |
+--------------------------------------------------------------------+
```
Key design points:
1. **Video-rect contract (prerequisite, phase 0):** `EditorPage` exports `out property <length> video-x/y/w/h` (the transparent hole, window coordinates); Rust converts them to `video-margin-ratio-*`. Replaces the hard-coded 80/220 so panel collapse/resizing and any later layout change need no Rust edits. The margin cache key must include the rectangle. Fullscreen = margins 0 (current behaviour). Pure function `margins(rect, window) -> [f64;4]` is unit-testable.
2. **One timeline view state:** zoom/view-start live once in the dock; the thumb strip AND every audio lane use the same x-mapping (`px(ms)`), so waveforms pan and zoom with the strip. Lanes get the range shade, playhead and marker hairlines from the same source. The current per-row duplicated shade/playhead code is deleted.
3. **Lane = gutter (name, keep toggle, mute badge) + waveform.** Waveform picture stays the cached whole-clip Core image (no Core change); at zoom it is cropped/stretched like the overview thumbs. A windowed waveform request (like detail thumbs) is an OPTIONAL later phase, only if the stretched waveform looks wrong at high zoom.
4. **Lanes area is bounded** (max ~35 % of page height) and scrolls internally if there are more tracks than fit; the page itself never scrolls. (Decision D2.)
5. **Panels:** gallery rail (left) and marker/versions panel (right) collapse with 160-200 ms ease-out width animation (not on keyboard toggles: instant); resizable by a drag handle with min/max; sizes kept for the session (persistence = decision D3).
6. **Gallery rail:** compact list of the library with thumbnails + name + duration + game/mode chips, same filters as the library page, current clip highlighted; click = open (same path as ‹ ›). Thumbnails come lazily from Core `thumb` through the existing bounded job slots (new request kind uses the same `media_jobs` acquire/obsolete rules).
7. **Recovery history:** thumbnail + duration per entry (needs Core to return duration/thumb for store entries).
8. **Fullscreen:** keep the window fullscreen toggle and add the original's control bar with 2.4 s auto-hide and speed feedback (components exist: `SpeedFeedback`).
9. **Motion** (Emil principles, Slint `animate`): none on keyboard-driven actions; panel/popup 150-250 ms ease-out, exit faster than enter; no motion for scrubbing/zoom; nothing animates from scale 0.
10. Page contract (properties/callbacks) stays as is, only additions (video-rect, panel sizes) -> `main.slint` forwarding and Rust change minimally.

## 5. Phases, ownership, checks
Rule: one owner per file. Claude is the sole owner of `editor.slint`, `timeline.slint`, `main.slint`, `main.rs`, `player.rs`, `worker.rs`. Codex tasks live in isolated worktrees (one slug each), only on files listed, and never run builds of bundles or touch the installed bundle.

| # | Phase | Owner | Files | Done when |
|---|---|---|---|---|
| 0 | Video-rect contract + margins fn + unit test; no visual change except video rectangle taken from the page | Claude | `editor.slint` (exports), `main.slint`, `player.rs` | Same pixels as today at 1100x700; margins test passes; lifecycle loops (open/close x8, seek+leave) still `bad 0` |
| 1 | Layout skeleton: video / transport row / bottom dock / right panel / left rail placeholders; delete page `Flickable`; move marker list and recovery button into the right panel; actions into the dock | Claude | `editor.slint`, new `editor/transport.slint`, `editor/dock.slint` | No scrolling at 1000x608; every feature in section 3 reachable; keyboard map identical |
| 2 | Unified timeline + audio lanes sharing one view state | Claude | `timeline.slint`, new `editor/lanes.slint` | Zoom/pan moves waveforms with thumbs; trim handles and shade correct on every lane; drag/zoom feel unchanged (no extra worker calls beyond today's) |
| 3a | Gallery rail component (list, thumbs, filters, selection) | Codex | new `ui/editor/gallery.slint`, new `src/gallery_thumbs.rs` (additive, built on `media_jobs`), unit tests with `Fake` source | Component compiles standalone; thumbnail jobs bounded by the same 2 slots, stale results rejected by request id; tests deterministic. Claude wires 1 import + 1 line in `main.rs`/`editor.slint` |
| 3b | Recovery entries with thumbnail + duration | Codex | `crates/core/src/ipc/media.rs`, `crates/client/src/lib.rs`, `ui/recovery/recovery-panel.slint` (+ Core tests) | New fields backward-compatible (old client still parses); store never modified by listing; tests for missing/unreadable entries |
| 4 | Resizable/collapsible panels, fullscreen control bar, motion polish, tooltips for icon-only buttons | Claude | `editor.slint`, `dock.slint`, new `editor/splitter.slint`, `popups.slint` | Criteria in section 6; instant on keyboard toggles |
| 5 | Optional: windowed waveform request for high zoom | Codex (Core `waveform` range) + Claude (consume) | only if needed after owner testing | Decision D4 |
| 6 | Integration, captures at 3 sizes, perf baseline vs release baseline, Codex read-only review of the diff, bundle + CI | Claude (Codex review) | none new | Section 6/7 all green |

Parallelism: phases 0-2 are sequential (shared files). 3a and 3b can run in parallel with them (disjoint files, additive interfaces) once phase 0 lands, because both consume only the existing page contract. Codex quota is at ~37 %: launch 3b first (Core-heavy, mechanical), 3a second; Claude never waits (phases 1-2 are Claude's queue).

## 6. Visual acceptance criteria (measured on headless-sway captures; real GPU later by the owner)
Sizes: 1000x608 (original frame), 1100x700 (harness), 1920x1080, 2560x1080 (21:9).
- Video area >= 50 % of page-area height and >= 60 % of page-area width at 1100x700 (today ~200/568 = 35 % high); bigger at larger sizes; letterboxed by libmpv, never stretched.
- No vertical scrollbar/clipped control at any size >= 1000x608 with up to 3 audio tracks and markers visible; with >3 tracks only the lanes area scrolls.
- Timeline strip >= 48 px high, lanes >= 28 px each, trim handles hit target >= 18 px wide (today 18 px), playhead continuous through strip and lanes.
- Palette only from `Theme` tokens (no new colours); lavender used for selection/playhead handles/manual markers exactly as today; grey for automatic markers; disabled controls at the existing opacity.
- Collapsing a panel gives its width to the video within 250 ms with no flicker of the video surface; resizing the window and panels keeps libmpv aligned with the hole (pixel check: hole edges vs video letterbox).
- Text >= 11 px, no truncation of the clip name without ellipsis, all labels translated (`@tr`).
- Captures to compare before/after stored under `~/.local/share/dev-artifacts/shadowless/captures-<date>-editor/`.

## 7. Regression checks (every phase unless stated)
- `cargo test --workspace` + app tests incl. the 10 `media_jobs` tests (unchanged) and the new margins test; clippy no errors; `cargo check --target x86_64-pc-windows-msvc`.
- Private-sway harness (`ui-session.sh` via `unshare -rm`): open/close x8 loops, seek+leave x4, Back / header X / ‹ › clip switching, with `SHADOWLESS_TRACE_PLAYER=1` and `chk.py` -> `bad 0`.
- Real-input scenarios: click-seek, trim drag, zoom, add/rename/delete marker, mute/volume, Save changes -> Replace -> Previous versions -> Restore.
- Perf vs release baseline (library 189 MB, editor 414 MB, worker block 60 ms on the 1 h/2-track fixture): no regression > 10 % RSS, no worker call per frame; resize/drag must not trigger more than the current debounced requests.
- Process rules: no push of docs-only commits; installed bundle untouched until owner approves a new build; rollback bundle kept.

## 8. Decisions needed from the owner (none blocks phase 0-2)
D1 gallery default open/closed (WPF: open); D2 lanes: internal scroll vs. fixed cap of visible tracks; D3 panel sizes persisted across sessions (settings file) or per session; D4 windowed high-zoom waveform now or after testing; D5 does the editor keep the shell header/footer in non-fullscreen mode (default: yes, as today). Defaults above apply if the owner says nothing.

## 9. Risks
libmpv rectangle vs Slint layout drift on resize (mitigated by the single exported rect + capture check); Slint animations on a window with a GL video underlay can force full-window redraws (measure CPU during panel animation, drop animation if > current idle+X); thumbnail load of the gallery on large libraries (bounded slots, lazy visible-only, cap); `Flickable` removal changes focus handling for the editor `FocusScope` (keep the key map test list in section 3).

## 10. Phase 0 contracts (approved direction 2026-12-08; binding for parallel tasks)
**Approved scope changes:** M1 (bounded Core-busy handling, priorities) in Phase 0; M3 (debounce identity) before the gallery; game filter selected by identity; M2 evaluated during the redesign; M4/M5/Windows-path findings stay in the backlog.

**C1 Video rectangle.** `EditorPage` exposes `out property <length> video-x, video-y, video-w, video-h` = the transparent hole in WINDOW logical coordinates (`absolute-position` of the hole element). Rust: `fn video_margins(x,y,w,h, win_w,win_h) -> [f64;4]` (left, right, top, bottom ratios of the LOGICAL window size, clamped to 0..1; unit-tested); the margin cache key includes the rectangle. Fullscreen = all zero. Player page keeps its own constants.
**C2 Shared timeline state.** Global `TimelineView` in `ui/editor/view.slint`: `duration-ms`, `zoom` (1..64), `view-start-ms`, `out span-ms`, pure `px(ms, x0, w)` / `ms-at(px, x0, w)` / `clamp-start`. The thumb strip, trim handles, markers, playhead and every audio lane use ONLY these (no per-component copies). The editor has one instance, so a global is safe.
**C3 Gallery <-> editor.** Gallery is a dumb view: `in [GalleryItem] items` (`name, title, duration, game, mode, thumb: image, current: bool`), `in bool busy`, `callback pick(string name)`, `callback visible-range(int first, int last)` (drives lazy thumbnails). It shows the library's already filtered list (same `ALL_CLIPS` filters as the library page; no second filter state). `pick` goes through the SAME path as ‹ › (`on_open_editor`), which bumps `CLIP_GENERATION`.
**C4 Thumbnail requests (process-wide).** Core keeps ONE slot per media kind, global across connections. The app therefore serialises thumbnail RPCs through one gate with two priorities: `Editor` (overview + detail) always before `Gallery`; gallery requests: visible range only, <= 12 pending, newest wins (older pending are dropped, never queued unboundedly), cancelled by a `GALLERY_GENERATION` bump (list/filter change, editor close). A Core "already being generated" reply is retried a bounded number of times (<= 5, 40 ms doubling, only while the job is current) via an injected backoff so tests need no sleeps; exhausted retries degrade that item only (no strip abort).
**C5 Recovery preview.** Additive: entries gain `duration_ms` and a lazily generated thumbnail through a new Core request (listing stays fast, never modifies the store, old clients keep parsing). Component shows thumbnail + duration + existing fields. The worker command that asks for previews is wired by Claude after delivery (worker.rs stays Claude-owned); the task documents the exact client API.
**C6 File ownership (one owner per file, no concurrent edits):**
- Claude: `ui/pages/editor.slint`, `ui/editor/timeline.slint`, new `ui/editor/{view,transport,dock,lanes,splitter}.slint`, `ui/main.slint`, `src/main.rs`, `src/player.rs`, `src/worker.rs`, `ui/types.slint` (except RecoveryEntry), `ui/icons.slint`.
- Codex `mediafix` (M1 core): `src/media_jobs.rs` only (gate, priorities, bounded retry, tests). No other file.
- Codex `recprev`: `crates/core/src/ipc/media.rs` (+ `crates/core/src/ipc/tests.rs`), `crates/client/src/lib.rs`, `ui/recovery/recovery-panel.slint`, `src/recovery_ui.rs`, `RecoveryEntry` in `ui/types.slint`, docs `CORE_RECOVERY_STORE.md`.
- Codex `gallery` (after `mediafix` is merged): new `ui/editor/gallery.slint`, new `src/gallery_thumbs.rs`. Claude wires one `mod` line, the import and the placement.
