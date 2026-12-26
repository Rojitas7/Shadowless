# Worker A Report — Milestone 3 (`aud041-m3`)

## 1. What changed
- **Task 1 — `audio-degraded` through Core + client event contract:**
  - `crates/core/src/ipc/audio_layout.rs`: attached `"path"` (the saved clip path) to the `ReplayAudioRouteUnavailable` payload emitted by `RecordedAudio::event(DynamicAudioEvent::Terminal)` (`{"reason":"ReplayAudioRouteUnavailable","path":...,"sources":[{"name":...,"reason":"route-unavailable"}]}`) and recorded it in `audio-effective`'s `degradation.recent`.
  - `crates/core/src/ipc/core.rs` (shared core file, minimal diff): on `Event::DynamicAudio(Terminal)` with non-fatal route warnings, Core emits an overlay toast (`"Replay saved with audio warning"`) and delivers `event audio-degraded <json>` once to every `Control` (`subscribe`) and `audio` (`subscribe-audio`) subscriber without discarding the clip. Added `degraded_replay_is_published_and_forwards_audio_degraded_to_control_clients` proving the clip is kept, published (`event clip ...`), and the `audio-degraded` payload reaches the `Control` client.
  - `docs/design/MIXER_INTERFACE_041.md`: added `## Client events` documenting the exact wire event name and JSON payload for Worker B.
- **Task 4 — Extended lab coverage (`tools/dev/audio-lab/validate-route-recovery.sh`):**
  - Covers all 5 scenarios in both `individual` and `groups` passes: (1) mid-buffer default sink switch (`lab_output -> lab_headset -> lab_output`), (2) late-starting `Spotify` (660 Hz), (3) restarting `Celeste` (880 Hz), (4) 2-stream `Zen` browser (1100/1320 Hz) with >0.7 s link drop (`route-unavailable`) followed by permanent `Zen#2` exit, and (5) pre-excluded `Secret` (1540 Hz, no stem, absent across whole clip) + live atomic exclusion toggle of `Spotify` (660 Hz, asserted `<= -40 dB` in final 1.5 s of every stream).
