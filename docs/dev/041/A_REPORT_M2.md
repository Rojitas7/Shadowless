# Worker A Report — Milestone 2 (`aud041-m2`)

Owner decisions applied: Hybrid (C) with `Groups` default and `Individual` optional; source-level exclusion in 0.4.1; direct in-recorder group mixing deferred pending host benchmarks; `contracts::ADVANCED_APP_AUDIO` unchanged (`false`).

## 1. What changed
- **Patch `0420` (source-level PipeWire exclusion):**
  - `engines/gsr/patches/0420-Source-level-PipeWire-exclusion.patch` (new):
    - `src/pipewire_audio.c`: generalized `remainder_excluded` -> `app_is_excluded` and enforced `if(app_is_excluded(self, node)) return false;` unconditionally in `gsr_pipewire_audio_should_link` before `REMAINDER`, `STEM`, and static/inverted routes. Covers startup, late-appearing streams, restarts, multi-stream browsers, and device changes.
    - Generalized `remove_excluded_remainder_route` -> `remove_excluded_route` so live exclusion immediately removes all owned stem and remainder links and clears route-loss timers without opening `route-unavailable` (preserving 0415 `shadowless-excluded-overflow` reporting when past the 64-stem cap).
    - `on_node_info_cb`: detaching a node renamed to an excluded app does not open a route outage.
    - `src/recorder/recorder.c`: `recorder_select_app` skips allocating a new stem for already-excluded apps; re-including live allows discovery on the next 100 ms poll. Patch `0414`'s `gain = 0.0` remains as defense-in-depth while any buffered stem PCM drains during a live toggle.
  - `engines/gsr/ENGINE_CONTRACT.md`: documented 0.4.1 source-level application exclusion.
  - `engines/gsr/tests/test_source_exclusion.py` (new, 5 C fixture tests): pre-excluded never linked/past-cap remainder, late/multi-stream/restart stay unlinked, live toggle tears down stem links without outage & re-include restores, node rename to excluded detaches cleanly, `recorder_find_app` skips excluded apps until re-included.
  - `engines/gsr/tests/test_audio_stab.py`: added `'src/json.c'` to `test_invalid_apps_do_not_hide_valid_apps_in_discovery` (links `recorder_select_app` -> `recorder_app_excluded`).
- **Route-recovery host lab (`tools/dev/audio-lab/`):**
  - Seeded from `.duo-inputs/audio-lab/` (`session.sh`, `app.sh`, `freqs.py`, `gsr-caps.sh`, `isolation-check.sh`, `probe1..7.sh`).
  - `tools/dev/audio-lab/session.sh`: added optional `LAB_ENGINE_BIN` read-only bind at `/engine` inside `bwrap`.
  - `tools/dev/audio-lab/validate-route-recovery.sh` (new): one-command isolated PipeWire validation taking `<engine-binary>`, launching `Discord` (440 Hz), two `Zen` streams (1100/1320 Hz), and excluded `Secret` (1540 Hz), breaking Zen's PipeWire links >0.7 s to trigger `route-unavailable`, restarting Zen#2, saving replay via IPC, and printing `PASS`/`FAIL` for save success, `route-unavailable` warning, no `Secret` stem, video validity, FFT absence of 1540 Hz everywhere, zero frequency duplication, and `Discord` presence.
- **Benchmark harness (`tools/dev/audio-bench/`):**
  - `tools/dev/audio-bench/bench-amix-finalize.sh` (Part c: pure FFmpeg 5/30/60-min `amix` finalize).
  - `tools/dev/audio-bench/bench-replay-lab.sh` + `bench-replay-lab-inner.sh` (Parts a & b: isolated PipeWire replay save latency & peak temp disk for `device` vs `dynamic`).
  - `tools/dev/audio-bench/README.md`: usage + measured Part (c) table.

## 2. Tests & rebuild check results
- `GSR_UPSTREAM_URL=/tmp/shadowless-gsr-m2/src ./engines/gsr/build.sh --work /tmp/shadowless-gsr-m2-build`:
  - Patch application `0001..0420`: **PASS** (cleanly applied to GSR 6.2.1, tree `93051367da62e590145ffe9fd4dd8b51483232f0`).
  - Release binary compile: **BLOCKED (missing dep in sandbox)** — exact error: `./engines/gsr/build.sh: line 29: meson: command not found`. Opus can build on host.
- GSR C fixtures against freshly-patched `0420` tree (`SHADOWLESS_GSR_SRC=/tmp/shadowless-gsr-m2-build/src`):
  - `test_source_exclusion.py`: **5/5 PASS**
  - `test_audio_fix3.py`: **13/13 PASS**
  - `test_audio_stab.py`: **10/10 PASS**
  - `test_rc9_routes.py`: **21/21 PASS**
  - `test_audio_gain.py`: **7/7 PASS**
  - `test_audio_tags.py`: **3/3 PASS**
