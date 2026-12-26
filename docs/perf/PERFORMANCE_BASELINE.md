# Performance baseline (Linux, private sway, DEBUG build, mock Core)

NOT production benchmarks: debug binaries, mock Core, software-headless compositor, no real GPU.

## Resident overlay dashboard (2026-12-09)
| State | RSS | CPU / wakeups |
|---|---|---|
| Hidden, idle | ~213 MB | ~0.1-0.2%, ~56 wakeups/s |
| Dashboard visible, idle | ~213 MB | ~0.2% |
| Editor playing | ~443 MB | ~21% |
| Hidden after closing editor | ~258 MB | ~56 wakeups/s |
| After 15 open/editor/close cycles | plateau ~273 MB (no growth after cycle ~3) | 1 process |

Fixed on the way: hidden loop 950 wakeups/s -> 56/s (animate only when visible and configured); mpv render context freed immediately on hide (RSS 443 -> 258 MB, decoder thread ~1000 -> 56 wakeups/s).

## Quick Editor hide/show, 60 cycles (2026-12-09, e717007 + health merge)
Configuration: DEBUG build (`--features layer`), resident layer-shell app in a private headless sway (software rendering, no GPU), mock Core, one 20 s 640x360 H.264/AAC clip open in the editor, Alt+Z toggled through Core's `toggle-overlay` 60 times (hidden 1 s, shown 2 s). Sampled from `/proc/<pid>/smaps_rollup`, task, fd and maps counts.
| Sample | Hidden PSS | Shown PSS | Threads | fds |
|---|---|---|---|---|
| cycle 1 | 188 MB | 302 MB | 17 / 27 | 54 / 86 |
| cycle 10 | 195 MB | 306 MB | 17 / 27 | 54 / 86 |
| cycle 30 | 197 MB | 312 MB | 17 / 27 | 54 / 86 |
| cycle 60 | 198 MB | 294 MB | 17 / 19 | 55 / 79 |
Observed: roughly +-10 MB variation, no growth trend between cycle 1 and 60 (hidden +10 MB then flat, shown 294-312 MB), thread and file-descriptor counts flat while hidden and while shown.
Limits: this does NOT prove the absence of memory leaks. It is a debug build, a software renderer, one clip, one 3-minute run; the headless video pane stays blank (no real GL/display), so the player texture and decoder path are not exercised realistically. Release-build comparison on a real display is still to do; broad optimisation is deferred to 0.4.2.

## Pending for the 0.4.2 optimisation round
Hidden resident memory; the remaining ~56 idle wakeups/s (event-driven scheduling); resources kept after the editor closes; release-build numbers on real GPU; fractional scaling in the layer host; synthetic 1/5/8/15-track recording baseline (not measured yet).
