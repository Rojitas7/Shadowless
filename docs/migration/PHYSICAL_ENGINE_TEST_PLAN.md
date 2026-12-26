# Controlled physical engine test (dynamic audio), plan

Status: **first run 2026-12-10 stopped before capture; fixed, rebuilt bundle pending re-run.**
- **Run 1:** `req start` returned `Audio spool: Not a directory (os error 20)`.
  - **Cause:** the spool walks the clips path from `/` with `O_NOFOLLOW` on every component, so the bundle's
    `runs/current` symlink (an ancestor of `--clips-dir`) failed with ENOTDIR. `--clips-dir` validation and the
    Recovery Store accept symlinked ancestors; only the clips folder itself must not be a link. The mock dry run never
    opens a spool, so it could not catch this.
  - **Fix:** the spool resolves the ancestors once (`spool::resolve_root`), then walks the resolved path with
    `O_NOFOLLOW` exactly as before. The clips folder itself and everything below it are still never followed. The
    engine's recording path is matched against the clips root by that same resolution. Recovery roots are deduplicated
    by resolved path.
  - **Regression tests:** `a_clips_folder_under_a_symlinked_ancestor_opens_and_is_known_by_one_name` and
    `dynamic_capture_starts_when_the_clips_folder_has_a_symlinked_ancestor`. Both fail without the fix.
  - **Same failure in production:** the same failure hit any user whose `~/Videos` (or another clips folder ancestor)
    is a symlink.
- Earlier status: build prepared 2026-12-10 (933def4).
- **Bundle:** `~/.local/share/dev-artifacts/shadowless/physical-engine-test-933def4`, with `README.md`, `test.sh`
  and `PROVENANCE.txt`.
- **Commands:** `test.sh` implements sections 1, 4, 5 and 10. Recordings sit on disk under the bundle's `runs/`
  (`/run/user` is too small); only the socket sits in `$XDG_RUNTIME_DIR/shadowless-engine-test/`.
- **Expected G3 symptoms:** the bundle README lists the symptoms of the five open G3 findings and their abort
  conditions. The owner operates every real capture. Nothing in this document may be
started without the owner's explicit authorisation for that run. This test is separate from RC9 and from any
release. It does not replace `RC9_PHYSICAL_VALIDATION_DRAFT.md` Part C; it is the first controlled exercise of the
patched engine on real hardware.

**Goal:** show simultaneous Minecraft, Discord, Spotify, microphone and other PC audio, captured as independent tracks.
Each track must be controllable in the Media Player and the Quick Editor. The test also proves that the engine
contracts hold on real PipeWire:
- ready acknowledgement;
- terminal inventory;
- spool receipts;
- live gain;
- microphone hotplug;
- app discovery while the capture runs.

## 0. Ground rules (checked before every step)

- **Isolation is per run, not per worktree.**
  - Every path below lives under one run directory `$RUN`. The real configuration, recordings, dev bundle data, the
    RC8 bundle, the 0.3 install, PipeWire routing and permissions are never touched.
  - No virtual sinks, no `pactl load-module`, no `pw-link` changes. The engine's own PipeWire capture streams are the
    only audio objects created, and they disappear with the engine.
- **No privileges.** No sudo, setcap, udev or pkexec. Portal capture only. KMS capture needs `gsr-kms-server`
  capabilities, so it is not used.
- **Input stays off.** `input_layout` stays `none`: no input device is opened.
- **Owner-operated.** The owner chooses the shared source in the portal picker and starts or stops the apps. Abort
  conditions (section 9) stop the run immediately.
- **Process handling.**
  - Only the PIDs this run started are ever signalled, recorded in `$RUN/pids`. Never use `pkill -f`.
  - The old helper processes, RC8 and any running Shadowless are left alone.

## 1. Run directory and isolated locations

