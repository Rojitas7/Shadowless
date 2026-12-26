# rc-verify — one bounded synthetic check of a built Linux AppImage

    tools/dev/rc-verify/rc-verify.sh <AppImage> <new OUT dir> [--capture]

Runs in about 1 minute without `--capture` and about 10 minutes with it. It writes `OUT/RESULTS.txt` (one PASS or
FAIL line per check), `detail.log`, `size.txt`, `cold-show.png`, and `capture/` (e2e-capture evidence). It exits
with 0 only when every check passes.

It reuses existing tools only: **agent-gui** (a private headless sway with a private runtime directory and a fresh
profile per stage) and **tools/dev/e2e-capture** (the isolated NVIDIA lab, run on the AppImage's own Core, app and
engine). It never touches the real session, real HOME, real audio or input devices, and captures nothing personal.

## What is automated and what is not

| area | automated here | where else / what stays manual |
|---|---|---|
| Production package consistency | checksum; payload; no Qt, KMS helper or `.debug`; stripped `usr/bin`; every ELF resolves against the bundle; **no absolute `NEEDED`**; clean version label | licence/notice completeness (gap 10, a review) |
| Cold startup | cold `--show` shows the dashboard (screenshot luminance) | – |
| Core, app and overlay connectivity | exactly one Core, app and overlay after `--show --show --toggle --show` | – |
| Graceful shutdown and cleanup | `--quit` leaves no process and no socket (lifecycle and migration stages) | physical: DMS stability (owner session A) |
| Migration in isolated profiles | 0.3 fixture → migration record, 0.4 settings, output folder kept, 0.3 file byte-identical | real 0.3 profiles of the owner (session A, read only) |
| Recording and replay saves | `--capture`: e2e scenarios 1 (Instant Replay with three stems) and 6 (three saves from one engine) | Hyprland portal on real hardware (session A) |
| Audio-track integrity | `--capture`: layout and titles, independent frequencies, continuity and A/V sync per clip; scenario 2 (mic mute and unmute), scenario 3 (app join and leave) | real applications and real microphone (session A) |
| Playback | `--capture`: "Shadowless app playback" of each published clip | Quick Editor interaction: `tools/dev/quit-e2e` (dev build, same commit) |
| Export | not on the packaged binary | `tools/dev/quit-e2e` A, B, E, A1–A3 (real exports, dev build); owner session A editor-export mark |
| Alt+Z, global shortcuts, notifications | no (needs Hyprland and the GlobalShortcuts portal) | owner session A |
| Input overlay grant and revoke | no (polkit, privileged) | owner session B |
| x264 path | no (add `--encoder cpu` to the e2e call when needed) | e2e-capture `--encoder cpu` |
| Windows | no | Windows compile gate (MSVC `cargo check`), Windows runtime tests W* |

Verification classes: everything here is **SYN** (synthetic, isolated). PHYS (owner hardware) and WINC/WINR (Windows
compile/runtime) are separate. See `docs/migration/RC9_READINESS.md` §7.

## Evidence for 0.4.0 (2026-12-11, build `v0.4.0 · 8702138` + packager c377658)

- Without `--capture`: 12 of 12 checks PASS.
- With `--capture`: 13 of 13 PASS, including e2e capture 78 of 78 PASS (isolated-hardware: portal + NVIDIA GL + NVENC).
- Negative control: the previous build, whose libmpv requires `/usr/lib/libmujs.so`, FAILS `package contents`.