- Script syntax checks: `bash -n` on `tools/dev/audio-lab/{session,validate-route-recovery}.sh` and `tools/dev/audio-bench/{bench-amix-finalize,bench-replay-lab,bench-replay-lab-inner}.sh`: **PASS**.
- Not run here (need built GSR binary + host PipeWire/Wayland): `validate-route-recovery.sh` and `bench-replay-lab.sh` live execution.

## 3. Measured vs estimated numbers (Part c benchmark)
- **[Measured]** `tools/dev/audio-bench/bench-amix-finalize.sh 5 30 60` (7 AAC 160k stems -> 5 Groups buses, `PC` 3-input `amix` AAC 160k, other 4 buses + 320x180@30 video stream-copied, `/tmp` tmpfs):
  - **5 min**: `40.9 MB -> 29.2 MB`, peak extra `29.2 MB`, finalize **2.82 s** (`106.2x` realtime), `1.48` cores, `60.4 MB` RSS.
  - **30 min**: `245.3 MB -> 175.5 MB`, peak extra `175.5 MB`, finalize **16.56 s** (`108.7x` realtime), `1.51` cores, `67.3 MB` RSS.
  - **60 min**: `490.6 MB -> 351.0 MB`, peak extra `351.0 MB`, finalize **37.96 s** (`94.8x` realtime), `1.42` cores, `67.4 MB` RSS.
- **[Estimated]** On real 40 Mbps 1080p60 NVMe recordings, video stream-copy I/O adds ~25 s/30 min (matching the previously measured `42.4 s` / `9.28 GB` temp disk for 30 min in `docs/release/AUDIO_MODES_040.md:124`), so ~60 min of 40 Mbps video+audio finalize is ~80–90 s with ~18.5 GB peak temp disk.

## 4. Open issues & requests to Opus
- Build `gpu-screen-recorder` on the host with `./engines/gsr/build.sh` (patches `0001..0420`), then run:
  1. `tools/dev/audio-lab/validate-route-recovery.sh <built-gsr-bin> /tmp`
  2. `tools/dev/audio-bench/bench-replay-lab.sh <built-gsr-bin> /tmp`
- No Rust contract/adapter changes were needed for patch `0420` (source-level exclusion is transparent to the v1 contract and preserves all existing invariants).

## 5. M2c Addendum — Real dynamic engine launch & non-vacuous lab assertions
- **Root cause of lab-run1 failure (`.duo-inputs/lab-run1/RESULT.txt`)**: `validate-route-recovery.sh` and `bench-replay-lab-inner.sh` omitted `SHADOWLESS_DYNAMIC_AUDIO=1` and passed `-a app-inverse:shadowless-none -a default_input` (classic mode), so GSR never enabled dynamic per-app routing, patch `0419` inventories, or patch `0420` source exclusion.
- **Fixes**:
  - `tools/dev/audio-lab/validate-route-recovery.sh`: launches GSR with the exact `serve_unix.rs` + `gsr-adapter` dynamic env (`SHADOWLESS_DYNAMIC_AUDIO=1`, `SHADOWLESS_AUDIO_SPOOL_DIR`, `SHADOWLESS_AUDIO_APPS_FILE`, `SHADOWLESS_GAME_AUDIO_APP`, `SHADOWLESS_MICROPHONE_SOURCE=default_input`) and argv (`-a "name:Microphone|default_input" -a "name:PC (other)|default_output"`). Runs two passes:
    - `individual`: asserts `terminal-inventory-present` (`len > 0`), `route-unavailable-warning-present` (`Zen`), `excluded-app-no-stem-allocated` (`Secret`), `individual-stream-count` (`>= 4` streams with `Discord` + `Zen`), `video-valid`, `excluded-frequency-absent-everywhere` (`1540 Hz <= -40 dB`), `no-duplicated-audio`, `healthy-app-present`.
    - `groups`: runs the exact save-time FFmpeg category mix (`PC`, `Game`, `Chat`, `Music`, `Microphone`) and asserts `groups-bus-count` (exact 5 bus titles) plus all inventory/video/FFT invariants.
  - Added `--print-argv [individual|groups]` dry-run mode to `validate-route-recovery.sh` and `--print-argv [device|dynamic]` to `tools/dev/audio-bench/bench-replay-lab-inner.sh`; fixed `bench-replay-lab-inner.sh` dynamic launch to match.
  - `tools/dev/audio-lab/session.sh` left untouched (Opus's GPU edits preserved).
- **Sandbox verification**:
  - `bash -n` on both scripts: **PASS**.
  - `--print-argv` verified against `crates/core/src/serve_unix.rs:519-561`, `crates/gsr-adapter/src/backend.rs:358-370,686-703`, and `crates/gsr-adapter/tests/support/fake_gsr.rs:32,51`: **PASS**.
  - Host GPU lab re-run remains for Opus.