```bash
RUN=$(mktemp -d -p "${XDG_RUNTIME_DIR:?}" shadowless-engine-test.XXXXXX)   # 0700, tmpfs, gone at logout
mkdir -m 700 "$RUN"/{config,state,cache,data,clips,tokens,pids,logs,engine}
export XDG_CONFIG_HOME="$RUN/config" XDG_STATE_HOME="$RUN/state" XDG_CACHE_HOME="$RUN/cache" XDG_DATA_HOME="$RUN/data"
SOCK="$RUN/core.sock"
```

- `XDG_RUNTIME_DIR`, `WAYLAND_DISPLAY`, the PipeWire and D-Bus sockets stay the session's own; the portal and
  PipeWire are needed as they are.
- Core and the app get every location explicitly (`--clips-dir`, `--settings-file`, `--token-dir`, `--core`). Their
  development profile then resolves the remaining UI state, logs and thumbnails under the `$RUN` XDG directories.
- The test socket lives in `$RUN`. It is neither `$XDG_RUNTIME_DIR/shadowless-dev/core.sock` (dev bundle, RC8) nor
  `$XDG_RUNTIME_DIR/Shadowless/core.sock` (release).
- **Space:** `$RUN` is on tmpfs. Before starting, check `df -h "$XDG_RUNTIME_DIR"` shows at least 4 GiB free for
  clips and spool. Otherwise use `mktemp -d -p ~/.cache/agent-scratch` with the same layout.
- **Recordings** stay in `$RUN/clips`. They are removed at cleanup unless the owner keeps them (section 10).

## 2. Build (needs separate authorisation: "prepare the engine test build")

1. Check disk first (`agent-env disk`).
2. Build the patched engine in its own work directory:
   ```bash
   engines/gsr/build.sh --work "$HOME/.cache/agent-scratch/gsr-engine-test"
   ```
   - It verifies the upstream pin and applies `engines/gsr/patches` with `git am`.
   - It builds `gpu-screen-recorder` and `gsr-kms-server` and prints their hashes.
   - Nothing is installed.
3. Copy the engine binary into `$RUN/engine/` and record its SHA-256 next to the printed one.
4. Build Core and the app from the tested commit:
   - `cargo build --release --offline -p shadowless-core-proto`;
   - `(cd apps/shadowless-app && cargo build --release --offline --features mpv)`, windowed with libmpv playback so
     the Media Player and Quick Editor play the tracks.
5. Record the git commit, `cargo --version`, the PipeWire version (`pipewire --version`), the compositor and the
   portal backend.
6. Hardware-free gate on the same commit:
   - `cargo test --workspace` stays green;
   - the engine's `python3 -m unittest discover -s engines/gsr/tests`, with `SHADOWLESS_GSR_SRC` pointing at the
     patched tree, passes.

## 3. Engine capability verification (no capture)

```bash
"$RUN/engine/gpu-screen-recorder" --info > "$RUN/logs/engine-info.txt"
```

| Required line | Meaning |
|---|---|
| `shadowless_engine_contract|1` | Core refuses a higher major version or a stock GSR. |
| `shadowless_dynamic_audio|1` | `0` means PipeWire is not reachable: **stop**, fix the session, do not continue. |
| `shadowless_audio_ready|1`, `shadowless_audio_terminal_inventory|1` | Without both, Core refuses dynamic audio (`DynamicAudioReadyUnavailable` / `DynamicAudioInventoryUnavailable`). |
| `shadowless_audio_manifest|1`, `shadowless_audio_spool_commit|1`, `shadowless_audio_commit_cleanup|1`, `shadowless_audio_overflow|1` | Spool, receipts, overflow into `PC (other)`. |
| `shadowless_live_gain|1`, `shadowless_mic_hotplug|1` | Live gain and microphone recovery. |
| `shadowless_dynamic_audio_max_apps|64` | Stem cap. |

Core also pins the executable: it probes it, keeps its bytes and refuses a launch if the file changed since. Do not
rebuild or replace `$RUN/engine/gpu-screen-recorder` while Core runs.

## 4. Dry run with the mock backend (hardware-free, same isolated layout)

