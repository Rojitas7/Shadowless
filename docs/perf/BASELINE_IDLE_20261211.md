# Performance baseline 1: idle footprint, legacy 0.3 vs unified 0.4 (2026-12-11, Opus)

**Scope.** Resident idle with the dashboard visible and no capture. This is not a gameplay or capture benchmark:
capture-time CPU, GPU and latency need the bench-lab harness (queued) and GSR in the isolated E2E lab.

## Setup (reproducible: `bench-idle.sh 5 <outdir>`, raw data in `raw.txt`, machine in `env.txt`)
- **Machine:** Ryzen 5 5600X (12 threads), 15 GiB RAM, kernel 7.3.7-cachyos. Load average 0.29 at start. No
  concurrent builds, benchmarks or Codex jobs.
- **Environment:** `agent-gui` private headless sway, 1280x720, software rendering (llvmpipe), with a private HOME,
  D-Bus, runtime dir and PipeWire. Hyprland variables are stripped; no real devices.
- **Legacy:** 023bb25 Qt6 release build (`~/.cache/agent-scratch/20261211-legacy-build`; deviations in
  `PROVENANCE-BENCH.txt`). Run with `XDG_CURRENT_DESKTOP=KDE`. Single process. It shows a layer-shell overlay with
  Instant Replay off and runs a one-time GSR capability probe at start, which failed on llvmpipe.
- **Unified:** dev bundle from dd3d872 (stripped). Core uses `serve --backend mock` (no engine process) and the app
  runs `--core <sock>` with a visible dashboard and Instant Replay off.
- **Method:** settle 20 s, then 60 s of CPU from `/proc/*/stat` utime+stime (CLK_TCK=100, so resolution is
  0.017 %). VmRSS and PSS (`smaps_rollup`) are summed over the variant's processes. 5 rounds, alternating
  order each round.

## Results
| Metric | Legacy (n=5) | Unified (n=5) | Note |
|---|---|---|---|
| CPU % of one core, idle | median 0.000 (0.000–0.016) | median **0.133** (0.116–0.149) | both negligible in absolute terms |
| PSS | median 330.1 MB (311.1–332.6) | median **261.6 MB** (261.0–298.7) | unified about 21 % lower |
| RSS | median 374.1 MB (354.9–376.5) | median 277.6 MB (277.0–314.8) | RSS double-counts shared libraries; prefer PSS |
| Processes / threads | 1 / 35 | 2 / 57 | |
| Binary on disk | 2.7 MB app + Qt6 system libs | 36.3 + 7.1 MB (stripped) | Qt libs are shared with other apps |

## Attribution of unified idle CPU (one 60 s run, per-thread schedstat timeslices)
- App `shadowless-app-io`: about 1,990 wake-ups per minute, about 33 Hz. Cause: `worker.rs:12` `POLL_INTERVAL = 30 ms`.
- Core main thread: about 1,200 wake-ups per minute, 20 Hz. Cause: `ipc/core.rs:659` 50 ms poll of the signal
  shutdown flag (signal handlers only set an atomic).
- App main thread: 630 per minute. Presence and blocking threads: 120 per minute each. App `curl` thread: 60 per minute.
- Legacy's Qt event loop is event-driven and close to 0 wake-ups.

**0.4.2 candidate (energy, laptops).** Replace both polls with event-driven wake-ups: a signal thread (`sigwait` or
signalfd) posting to the inbox, and a blocking receive in the app io worker with Core events as the wake source.
Expected effect: idle CPU about 0.13 % to about 0, with fewer package C-state exits. It is not an RC9 blocker.

## Caveats
- Software rendering inflates memory for both apps (llvmpipe). GPU-accelerated numbers will differ; the direction is
  likely to hold, but this is unverified.
- Mock Core has no engine process. Legacy probed GSR once. Neither captured.
- One machine and one session type. 5 rounds gives medians with small spread; no significance test is claimed.

## Known finding carried forward (capture, not measured here)
E2E scenario 5 on **x264**: an intermittent 167 ms video freeze under the synthetic 4-worker load (2fa7fc5 baseline,
0410 and 0413). Attribution between source/compositor and encoder is pending; the bench-lab brief asks for per-frame
timestamps and frequency, legacy vs unified.