- **Task 2 — Realistic host GPU benchmark harness (`tools/dev/audio-bench/`):**
  - Extended `bench-replay-lab.sh`, `bench-replay-lab-inner.sh`, and `README.md` with moving 1080p60 synthetic video (`mpv`/`ffplay` in headless sway) + 5 app streams, 2/5/10-min buffers across `device`/`individual`/`groups`, simultaneous replay-during-recording scenario, `--quick` (2-min smoke), `--print-argv`, CSV output (`save_ipc_s`, `save_final_s`, `peak_disk_mb`, `cpu_pct`, `output_mb`, `mb_per_min`), and optional `shadowless-core` binary path (`LAB_CORE_BIN` read-only bind added to `tools/dev/audio-lab/session.sh` while preserving Opus's GPU recipe verbatim). Reuses `bench-amix-finalize.sh` for 30/60-min finalize (not re-run).
- **Task 3 — Direct in-GSR group mixing estimate (`docs/design/AUDIO_ARCH_041.md` §5):**
  - Grounded in M2 measurements (`2.82 s` / `16.56 s` / `37.96 s` audio-only for 5/30/60 min; `42.4 s` / `9.28 GB` temp disk for 30 min at 40 Mbps NVMe) and GSR fork code reading (`recorder.c`, `pipewire_audio.c`). Recommends **keeping save-time mixing (Hybrid C) for 0.4.1** due to late game-detection accuracy, safe failure mode, and high C-fork complexity; revisit only if host 5–10 min lab runs show a real bottleneck.

## 2. Tests run and results
- `cargo +stable test --manifest-path crates/core/Cargo.toml --lib degraded_replay_is_published_and_forwards_audio_degraded_to_control_clients`: **1/1 PASS**
- `cargo +stable test --manifest-path crates/core/Cargo.toml --lib audio_layout`: **12/12 PASS**
- `cargo +stable build --workspace`: **PASS**
- `bash -n` on `tools/dev/audio-lab/{session,validate-route-recovery}.sh` and `tools/dev/audio-bench/{bench-replay-lab,bench-replay-lab-inner}.sh`: **PASS**
- `--print-argv` dry-run on `validate-route-recovery.sh` and `bench-replay-lab.sh`: **PASS**

## 3. Open issues & requests
- **Host GPU lab runs (Opus):**
  - `LAB_RENDER_NODE=/dev/dri/renderD128 LAB_NVIDIA=1 tools/dev/audio-lab/validate-route-recovery.sh <gsr-bin> /tmp`
  - `LAB_RENDER_NODE=/dev/dri/renderD128 LAB_NVIDIA=1 tools/dev/audio-bench/bench-replay-lab.sh --quick <gsr-bin> /tmp` (and full 2/5/10-min run without `--quick`).
- **Worker B:** render `event audio-degraded` (`reason == "ReplayAudioRouteUnavailable"`, `path`, `sources`) per `docs/design/MIXER_INTERFACE_041.md` (`## Client events`).
- `contracts::ADVANCED_APP_AUDIO` remains `false`. No commits made.

## 4. M3b Addendum — Replay bench hang & realistic bitrate fixes
- **Root cause of 40-min hang**: `run_case` in `bench-replay-lab-inner.sh` ended with bare `wait`, which blocked forever on the infinite top-level `$MOTION_PID` (`mpv testsrc2`) after row 1 (`device`) finished.
- **Fixes**:
  - `tools/dev/audio-bench/bench-replay-lab.sh`: `mkdir -p "$1"` before `readlink -f` so non-existent base dirs never fail `mktemp`.
  - `tools/dev/audio-bench/bench-replay-lab-inner.sh`: replaced bare `wait` with `stop_pid_bounded` (SIGINT -> 5 s -> SIGKILL) on only `$pgsr` and `APPS_PIDS`; added bounded timeouts on startup (`15 s` -> `fail_startup`), IPC (`60 s`), `ffprobe` (`30 s`), `ffmpeg amix` (`180 s`), and `stop-recording` (`30 s`); added `-bm cbr -q 40000` (40 Mbps CBR) so 1080p60 produces realistic ~300 MB/min files even without portal scanout; added `mb_per_min < 20.0` sanity check (`fail_low_bitrate`).
- **Verification**: `bash -n` PASS; `--print-argv` diffed against `validate-route-recovery.sh --print-argv` (same dynamic env + `-w screen` + named `-a` tracks, plus `-s 1920x1080 -f 60 -r 120 -bm cbr -q 40000`). Ready for Opus host re-run.

## 5. M3c Addendum — Match working `validate-route-recovery.sh` argv + `--self-check`
- **Diagnosis (`.duo-inputs/bench2/*gsr*.log`)**: every case exited immediately with `gsr error: no usable output found` due to `-s 1920x1080 -bm cbr -q 40000` on `-w screen` in headless `session.sh`.
- **Fix**: matched `validate-route-recovery.sh`'s exact working argv (`-w screen -f 30 -r <secs> -c mkv -ac aac`), removed `-s`/`-bm`/`-q` and the `mb_per_min < 20` gate (realistic 40 Mbps video requires a portal/real-display capture source), and added `--self-check` (single 20 s `device` row).
- **Opus host command**: `LAB_RENDER_NODE=/dev/dri/renderD128 LAB_NVIDIA=1 bash tools/dev/audio-bench/bench-replay-lab.sh --self-check <gsr-bin> /tmp` (then `--quick` for 120 s across all 4 rows).
- **Expected CSV header**: `scenario,mode,buffer_s,replay_result,rec_result,save_ipc_s,save_final_s,peak_disk_mb,cpu_pct,output_mb,mb_per_min`

## 6. M3d Addendum — Shared startup helper + self-check diagnostics
- **Root cause (from GSR `src/recorder/capture_setup.c:157`, `src/utils.c:236-265`)**: `gsr error: no usable output found` occurs when `for_each_active_monitor_output_drm` finds zero connected DRM connectors with an active `CRTC_ID > 0` on `/dev/dri/card*` (e.g. host monitor DPMS/blanked, or bench `bash -s < file` + `mpv` stdin/compositor interference vs `validate-route-recovery.sh`).
- **Fix**: factored shared GSR startup/teardown into `tools/dev/audio-lab/lab-common.sh` (sourced by both `validate-route-recovery.sh` and `bench-replay-lab-inner.sh`); mounted `audio-bench` at `/bench` via `LAB_BENCH_DIR` in `session.sh` (eliminating `bash -s < file`); disabled `mpv` during `--self-check` and detached stdin (`--no-terminal </dev/null`); added `lab_dump_diagnostics` (`env`, `/dev/dri`, `/sys/dev/char`, `swaymsg -t get_outputs`, `gsr --list-capture-options`) on `--self-check` startup failure.
- **Host command**: `LAB_RENDER_NODE=/dev/dri/renderD128 LAB_NVIDIA=1 bash tools/dev/audio-bench/bench-replay-lab.sh --self-check <gsr-bin> /tmp`
