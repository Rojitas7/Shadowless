# Phase 1 UI prototype benchmarks (2026-12-07)

## Valid measurements (supersede everything below the "Historical" heading)

Setup: both prototypes **release builds**, same synthetic 1920x1080 60 fps H.264 clip set (`prototypes/bench/make_fixtures.sh`), same scripted scenario (library 0-2 s -> player 2-7 s -> audio page), same 1280x720 headless sway, `AGENT_GUI_GPU=1` = **real GPU (NVIDIA GTX 1650 via GLES 3.2, confirmed in mpv log `GL_RENDERER`)**, mpv `hwdec=auto-safe` = **nvdec confirmed** (`hwdec-current`) in both. Overlay window disabled in both (`SHADOWLESS_NO_OVERLAY=1`). Sampled externally (`prototypes/bench/sample.py`), 5 runs each, median [min-max]. dVRAM = system-wide VRAM minus pre-launch, so it includes ~100 MiB noise from the user's live session and compositor.

| Phase | Qt Quick + MpvQt | Slint (femtovg) + libmpv GL underlay |
|---|---|---|
| Library, 1.5 s (startup) PSS / CPU% | 244 MB / 43% | 204 MB / 20% |
| Playing 4.5-6.5 s PSS | 311 MB | 275 MB |
| Playing CPU% (1 core = 100) | 6-7 | 5-8 |
| Playing dVRAM | ~296 MiB | ~281 MiB |
| After stop (9.5 s) PSS / dVRAM | 275 MB / ~15 MiB (released) | 250 MB / ~281 MiB (**not released**) |
| Dropped frames over ~4 s of 60 fps | 13 (every run) | 0-1 |
| First frame | ~630 ms | ~290 ms |

Reading, with limits: n=5, one machine, one clip, virtual display (no real vsync/present pacing), no game load. Differences of ~10-15% in PSS are within what packaging/Qt plugin choices could move; they are **not** decisive. Two findings are: (1) Qt with a *second always-on-top window in the same process* dropped ~210/240 frames (vs 13 without it) — the overlay must live in its own process (our architecture already says so); (2) Slint kept the mpv GL context/VRAM after `stop` (not freed on leaving the player) — fixable (free the render context when leaving the player) but a real thing to handle.

Not yet measured: Core headless / replay active / overlay-only scenarios (need the Rust core + capture adapters), editing, resource release after closing the UI, CPU/GPU while a game runs, hardware-decode copies (`hwdec=nvdec` zero-copy vs `nvdec-copy` not compared), packaging size, Wayland layer-shell overlay.

## Functional validation (same scripted/visual procedure on both, headless sway, real GPU)
| Check | Qt Quick + MpvQt | Slint |
|---|---|---|
| Video not corrupt (colour-bar test pattern) | pass | pass (after GL state isolation) |
| UI not displaced | pass | pass (after anchoring layout) |
| Pause freezes frame (identical screenshots 2 s apart) | pass | pass |
| Seek via timeline | pass (3.7 s) | pass (3.68 s, same frame) |
| Resize 1280x720 -> 800x500 | pass | pass |
| Leave player and reopen a clip | pass (bench path; interactive partial) | pass |
| Close and relaunch without crash | pass (many runs) | pass (many runs) |
| Fluidity at real display refresh | **not validated** (virtual output) | **not validated** |

## Root causes of the earlier failures (what actually broke)
- Qt: hand-rolled `QQuickFramebufferObject`/underlay variants were the wrong approach; **MpvQt (KDE, LGPL) works as-is** once the item stays visible (an invisible FBO item never creates its renderer) and QML does not shadow `clip`. Also `agent-gui` forces software GL unless `AGENT_GUI_GPU=1`.
- Slint: femtovg leaves GL state non-default, mpv assumes defaults (render_gl.h). Fix = reset blend/scissor/stencil/program/VAO/buffers/texture/pixel-store before `mpv_render_context_render`, restore FBO/viewport/scissor after; Slint's default child placement is *centred* (sidebar appeared mid-window) — set x/y explicitly; mpv `video-margin-ratio-*` confines the video to the content area.

## Historical (n=1, video not drawn / corrupt; kept only as a record, not evidence)
- Qt software 14 s: rss 134 MB cpu 280 ms (no video drawn). Slint software 14 s: rss 383 MB cpu 40.8 s. GPU first attempts: Qt rss 565 MB, Slint 339 MB.

