# Real-game benchmark plan (NOT AUTHORISED YET — nothing here has been run)
Owner gate: no real capture, no game launch by Claude, no change to the live session until the owner says "go". Baseline hardware: **GTX 1650** (also record CPU, RAM, driver, compositor, kernel).

## Metrics (per run, 3 runs per scenario, median + range)
FPS avg, **1% and 0.1% lows**, frametime p50/p95/p99 (from the game's presentation, not from us), CPU % total and per Shadowless process, PSS per process, GPU util %, VRAM MiB (system delta vs idle baseline), dropped frames (encoder + mpv where relevant), **clip-save latency** (hotkey → file closed and playable), encoder load (NVENC util).
Capture tools: Linux `mangohud` (frametime CSV log), `nvidia-smi dmon -s um`, `/proc/<pid>/smaps_rollup`; Windows `PresentMon` + `typeperf`/`nvidia-smi`. Use `prototypes/bench/sample.py` for per-process PSS/CPU.

## Scenarios (A is the control; the owner's priority is B-D, i.e. cost while gaming)
- A. Game only (no Shadowless).
- B. Game + Shadowless Core with replay active, **no UI, overlay resident** (the steady state).
- C. B + saved-clip toast/interaction: 10 saves at 30 s; measure latency + frametime spikes around each save.
- D. B with different encoders/codecs/resolutions (H.264 vs HEVC, 1080p60 vs 1440p60, bitrate tiers) and audio tracks 1 vs 4.
- E. Library/editor open over the game (alt-tab or second monitor): Slint vs Qt only after the decision; playback of the corpus clips (`prototypes/bench/make_corpus.sh`).
- F. UI closed after use: resources returned (PSS/VRAM back to B).
- Idle scenarios without a game: Core headless idle, Core + replay, overlay-only (already measured for the overlay: 6 MB / 0 %).
Games: owner picks 2-3 (one GPU-bound, one CPU-bound, one competitive low-latency). Fixed scene/replay route, same graphics settings, 3 min warm-up discarded, 5 min measured.

## Safety / procedure
Owner launches the game; Claude only starts/stops measurement tools and Shadowless test instances **with an isolated runtime dir** (a second normal launch would toggle the live instance). No sudo. Anti-cheat titles excluded (no hooks/injection; document which games use anti-cheat). Results go to `docs/migration/BENCHMARKS.md` with the validation vocabulary (real capture verified).
