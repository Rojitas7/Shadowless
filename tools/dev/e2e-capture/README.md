# Isolated end-to-end capture lab

On an Arch Linux or CachyOS host with user namespaces enabled, run these commands from the Shadowless worktree. Use the Dual release bundle built with engine patch 0417. The output directory must be new and its parent must exist.

```bash
bundle=/path/to/dual-bundle
tools/dev/e2e-capture/run.sh --self-check --bundle "$bundle"
tools/dev/e2e-capture/run.sh --bundle "$bundle" --encoder gpu --scenarios 12 --out "$(mktemp -d)/results"
```

The default encoder is `gpu` and the default scenario is 12. Scenarios 1–11 exercise the retained dynamic-audio implementation and require a bundle with advanced audio enabled. Each invocation returns 0 when all selected scenarios pass.

## Dependencies and isolation

The runner expects the Arch merged `/usr` layout, bubblewrap, util-linux, D-Bus, GDBus, sway with wlroots GLES2, PipeWire, WirePlumber 0.5, PipeWire-Pulse, pactl, xdg-desktop-portal, xdg-desktop-portal-hyprland, mpv with Wayland and Pulse support, FFmpeg with x264 and Pulse support, Python with NumPy, a C compiler and libavutil headers. The app bundle needs its normal Linux player dependencies including libmpv. Both encoder modes require NVIDIA OpenGL on a DRM render node accessible to the current user. Set `E2E_RENDER_NODE=/dev/dri/renderD129` if the selected GPU uses a node other than `/dev/dri/renderD128`.

Every scenario gets fresh user, PID, IPC, UTS and network namespaces with loopback down. Bubblewrap mounts the harness, three bundle executables and system libraries read-only. The session has fresh HOME, XDG directories, `/run`, `/tmp`, private PipeWire and Pulse sockets, and a private D-Bus with service activation disabled. Its synthetic `/etc/passwd` and `/etc/group` contain one lab identity with the caller's numeric UID and GID. The output directory is writable for results.

The GPU device set consists of the selected render node, at most its matching primary node, and the NVIDIA control, modeset and UVM nodes used by the verified recipe. The matching device and NVIDIA module metadata are read-only. The sandbox has zero capabilities, no-new-privileges and no DRM master access. Physical sound, input and camera devices stay outside the sandbox. The session signals its managed children through pidfds. The PID namespace bounds cleanup and each scenario has a five-minute outer timeout.

`--self-check` checks dependencies, compiles the encoder logging helper and verifies the live isolation boundaries without starting any services or recorders. It reports whether the selected render node is available.

## Capture path

The private headless sway output runs on NVIDIA GLES2. The private session starts the Hyprland portal backend and xdg-desktop-portal. The scripted picker in `portal-recipe/picker.sh` selects `HEADLESS-1`. The visible mpv client continuously changes the output so GSR can complete PipeWire negotiation. The path follows the recipe verified on a GTX 1650 with NVIDIA 620.85.02.

Core uses its default Wayland source and supplies `-w portal` and the restore-token flags. It selects H.264 without exposing a GPU/CPU encoder setting in this revision. The harness launcher adds `-encoder gpu|cpu` and `-fm cfr`, requires the portal target and disables CPU fallback. A small libavutil constructor enables verbose FFmpeg diagnostics in the capture process. The log evidence comes from the real encoder's initialization messages.

Reports use **isolated-hardware (portal+NVIDIA GL+NVENC)** when the engine log confirms successful H.264 NVENC initialization, or **isolated-software-encode (portal+NVIDIA GL+x264)** when it confirms x264. Missing or conflicting encoder evidence fails the scenario's encoder check. For startup failures, see `sway.log`, `xdph.log`, `xdp.log`, `source-Game.log`, `engine-info.log` and `engine.stderr.log` in the scenario log directory.

## Scenarios and evidence