```bash
target/release/shadowless-core-proto serve "$SOCK" --clips-dir "$RUN/clips" --settings-file "$RUN/config/settings" \
  > "$RUN/logs/core-mock.log" 2>&1 & echo $! > "$RUN/pids/core"
req() { target/release/shadowless-core-proto req "$SOCK" "$*"; }
req set audio_routing dynamic; req set mic on; req set system_audio on
req audio-effective; req caps; req migration status    # migration must be null: dev profile, no legacy file
```

- Confirm `audio-effective` reports the dynamic plan.
- Confirm only `$RUN` changed: `find "$RUN" -newer "$RUN/pids"` lists files, and nothing else was written.
- Stop with `req quit`, then confirm the PID has exited.

## 5. Start (real engine; the owner is at the desk)

```bash
target/release/shadowless-core-proto serve "$SOCK" --backend gsr --gsr-bin "$RUN/engine/gpu-screen-recorder" \
  --clips-dir "$RUN/clips" --settings-file "$RUN/config/settings" --token-dir "$RUN/tokens" \
  > "$RUN/logs/core.log" 2>&1 & echo $! > "$RUN/pids/core"
apps/shadowless-app/target/release/shadowless-app --core "$SOCK" --clips-dir "$RUN/clips" \
  > "$RUN/logs/app.log" 2>&1 & echo $! > "$RUN/pids/app"
```

- The owner shares one **non-sensitive** source in the portal picker: the Minecraft window or a test output. Never a
  desktop showing private material. Expect exactly one prompt, because the test token directory starts empty.
- Start Instant Replay: `req start`.
- Within the startup timeout, `req audio-effective` must show `dynamic_audio_ready: true` and
  `dynamic_audio_confirmed: true`. `dynamic_audio_problem` and `dynamic_audio_blocked` must be empty.

## 6. Scenarios (in order; each records its result before the next)

| # | Action (owner) | Expected |
|---|---|---|
| S1 | Minecraft, Discord (a test call or voice-channel sound), Spotify and the mic active; replay running 60 s | `subscribe audio` shows one catalog entry per app. Saving a replay (`req save`) publishes a clip whose `ffprobe -show_streams` lists: video, mixed track, Minecraft, Discord, Spotify, `PC (other)`, Microphone. No `audio-layout-unavailable`. |
| S2 | Start a new app with sound during capture (e.g. a browser tab with a test tone); stop Spotify | New stem appears in the catalog within ~1 s; Spotify's stem ends. The next save has the new stem and keeps Spotify's audio up to its stop. Audio is never silent across the change. |
| S3 | Group Discord and Spotify into one group in Settings > Audio; keep Minecraft individual | Next save: one group track plus the individual Minecraft track; `audio-groups` matches. |
| S4 | Live gain: move System / Game / Music / Mic sliders and mutes during replay | Change is audible in the next save from the change point on, per track (System mute does not affect Game or Music). No restart of the engine (`core.log` shows no relaunch). |
| S5 | Mic hotplug: unplug the USB mic for ~10 s, plug it back (or switch default input) | Mic track continues; silence while unplugged; recovers without restart; the clip stays valid. |
| S6 | Replay boundaries: 30 s replay length; save at 10 s after start and at 45 s | First clip ≤ the elapsed time, second ≈ 30 s (keyframe-aligned, 28-32 s); each stem covers the same window as the video. |
| S7 | Manual recording 2 min with all apps, pause 15 s in the middle, stop | One published recording; inventory in the result event matches `ffprobe` streams; paused span absent from every track; session spool directory gone after publication. |
| S8 | A/V sync | In S1 and S7, a visible + audible cue (Minecraft block break, or a clap on camera/mic) lines up within ±1 frame (16 ms at 60 fps) at start, middle and end of the clip, on every track that carries it. |
| S9 | Controlled crash: during finalization of a long (≥ 3 min) recording, `kill -9 $(cat "$RUN/pids/core")` (that PID only), then restart Core with the same command | Recording is either already published (spool removed, no second remux) or listed in `req recovery list` as recoverable; nothing deleted without a matching receipt; restored copy plays with all stems. |
| S10 | Media Player and Quick Editor | Open S1/S7 clips: every track is listed with its app name; mute/solo/volume per track work independently in the player; the Quick Editor exports a trimmed clip with the chosen tracks (export grouped and per-stream). |

