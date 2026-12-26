# bench-lab: legacy 0.3 vs unified 0.4 capture benchmark

Runs one subject per run inside the isolated E2E lab (`../e2e-capture`: private sway, PipeWire, portal; no host
desktop, audio or input). A 60 fps marker (moving box, 440 Hz bed, flash + 2.4 kHz beep every 2 s) plays fullscreen.
- `bench-run.sh SUBJECT ENCODER OUT [LOAD] [MEASURE_S] [SAVES]`, where SUBJECT is `unified` (Core + engine),
  `unified-app` (plus the app) or `legacy` (the 0.3 app and its managed engine). It needs `BENCH_BUNDLE`,
  `BENCH_LEGACY` and `BENCH_LEGACY_LIBS`.
- Guards: one run at a time (flock). It will not start when GPU ≥ 70 °C, disk ≤ 15 G or memory ≤ 6 G. A run is
  stopped at GPU ≥ 85 °C. Every phase is bounded by a timeout.
- Settings are identical: portal, h264, mp4, 60 fps, CBR 8000 kbps, 30 s replay, AAC, system audio only (unified
  `audio_routing legacy`). Each run records its engine argv in `logs/1/engine-argv.txt`.
- In the sandbox, `bench.py` samples `/proc` at 1 Hz per role (CPU, RSS, PSS from `smaps_rollup`, context
  switches, I/O) and the source's mpv drop counters. It times the saves, then checks for leaked processes and
  leftover files after quit.
- On the host, `analyze.py` writes `summary.json` from `bench.json`, the nvidia-smi samples (`gpu.csv`, whole GPU)
  and the clips. Clip metrics: repeated frames (flash excluded), the longest freeze, pts gaps, 440 Hz gaps, audio
  pts discontinuities, and A/V offset (`../e2e-capture/sync.py`).
The E2E hooks are opt-in (`E2E_LIVE_ENTRY`, `E2E_EXTRA_RO`, `E2E_TIMEOUT`, `E2E_SKIP_REPORT`). With them unset,
E2E behaviour is unchanged.