| Scenario | Expected output |
| --- | --- |
| 1 | Instant Replay clip with Game, Chat and Music stems |
| 2 | Replay clip with a 1 kHz Test Mic track that plays, goes silent and plays again under Core's live mute control |
| 3 | Replay clip with Music joining and leaving while Game and Chat continue |
| 4 | Rejected save overlapping a Chat route outage, then a published clip after the outage ages out |
| 5 | At least 64 seconds of continuous capture from a 65-second load interval with up to four busy workers |
| 6 | Three published clips from one replay engine process |
| 11 | Individual replay with a test-only engine built using `CFLAGS=-DGSR_MAX_DYNAMIC_AUDIO_APPS=2`. Game and Chat fill the stems, excluded Music never appears in either clip, and the fourth app enters `PC (other)` with an overflow notice. The same engine applies a live exclusion and saves again once the pre-toggle replay history has aged out. |
| 12 | Device replay with exactly two tracks titled PC and Microphone. PC carries the continuous 440 Hz tone and A/V sync beep across a default-output switch. The separate 1 kHz mic tone is silent for the three-second mute window. |
| 13 | Live application of an RGBA PNG and a transparent animated GIF to replay. The saved scene also appears in a standalone recording. Pixel checks cover placement, aspect fit, alpha and GIF looping. Three `grim` screenshots verify the layers stay off the compositor output. |

Run scenario 13 with `tools/dev/e2e-capture/run.sh --bundle BUNDLE --out NEW_DIR --encoder gpu --scenarios 13`.
Use a bundle containing the engine built with patch 0418 and install `grim` on the lab host.

FFmpeg generates a single input with a moving video marker and a white flash and 2.4 kHz beep every two seconds. The flash and beep use the same media timeline. mpv presents the video over Wayland and sends the sound to the private Pulse sink as Game. Game, Chat and Music use 440, 660 and 880 Hz. The virtual mic feed runs into a null sink monitored through the private Test Mic source. The expected `PC (other)` remainder is silent. Scenario 4 destroys just Chat's engine links with `pw-link -d`, verifies new active links with the same endpoints, and requires both the Core rejection and a matching engine terminal omission. It then waits 21 seconds with the same 16-second replay buffer. Before app playback, the session stops capture so playback audio cannot influence any save. The app must report file load, playback restart and an advancing playhead.

- `manifest.json` gives each labelled clip or rejection, its expected tracks and frequencies, and the observed verdict.
- `clips/` holds published MP4s. `ffprobe/` holds stream and container metadata.
- `measurements/` holds per-scenario checks and the machine-readable summary. Audio continuity uses decoded sample counts, frame timestamps and 100 ms tone windows. It detects sustained drops of three windows and tolerates expected leading or trailing silence in a departing stem. The largest allowed audio PTS gap is 65 ms. A/V sync requires at least two matched markers and a worst absolute offset of 250 ms or less.
- `logs/<scenario>/` holds timestamped Core output, full engine stderr, isolated sound server logs, request replies, playback traces and 1 Hz RSS samples. The memory check uses a 1 GiB peak limit per process and a late median growth limit of the larger of 32 MiB or 20% of its initial post-start median. Pulse overrun counts include all clients on that isolated server.
- `RESULTS.md` lists PASS/FAIL per check and remaining hardware validation.

Run the offline FFmpeg fixture tests with:

```bash
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 \
  python3 -m unittest discover -s tools/dev/e2e-capture -v
```

The analyzers can also be run independently against existing evidence. Each prints JSON. For `audio.py`, supply a JSON map of expected titles to `{"hz": 440, "pattern": "tone"}` and a path for the ffprobe output. For `sync.py`, supply the Game stream's global ffprobe index.

```bash
python3 tools/dev/e2e-capture/audio.py CLIP.mp4 TRACKS.json FFPROBE.json
python3 tools/dev/e2e-capture/sync.py CLIP.mp4 GAME_STREAM_INDEX
python3 tools/dev/e2e-capture/health.py LIFECYCLE.json PIPEWIRE_PULSE.log
python3 tools/dev/e2e-capture/route.py ENGINE_STDERR.log Chat
```

## Acceptance clip report

Run `python3 tools/dev/clip-report.py CLIP.mp4 CLIP.mkv [--json]` with FFmpeg, ffprobe and NumPy installed.
Use `--expect-titles "PC,Game,Chat,Music,Microphone"` to flag missing titles for the selected audio mode.
The tool reads the clips and measures audio at 8 kHz using 100 ms windows, with near-silence below −42 dBFS RMS.
It reports container and stream metadata, sustained tones, and the largest internal audio timestamp gap.
A/V start offset is audio start minus video start. A track is short if it trails video duration by over 0.5 s and 20%.
Duplicate flags use time-aligned audio with at least half-track overlap and a correlation of 0.98 or above.
JSON uses `null` for unavailable measurements and levels at digital silence. Analysis errors exit nonzero.
