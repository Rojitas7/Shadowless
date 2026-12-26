# Physical validation plan, Shadowless 0.4.0 (prepared 2026-12-09, NOT authorised, nothing captured)

Extends `AUTH_TEST_GSR.md`. Nothing here runs until the owner answers the authorisation block at the end.

## Environment (read-only facts, 2026-12-09)
GPU Screen Recorder 6.2.1 (`gpu-screen-recorder 6.2.1-1.1`), ffmpeg 9.1, mpv 0.42.0, NVIDIA GeForce GTX 1650 (TU116, driver 620.85.02), Ryzen 5 5600X, CachyOS kernel 7.3.8, Hyprland (Wayland). GSR has no physical-GPU option (`-encoder gpu|cpu` only); the GPU follows the capture target.

## Isolation
Run directory `/tmp/shadowless-physical-<date>/` (0700): its own Core socket, settings file, clips directory, XDG cache/config/data, and the GSR token file (0600, never printed). The installed 4b8ae67 bundle, its rollback, the real clips folder, Recovery Store and Hyprland config are not touched; Core is started with `--clips-dir` and `--settings-file` inside the run directory. No `hyprctl keyword`, no compositor bind changes. Alt+Z is exercised through Core's `shortcut toggle-overlay` command (same code path as the key) unless the owner wants the real hotkey tested.

## Test matrix (each step: expected result, evidence)
| # | Step | Data captured | Pass criteria |
|---|---|---|---|
| 1 | GSR smoke (`run_real_gsr.sh --owner-authorised`) | 10 s of ONE approved non-sensitive source (timer window/output), video only | exactly one ClipSaved, clean exit, ffprobe decodes, 8-13 s |
| 2 | Core `serve --backend gsr`, replay 30 s, MP4, 1080p60, default monitor chosen in Settings | same source, 45 s | save produces a clip; `capture-effective` equals what was applied; `adjusted` empty |
| 3 | Audio: ONE synthetic tone (`speaker-test`-style app or ffplay sine) assigned to the Game group, system default sink monitored; microphone OFF | tone only | named streams in the clip (ffprobe titles), layout tag present, tone present in the Game stream only, no duplicate audio on the PC stream |
| 4 | Same with MKV container and Opus | tone | MKV metadata/titles equal MP4's; stream order identical |
| 5 | Late-starting application: start the tone app AFTER Core is capturing | tone | group picks the app up (hot-plug watcher) without restarting; silent configured streams stay present |
| 6 | Quick Editor: open the saved clip, check VIDEO preview is visible, trim, mute a group, export grouped | the clip | preview shows video (closes the headless-sway gap), export has N named tracks, one ffprobe decode pass |
| 7 | Alt+Z hide/show during step 6 editing and during a 60 s+ export | none new | state restored, export completes while hidden, exactly one output |
| 8 | Memory/CPU sampling (release build) over steps 2-7 | numbers only | PSS/private memory, threads, fds, wakeups recorded; compare with `docs/perf/PERFORMANCE_BASELINE.md` |
| 9 | Microphone (only if separately authorised) | 5 s of the microphone with the owner speaking a test phrase | mic stream present, boost applied once |

Metadata verification for every produced clip: `ffprobe -show_streams -show_format -of json` (titles, tags, order, codecs), `ffmpeg -v error -i clip -f null -` (decode), the layout tag, and chapters/markers if any were added.

## Not covered (needs other hardware)
Windows hybrid-GPU capture and WGC/DXGI (needs a Windows laptop with two GPUs; use the Windows RC kit), AMD/Intel GSR paths, KMS capture mode, game-only capture (0.4.1).

## Stop conditions
Any privilege prompt (pkexec/polkit), any request to share a source other than the approved one, a picker listing only private windows, interference with the live Hyprland session, or GSR busy: cancel, record the blocker, delete the run directory after the owner confirms.

## Authorisation needed from the owner (answer each)
1. May GSR capture ONE source you choose (name it: a window or output showing only a timer or test pattern) for about 3 minutes in total? Allowed to keep the resulting clips in `/tmp/shadowless-physical-<date>/` until you review them?
2. May I create a temporary PipeWire null sink and play a synthetic tone into it (it appears briefly in your sound settings) instead of using a real application? (Otherwise name an application whose audio may be recorded.)
3. Microphone: NO unless you say otherwise. Real desktop, games or private applications: NO.
4. Real hotkey: test Alt+Z through the compositor, or only through Core's command?
5. Permission to build a release app (about 5-8 GB of disk) for step 8: see the disk inventory.