## Open/close soak (2026-12-07, after the Slint lifecycle fix)
Method: `prototypes/bench/run_cycles.sh {slint|qt} FIX 100` — open a clip 0.75 s, leave 0.75 s, ×100, real GPU, nvdec, sampled every 3 s (system VRAM includes the user's live session ±100 MiB; pre-launch baseline printed).
- **Slint** (mpv GL context created on demand, freed + `malloc_trim` on leaving the player; context freed at teardown): closed-state PSS **149→157 MB over 100 cycles (flat)**, closed-state VRAM ~1050-1081 MiB vs 993 baseline (no accumulation), open-state ~1397 MiB (the ~300 MiB is nvdec+mpv). 30-cycle run before `malloc_trim`: closed PSS drifted 157→184 MB and one 100-cycle run ended at 265 MB, so **`malloc_trim` mattered** (RAM only; VRAM was already flat).
- **Qt + MpvQt**: PSS 305-345 MB oscillating without a trend, VRAM 998-1394 MiB oscillating (released on leave), no accumulation.
- Bugs found and fixed on the way: the GL symbol resolver pointer Slint passes is only valid during each notification (storing it from RenderingSetup crashed on the second context creation — SEGV at 0x10); fix = refresh on every notification.
- Preload vs on-demand: mpv log shows render-context + hwdec init ≈ 0.2-0.3 s. On-demand costs that once per player open and returns ~300 MiB VRAM + ~110 MB RSS when closed. Preload (`SHADOWLESS_PRELOAD=1`, implemented, **not separately measured**) trades them back. Recommendation: on-demand; consider warming when the library page has focus on a high-VRAM-free machine only after measuring.
Limits: n=1 soak per app, virtual display, synthetic clip.

## Overlay (separate process, `prototypes/overlay`, Slint software renderer + wlr-layer-shell via smithay-client-toolkit, JSON-lines IPC)
- Resident idle: **PSS 6 MB, 0.0% CPU** (zero wakeups, `poll` without timeout). On-demand launch → first committed frame: **16-17 ms** (5 launches, warm page cache, headless sway). Resident is the better trade (6 MB buys instant, no-race notifications); on-demand is viable.
- Verified in headless sway: transparent surface, replay/recording chips, saved-clip toast (animated), interactive panel from an IPC "interactive" event with exclusive keyboard + full input region, click → `overlay-action` event back to the Core, Esc → `overlay-closed`, empty input region (click-through) otherwise, reconnect to the Core after disconnect, top-right anchor + margin option, `--all-outputs` (one surface per output; **not exercised with >1 monitor**).
- NOT verified: Hyprland itself (only sway's wlr-layer-shell), KDE (needs layer-shell protocol support on Plasma), X11 (no layer-shell: needs a separate override-redirect/EWMH path), HiDPI scale factors, input method, real game fullscreen stacking, Windows (Win32 click-through `WS_EX_TRANSPARENT|WS_EX_LAYERED` + topmost — kit still to prepare).
- Qt Quick overlay slice: **not built** — LayerShellQt is not installed here and QtWayland alone cannot create layer surfaces; would add a KDE library dependency for Hyprland/sway. This counts against Qt for the overlay, but is not measured.

## Decode matrix on the GTX 1650 (CLI mpv, vo=null, `prototypes/bench/make_corpus.sh` + `decode_matrix.py`, 8 s of media, single run)
Zero-copy `nvdec` needs a GL/Vulkan VO, so this uses `nvdec-copy` (GPU decode + copy to RAM) vs software; the GUI prototypes use zero-copy `nvdec` (confirmed via `hwdec-current`). CPU seconds (user+sys):
| Clip (synthetic content, real codec params) | hw decoder | CPU s hw | CPU s sw |
|---|---|---|---|
| H.264 1080p60 8 Mb/s | nvdec | 0.74 | 1.73 |
| H.264 1440p60 20 Mb/s | nvdec | 0.79 | 3.06 |
| H.264 4K60 40 Mb/s | nvdec | 1.24 | 3.00 |
| H.264 720p30 3 Mb/s | nvdec | 0.78 | 0.61 (hw init overhead > benefit) |
| HEVC 1080p60 6 Mb/s | nvdec | 0.79 | 1.84 |
| VP9 1080p60 6 Mb/s | nvdec | 0.93 | 1.46 |
| AV1 1080p60 5 Mb/s | **none (Turing has no AV1 decode) → software** | 1.81 | 1.55 |
Consequence: editor preview of AV1 clips on modest hardware is software-decoded; keep H.264/HEVC as default capture codecs for the baseline machine. Synthetic test-pattern content compresses unlike game footage; real clips still to add (needs the user's own captures). Multi-audio-track clips (1-3 tracks) were included but only decode was measured, not track switching.
