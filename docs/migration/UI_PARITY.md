# UI parity matrix (original WPF + Qt -> Slint on the Rust Core)

Strategy (owner, 2026-12-08): PORT FIRST, REDESIGN LATER. Keep the original look and behaviour; no new layouts, no HTML proposals for the main UI,
no arbitrary visual changes. Exceptions already approved: overlay V3 + new notifications. Passive indicator: original variants stay as reference
(`docs/design/legacy-indicators-comparison.html`), owner picks later, never blocks.
Sources: `UI_INVENTORY_WPF.md` (W-ids, 2903 rows, reference = Windows 0.3.4 RC), `UI_INVENTORY_QT.md` (Q-ids, 440 rows, reference = Linux dev/linux-0.3.8).
Rule when both differ: keep the features of both, one coherent presentation (the richer/more refined component wins).
Columns: **Orig** exists in original | **Vis** ported visually (Slint) | **Core** wired to a real Core command/setting | **Test** automated test | **Lin** verified on real Linux | **Win** verified on real Windows.
Legend: `-` no, `part` partial, `yes`, `n/a`. "Drawn but not wired" counts as NOT ported. "Compiled for Windows but never run" is NOT validated.
Owners: **C** = Claude (UI, integration, visual validation), **X** = Codex (Core/backend/platform/tests/packaging). Slint files are split per page so owners never edit the same file.

| # | Component | Inventory | Orig | Vis | Core | Test | Lin | Win | Owner | Core deps / limits |
|---|---|---|---|---|---|---|---|---|---|---|
| U1 | Slint shell: theme tokens (`Theme.xaml`), shared widgets, window frame, navigation, page split of `main.slint` | W main window, Q shell | yes | part (tokens, per-page files, original shell frame 80/52 px + dashboard 1000x608 two-column ported as source; slint-compiler lint OK; NOT visually verified, PENDING after gaming) | n/a | selftest | part | - | C | NEXT: original shell = 1000x608 frame, 80 px header (ring+brand, Capture overlays button, language popup, gear, Done/Cancel, Esc), page area, 52 px footer; dashboard = 2 columns (status card, overlays card, Instant Clip/Recording tiles with context menus, audio chips with volume menus). `SettingsWindow.xaml:150-420` |
| U2 | Dashboard (status, Instant Clip / Recording tiles, quick actions, storage meter, recent clips) | W Dashboard, Q dashboard.cpp | yes | part | part | - | - | - | C | storage stats MISSING (P1) |
| U3 | Clip library (grid/list, thumbnails, game folders, delete/Trash, open folder, context menu, sort/filter) | W Library, Q library.cpp | yes | part | yes | yes | synth | - | C | Windows Recycle Bin / reveal MISSING |
| U4 | Player (transport, seek, volume, multitrack toggles, fullscreen, prev/next, speed) | W Player, Q clip_player.cpp | yes | part | yes | yes | synth | - | C | libmpv on Windows (CI import lib only) |
| U5 | Editor + timeline (trim, split, merge, waveform, thumbnails, track picker, export options) | W Editor+timeline, Q clip editor | yes | part | part | yes | synth | - | C (page) / X (waveform, export API) | waveform, export dest/overwrite, mixdown MISSING |
| U6 | Audio routing / multitrack (tracks, apps, mic, system slot, gains, mute, meters, fallback reason) | W ProcessAudioRouting + Settings audio, Q audio settings | yes | part | part | part | - | - | X (Core + page) | live gain/mute/devices, endpoint+app catalog, meters MISSING (P0) |
| U7 | Settings: general (language, accent/HEX, startup, tray, presence, updates channel) | W Settings general, Q settings_page | yes | written+lint, not run | part | - | - | - | C | persisted locale/accent MISSING (P1) |
| U8 | Settings: capture (source, monitor, GPU, encoder, codec, container, resolution, bitrate, fps, replay length, size limit, output folder) | W capture, Q capture | yes | part | part (Core API DONE 2026-12-08, see CORE_CAPTURE_CONFIG.md; Slint page NOT built against it yet) | - | - | - | X (Core settings + page) / C (shared widgets) | source/monitor catalog, container, bitrate, output root MISSING (P0) |
| U9 | Settings: advanced (audio codec/bitrate, mic boost, fallback modes, diagnostics export, idle compression) | W advanced audio, Q advanced | yes | - | - | - | - | - | X | idle compression policy, diagnostics export MISSING |
| U10 | Shortcuts (list, key capture, conflicts, reset, per-action) | W shortcuts, Q shortcuts | yes | part | yes | yes | part (portal+Hyprland) | - | C | physical keypress validation pending (owner) |
| U11 | Overlay settings + personalisation (indicator, notification style/size/pos, sound, icon colours, HUD) | W overlays/personalisation, Q | yes | yes | yes | yes | synth | - | C | original passive indicator variants kept as reference |
| U12 | Capture overlay editor (layers: image/video/text, order, position, opacity, preview) | W CaptureOverlayEditor, Q overlay_editor.cpp | yes | - | - | - | - | - | X (scene Core API) + C (page) | scene get/validate/apply/persist MISSING (P1) |
| U13 | Overlay V3 + notifications (indicator, toasts A-D, fullscreen menu, gallery) | approved redesign | n/a | yes | yes | yes | synth | - | C | HiDPI integer scale done; real Hyprland/fullscreen/multi-monitor pending |
| U14 | Input overlay (keyboard/mouse/pad layouts, sidecar, player layer, consent, device grant) | Q input_overlay_*, 5 layouts | yes (Linux) | - | - | - | - | n/a | X | input inventory/grant/sidecar API MISSING (P1); evdev access helper |
| U15 | System tray (menu, status icon, active/inactive icons, show/hide, quit) | W Tray, Q desktop entry | yes | - | - | - | - | - | C | per-platform tray (StatusNotifier on Linux, Shell_NotifyIcon on Windows) |
| U16 | Dialogs, startup states, loading/error/empty states (first run, GPU recovery, update prompts, delete confirm, RC banners) | W Native dialogs, Q | yes | part | part | - | - | - | C | |
| U17 | Display identifier + monitor chooser | W DisplayIdentifier | yes | - | - | - | - | - | X (monitor catalog) + C | monitor catalog MISSING |
| U18 | Update flow (check/download/install per distribution) | W/Q Update | yes | - | - | - | - | - | X (Core) + C | per-distribution policy, Store excluded |
| U19 | Icons, assets, motion (ico/svg/png, animation curves, transitions, view enter/leave) | W Theme+Assets, Q resources.qrc | yes | part | n/a | - | synth | - | C | reuse assets as-is (paths in inventories) |
| U20 | i18n (11 languages from WPF dictionaries, Rust-composed strings) | W i18n keys (476) | yes | part (es + 9 imported partial) | n/a | yes | - | - | X (importer, tests) / C (UI) | |
| U21 | Recording + pause (Windows EngineHost parity; Linux done) | W capture lifecycle | yes | yes (Linux) | part | part | part | - | X | Windows EngineHost recording/pause MISSING (P0) |
| U22 | Windows packaging (Core + host + catalog + runtimes), Linux AppImage packaging of the new stack | - | n/a | n/a | n/a | part | - | - | X | licences gate third-party runtimes (LICENSE_DIST.md) |

