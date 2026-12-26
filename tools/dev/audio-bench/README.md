# Audio benchmark harness (`tools/dev/audio-bench/`)

Measures the cost of Shadowless's Hybrid (C) audio pipeline (save-time `Groups` `amix` finalize vs `Individual` and `device` Dual capture) to inform whether direct in-recorder group mixing in GSR is worth building later.

## Scripts

1. **`bench-amix-finalize.sh`** — Long-recording save-time `amix` finalize (pure FFmpeg, 5/30/60 min).
   ```bash
   tools/dev/audio-bench/bench-amix-finalize.sh 5 30 60
   ```
2. **`bench-replay-lab.sh`** — Realistic host GPU lab benchmark inside `tools/dev/audio-lab/session.sh` (moving 1080p60 synthetic video + 5 app streams; 2/5/10 min buffers in `device`, `individual`, and `groups` modes + simultaneous replay-during-recording; CSV output; never touches host audio).
   ```bash
   # Smoke run (2-minute buffer only):
   LAB_RENDER_NODE=/dev/dri/renderD128 LAB_NVIDIA=1 \
     tools/dev/audio-bench/bench-replay-lab.sh --quick /path/to/gpu-screen-recorder /tmp

   # Full run (2, 5, 10 min + simultaneous recording):
   LAB_RENDER_NODE=/dev/dri/renderD128 LAB_NVIDIA=1 \
     tools/dev/audio-bench/bench-replay-lab.sh /path/to/gpu-screen-recorder /path/to/shadowless-core /tmp

   # Sandbox dry-run (argv/env check):
   tools/dev/audio-bench/bench-replay-lab.sh --print-argv
   ```
   - **Core vs direct GSR:** Passing `[core-bin]` binds `shadowless-core` read-only at `/core-bin` inside `session.sh` (`LAB_CORE_BIN`); the default script drives GSR directly over IPC and runs the exact `MediaService::mix_recording_categories_with_progress` FFmpeg finalize step for `groups` so `save_ipc_s` (engine) and `save_final_s` (engine + save-time mix) are measured cleanly without needing a portal/UI session. Full Core IPC overhead (event routing + SQLite/library filing) adds negligible wall time (<10 ms) and is covered by `crates/core` unit tests.

## Measured results (Part c — `bench-amix-finalize.sh 5 30 60`, `/tmp` tmpfs, 2026-12-13)

Synthetic 7-audio-stream MKVs (AAC 160 kbps, 320x180@30 ultrafast video stream-copied) finalized via the exact `MediaService::mix_recording_categories_with_progress` command (`PC` = 3-input `amix=inputs=3:normalize=0:duration=longest` re-encoded to AAC 160 kbps; `Game`/`Chat`/`Music`/`Microphone` stream-copied; `shadowless_audio_layout` v2 tag):

| Duration | Input MB | Output MB | Peak extra MB | Finalize time | Speed | CPU cores | Peak RSS |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 5 min | 40.9 | 29.2 | 29.2 | **2.82 s** | 106.2x | 1.48 | 60.4 MB |
| 30 min | 245.3 | 175.5 | 175.5 | **16.56 s** | 108.7x | 1.51 | 67.3 MB |
| 60 min | 490.6 | 351.0 | 351.0 | **37.96 s** | 94.8x | 1.42 | 67.4 MB |

Audio-only finalize scales linearly at ~0.55–0.63 s/min (~95–109x realtime) with <70 MB RSS. On real 40 Mbps 1080p60 NVMe recordings, video stream-copy I/O adds to wall time and temporary disk equals output clip size (previously measured in `docs/release/AUDIO_MODES_040.md:124` at 42.4 s and 9.28 GB temp disk for 30 min).
