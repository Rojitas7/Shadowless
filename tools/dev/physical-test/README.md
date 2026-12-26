# Shadowless physical test bundle

Place `test.sh` and `verify-library.sh` next to the bundle's
`bin/shadowless-core` and `bin/shadowless-app`. The existing physical capture
test also uses `engine/gpu-screen-recorder`. For the capture scenarios, see
`docs/migration/PHYSICAL_ENGINE_TEST_PLAN.md` in the Shadowless repository.
This is a development bundle for Linux.

## Inspect the E2E library

Run from the bundle directory:

```bash
./test.sh library
./test.sh stop
```

The first command copies the eight NVENC and eight x264 clips from the
`2fa7fc5+0411-20261210-185118-all-gpu-final` and
`2fa7fc5+0411-20261210-185535-all-cpu-final` runs under
`~/.local/share/dev-artifacts/shadowless/e2e-capture/`. It opens the app on
the copied library with Core's mock backend. Playback uses the invoking
desktop. Core uses no capture engine, portal or audio capture.

Each launch after a stop gets a fresh `runs/<stamp>/` directory, with its
own config, state, cache, data, home, tokens, logs and clips. Repeating
the same `library` command while it is running reuses the current copy and
reopens the app if needed.
Stop the current test run before switching sources or starting a capture run.

You can pass test run directories or their `clips/` directories. Names
containing `nvenc` or `gpu` get the `nvenc-` filename prefix, and names
containing `x264` or `cpu` get the `x264-` prefix. For other names use
`nvenc=/path/to/clips` or `x264=/path/to/clips`. The script checks each copy's
SHA-256 against its source and copies available measurement JSON alongside
the manifest. To recheck an active or stopped library run:

```bash
(cd runs/current && sha256sum --strict -c MANIFEST.txt)
```

Use `./test.sh library --prepare [SRC_DIR...]` for a copy and checksum check
without binaries or a desktop. It prints the new run path and leaves
`runs/current` as it was. Each live run uses its own short, private Core
socket path, recorded in `socket-dir`. Use `./test.sh req` to reach the
current run. Stop closes the run's processes and removes its socket while
keeping the run directory.

## Automated real-app verification

From the new physical bundle directory, run:

```bash
./verify-library.sh
```

The verifier requires `agent-gui`, `ffprobe`, `ffmpeg`, `jq`, `magick`, and
`rg`. Run it in a host shell that can launch `agent-gui run`. It creates a
dedicated 1920×1080 headless sway session with private PipeWire and launches
mock Core and the app there. It uses AT-SPI where available and real pointer
and keyboard input for controls without accessibility actions.

The script prints the path to `runs/<stamp>/verify/REPORT.md`. The report
links to screenshots, track metadata and full-stream decode logs. The
player and Quick Editor checks use `nvenc-01-instant-replay.mp4`. Exports
use **Save as new video** and stay in the run's `clips/` directory. Review
rows marked **MANUAL** using the linked screenshots. A **FAIL** makes the
script exit nonzero. The script stops its own Core, app and private desktop
on exit.

## Known limitation: verify-library.sh (2026-12-10)
In agent-gui, the Shadowless window is not listed by `agent-gui windows`, and the app exposes no AT-SPI tree. The script therefore stops at startup ("no window appeared"). The same checks passed when driven by coordinates, with app-trace, Core-IPC, private-sink and ffprobe evidence; see `runs/20261210-192625-GlCqHNlu/verify/REPORT.md` in bundle physical-test-db42667. The script needs a coordinate- and trace-based rewrite before it can run unattended.

## Production AppImage owner session

Use [OWNER_SESSION.md](OWNER_SESSION.md) to run the RC9 capture and cleanup
checks against the production AppImage. `session.sh` keeps the AppImage,
settings, recordings and evidence in a private run and writes a linked
`runs/current/REPORT.md`. Run the fake-AppImage tests with
`python3 -B -m unittest discover -s tools/dev/physical-test/tests -p 'session_test.py'`
from the repository root.