## Order of work (dependencies, not calendar)
1. **Foundation (C):** theme tokens + shared widgets + split `main.slint` into per-page files (U1, U19). Unblocks parallel page work.
2. **Core P0 (X):** capture config (U8) then audio routing (U6) then Windows recording/pause (U21). One Codex job at a time per worktree; touch `crates/core/**` only.
3. **Pages in parallel after 1:** C = U2 dashboard, U7 general, U15 tray, U16 states, U4/U5 polish; X = U6/U8/U9 pages once their Core API exists (owner of the page file = owner of its Core API).
4. **Then:** U12 scene editor, U14 input overlay, U17, U18, U20 completion, U22.
5. **Validation:** every row stays `-` in Lin/Win until a real run (owner present for capture/physical tests; Windows kit for Win). Update this table with evidence, never with intent.

## Port state by component (gaming-mode session 2026-12-08, branch `m8core-claude`)

Levels, never merged into one: **Written** = source exists · **Lint** = compiles with `slint-build` 1.19.1 only (`slint-compiler` check of `main.slint`; Rust NOT compiled) · **Connected** = wired to Core/Rust handlers · **Validated** = run and looked at / tested (nothing in this table is validated yet).

| Component (original source) | Written | Lint | Connected | Validated | Notes |
|---|---|---|---|---|---|
| Shell frame: 80 px header, 52 px footer (`SettingsWindow.xaml:150-420`) | yes | yes | yes (nav) | no | Esc key handling not yet |
| Dashboard 1000x608 two columns, status/overlay cards, mode tiles + menus, audio chips + volume popup | yes | yes | part | no | audio chips local state only (m9aud API pending); codec/fps/disk/folder/hotkey text not yet fed from Core |
| Language popup (11 languages, `Localization.cs`) | yes | yes | yes (Rust `language.rs`, persisted in `$XDG_CONFIG_HOME/shadowless-dev/ui-language`: dev channel never writes the stable `Shadowless` dir) | no | Rust parses (rustfmt) but is not type-checked; `en` catalog added |
| Translations: 11 WPF dictionaries -> gettext (`tools/wpf-strings-to-po.py`) | yes | n/a | n/a | no | 410-560 msgids per language; `.po` compile happens in `cargo build` (not run). New UI uses the WPF English text as msgid |
| About popup (GitHub, report bug, feature, version, AI note) | yes | yes | part | no | links open via `open-link` callback: Rust handler NOT written yet; update check is a stub |
| Delete confirmation dialog + notice banner + saving overlay | yes | yes | part (delete via confirm) | no | banner/saving not fed yet except editor-busy |
| Settings page: Replay / Video / Audio / Storage / Hotkeys / Appearance sections (original 460 px column) | yes | yes | part | no | rows without a Core key (warn game, source, bitrate, resolution, GPU, boost, track mode, audio codec, folder) are shown disabled |
| Cancel/Done semantics (staging, unsaved bar, queue drained one command at a time) | yes | yes (Slint) | yes (Rust `staging.rs`) | no | partial rejection: each Core error is collected and shown once when the batch ends (banner + error text), Core's settings echo restores the real values; if a command cannot even be queued the batch stalls until the next Done (known gap). `staging.rs` unit test written, not run |
| Capture overlays page (layers, properties, preview) | yes | yes | no | no | scene Core API missing (U12) |
| Player: transport, tracks, help popup, speed feedback | yes | yes | part | no | prev/next/speed not handled by `player.rs`; mpv margins changed (124 px top, 242 px bottom) |
| Editor: output-settings popup | yes (`player-parts.slint`) | yes | no | no | not embedded in the editor page yet; editor page still the prototype (merge audio, overwrite, sidebar filters missing) |
| Animations: popup/dialog fades, unsaved-bar slide, ring spin, hover transitions | part | yes | n/a | no | original window shake, view enter/leave, list item tray slide still missing |
| Accent switching (mint/blue/violet/rose/amber palettes from `ThemeManager.cs`) | yes | yes | yes (`icon` setting -> `Theme.accent-name`) | no | custom HEX accent missing |