**Inventories and receipts.** For every published clip, keep the following in `$RUN/logs/inventory/<clip>.txt`:
- the result event from `subscribe capture`;
- `ffprobe -v error -show_streams -of json`;
- the spool manifest receipt (`.shadowless-spool/<session>/manifest.json`, which is removed after publication; note
  its absence).

Each terminal inventory must list the same streams and packet counts as `ffprobe`.

## 7. Expected logs

- **`core.log`:**
  - one engine launch per capture start;
  - `dynamic audio ready` on start;
  - per save a `clip` event and no `audio-layout-unavailable`;
  - on stop, the recording inventory;
  - no `DynamicAudio*` problem codes.
- **Engine stderr (inside `core.log`):** PipeWire link changes when apps start and stop; no `overflow` unless more
  than 64 apps run.
- **Normal noise:** portal permission lines from xdg-desktop-portal are normal. Anything mentioning device permission,
  udev or polkit is an **abort** condition.

## 8. Failure indicators

- `dynamic_audio_confirmed` stays false, or `dynamic_audio_problem` is set.
- A save without per-app stems, or with a stem count that differs from the catalog.
- `audio-layout-unavailable`.
- A clip that `ffprobe` cannot read.
- Drift above ±1 frame.
- Silence on a track that should carry sound.
- Gain applied to the wrong track.
- The engine relaunching on a gain change.
- A spool directory left after publication.
- After S9, a recording neither published nor listed.

## 9. Abort conditions (stop immediately, then section 10)

- **Privileges:** any privilege prompt (sudo, polkit) or request to change permissions.
- **Wrong source:** the picker offers only sources with private material, or the wrong source is shared.
- **Session interference:**
  - audio routing changes outside the engine's own streams: a default device switches unexpectedly, or a virtual sink
    appears;
  - Discord or Spotify audio for the user breaks;
  - the game or the desktop becomes unresponsive.
- **Other Shadowless:** a write outside `$RUN` (spot-check `find ~/.config/Shadowless ~/.config/shadowless-dev
  ~/Videos -newer "$RUN/pids"` stays empty), or RC8 or any other Shadowless instance reacts to the test.
- **Resources:** free space under 1 GiB, or memory above 2 GiB RSS for Core (`req rss`).

## 10. Stop, rollback and cleanup

```bash
req stop; req quit                                        # Core stops the engine, which removes its PipeWire streams
for p in app core; do kill "$(cat "$RUN/pids/$p")" 2>/dev/null; done   # only if still alive, only these PIDs
```

- **Check that the session is back to normal:**
  - `pactl list short sinks sources` matches the list recorded before the run, kept in `$RUN/logs/pw-before.txt`;
  - no `gpu-screen-recorder` process from `$RUN/engine` is left;
  - the portal sharing indicator has cleared.
- **The portal grant:**
  - The token lives only in `$RUN/tokens` and is removed with `$RUN`.
  - The portal permission store may keep a grant. The owner can revoke it in the desktop settings; we never edit it.
- **What is kept:** clips are kept only as the owner decides. If kept, move them with the owner to a folder the owner
  chooses. Logs and inventories go to `~/.local/share/dev-artifacts/shadowless/engine-test-<date>/`, with clip
  contents only if the owner agrees.
- **Removal:**
  - `rm -rf "$RUN"` once nothing references it (`agent-env inuse "$RUN"` reports nothing).
  - The engine work directory under `~/.cache/agent-scratch` is removed after the hashes are recorded, unless it is
    kept for a rerun.

## 11. Report

Record:
- the date and git commit;
- the engine hash and `--info` lines;
- environment versions;
- the picker prompt count;
- per scenario: result, clip names and inventory summary;
- sync measurements;
- the S9 outcome;
- deviations, aborts and the cleanup confirmation.

Add the report to `docs/migration/` as `PHYSICAL_ENGINE_TEST_RESULTS_<date>.md`. Hardware claims are made only from
this report.