Not ported yet: tray (U15), display identifier (U17), update flow (U18), library filters/sidebar, overwrite confirm, process-audio routing window, notification windows beyond V3.

Stabilisation review (same session): translation keys audited against the WPF English texts (all `@tr` strings now exist in the catalogs or equal English); Slint/Rust contract checked by reading (callbacks `stage-setting/stage-audio/commit-settings/discard-settings/set-language/open-link` all have Rust handlers; `check-updates`, `open-overlays` content and `has-previous/next/speed` are unhandled on purpose). mpv geometry: header 80 + player header 44 top, transport 190 + footer 52 bottom, constants in `player.rs` (to become page-reported before the editor, see `UI_EDITOR_INVENTORY.md` section 4). Nothing here is validated.

## Real-app validation (2026-12-08, headless sway, screenshots of the real binary)
Validated visually: dashboard, settings (replay section), capture overlays page, player chrome (header, transport, track row). Fixed from those captures: page area did not clip (settings ran under the header) and pages took the full window height (player transport fell under the footer).
NOT validated: video frames inside the player (this compositor draws only the first frame, so mpv output and live interaction cannot be observed; mpv itself opens and decodes the clip), clicks/popups/animations (agent-gui input does not reach the Slint window), side-by-side with the WPF/Qt originals (no Windows here; compared against the XAML/Qt sources only). Wired and compiled, not exercised: previous/next replay and speed (WPF steps 0.25-2x). Use `SHADOWLESS_DEBUG_PAGE=settings|overlays|player:<clip>` for screenshots.

## 2026-12-08 DUO round (branch `duo/indi-claude`, not merged)
| Component | Written | Compiled | Connected | Validated | Notes |
|---|---|---|---|---|---|
| Overlay indicator (WPF 0.3.1 port; ring = Replay, centre = Recording; saved/error bare glyph; marker diamond; paused bars) | yes | yes | yes (events `replay`, `recording`, `config.paused`, `saving`, `clip-saved`, `marker-added`, toast `error`) | **yes, real overlay in headless sway (dark bg)**: replay -> +rec -> pause -> resume -> marker -> saved -> error, each reverts to the CURRENT effective state; offscreen contact sheet on light/dark/synthetic-gameplay backgrounds (static frames; the harness fake clock does not advance animations). NOT validated: real compositor, real game, owner's eyes (design review pending: `docs/design/recording-markers-design.html`) | |
| Editor Timeline (thumbs, selection, playhead, marker diamonds, click/drag) | yes | yes | UI-only (playhead local; no mpv seek) | no | `ui/editor/timeline.slint` |
| MarkerList (navigate, add, rename, delete, export button, embedded-chapters badge) + keyboard map (Space, arrows, M, [ ], Esc) | yes | yes | working copy only; Core `markers`/chapters not wired | unit tests of helpers only | `ui/editor/marker-list.slint`, `src/editor_markers.rs` |
| SaveDialog (new / replace / insufficient-space) + RecoveryPanel + editor "Save changes…" / "Previous versions" | yes | yes | save-as-new -> existing `export-trim`; replace + recovery NOT connected (Codex job `recstore`) | no | |
| Still missing from the original editor: waveform rows, output-settings popup wiring, overwrite confirm wiring, mpv<->timeline, volume/speed, fullscreen bar | | | | | see UI_EDITOR_INVENTORY.md |

### DUO round 2 (2026-12-08)
Editor now connected to Core for Replace original and the recovery panel; timeline zoom, speed/volume/mute, interval readout; real-input validation harness (`tools/dev/vinput`). Original editor has NO keyboard shortcuts for trim limits (only Space, Left/Right 5 s, Up/Down speed, +/- volume, F, Esc): limits are set by dragging the handles, as implemented. Still missing vs original: fullscreen, previous/next clip inside the editor, sidebar filters. Details and evidence in HANDOFF.md.
