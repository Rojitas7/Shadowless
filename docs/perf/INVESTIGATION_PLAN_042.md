# 0.4.2 performance investigations: evidence, hypotheses, acceptance criteria (2026-12-11)

Inputs: CAPTURE_BENCH_20261211.md (artifacts `~/.local/share/dev-artifacts/shadowless/bench-20261211/`),
BASELINE_IDLE_20261211.md, CODE_HEALTH_040.md (c), source of upstream GSR 6.1.7/6.2.1 (mirror) and our patches.
No benchmark was repeated and **no optimisation is made on the release branch**; everything below is for 0.4.2.

## 1. Engine context switches: 318/s (unified, 6.2.1 + patches) vs 71/s (legacy, 6.1.7)

Facts:
- Same CPU (5.1 vs 5.3 %), same NVENC load, same frame pacing; only the wake count differs (x264: 531 vs 83).
- Bench configuration: system audio only, one AAC track, `-fm cfr`, 60 fps. The unified run's engine stderr has
  **no dynamic-audio lines** (`main-unified-app-gpu-1/logs/1/engine.stderr.log`), so the dynamic router threads
  (0409 discovery cadence 100 ms, 0412 checkpoints) are **not** the cause in this measurement.
- Only process-level `/proc/<pid>/status` counters were sampled: there is **no per-thread attribution** yet.

Source-level candidates (wakeups/s are upper bounds from the code, not measurements):

| # | candidate | where | est. wakes/s | in legacy too? |
|---|---|---|---:|---|
| H1 | Live-gain reader thread polls the levels file every 60 ms | patch 0303 `poll_audio_gain` | ~17 + file I/O | no (0.3 had no live gain) |
| H2 | Upstream 6.2.0 drift compensation: per-frame resampler work and sleep split in the audio read loop | `audio_capture.c` (00aa82e), `audio_resampler.c` | 47–94 | no (6.1.7) |
| H3 | `amix_thread` 5 ms sleep loop (`av_usleep(5000)`) | upstream `audio_capture.c` | 200 | only when `uses_amix` (a track merging several sources; 0101 keeps that for non-dynamic launches). Both bench configs have one source per track, so probably off in both — confirm per thread |
| H4 | 0201/0402/0408 `audio_device_sleep_until_next_frame` for the managed microphone path | patches | ~47 per mic | no |
| H5 | Upstream IPC thread `poll(…, timeout)` | `src/cli/ipc.c` | small | both |
| H6 | Main loop CFR pacing (`recorder_sleep_until_next_frame`) + PipeWire video stream thread | upstream | ~60 + ~60 | both |

Not attributed yet. By source reading, the differences active in this configuration are H2 (upstream 6.2.x) and H1 (ours, ~17/s); neither obviously explains +247/s alone, so measure before choosing a fix. H3 is the only single loop of the right size (200/s) — rule it in or out first.

**Investigation (one short lab session, deterministic):**
1. Per-thread attribution: sample `/proc/<engine>/task/*/{comm,status}` (`voluntary_ctxt_switches`,
   `nonvoluntary_ctxt_switches`) at t=35 s and t=95 s of the existing bench-lab run; name threads first
   (`pthread_setname_np` is absent upstream — map by `wchan` + stack via `eu-stack`/`gdb -batch` once). Add this as an
   opt-in sampler in `tools/dev/bench-lab/bench.py`, not a new tool.
2. Single-variable A/B on the same harness: stock 6.2.1 (no patches) vs patched 6.2.1 vs 6.1.7, same argv. That
   separates upstream (H2/H3/H6) from Shadowless (H1/H4).
3. If H3 dominates: upstream issue/patch — wait on a condition variable signalled when a source frame is pushed, or
   sleep one audio frame duration (21 ms at 48 kHz/1024) instead of 5 ms.
4. If H1 matters: Core already rewrites the levels file on change; replace polling with `inotify` on the file or an
   IPC request (fewer wakes, same semantics).

**Acceptance criteria (0.4.2):** at the bench configuration (portal, NVENC, 60 fps CFR, one system track):
engine voluntary context switches ≤ 120/s (≤ 1.7× legacy 71/s) **or** every thread > 20/s explained in the doc;
CPU ≤ legacy + 0.3 pp; e2e-capture scenarios 1–6 pass; A/V offset median ≤ 60 ms; save latency median ≤ 0.1 s;
no audio gaps or pts jumps (bench analyzers). Live gain changes still apply within 100 ms.

## 2. The two idle polling loops (app and Core)

| loop | where | rate | why it exists |
|---|---|---|---|
| App worker multiplex poll | `apps/shadowless-app/src/worker.rs:12` `POLL_INTERVAL = 30 ms` | ~33/s (≈1,990/min measured, BASELINE_IDLE) | one thread multiplexes two Core feeds + the command outbox with timeouts |
| Core idle wait | `crates/core/src/ipc/core.rs:664–694` | 20/s (50 ms) | shutdown handlers set an atomic; the loop re-checks it |

Also on demand: player pump 100 ms even off the player page (`player.rs:738–760`), engine adapter events 25 ms during a
session (`gsr-adapter/src/backend.rs:709–755`).

Proposal: wake-driven loops with the existing primitives — the app worker blocks on its channel(s) (`recv` with the
next real deadline), Core's signal handler writes to a self-pipe/eventfd the loop already polls; player timer only
while the player/editor page is visible (move its navigation-stop / render-context cleanup to the page transition
first, as CODE_HEALTH (c)1 notes).

**Acceptance (0.4.2):** idle resident app (hidden) ≤ 2 wakeups/s; idle Core ≤ 2/s; dashboard visible without playback
≤ 5/s; Ctrl-C/SIGTERM/`--quit` shutdown latency unchanged (≤ 0.5 s, quit-e2e A/B/T pass); feed reconnect within 1 s
(the `core_gone` and reconnect tests pass).

## 3. Recorder memory and buffering

Facts: engine PSS 274 MiB unified vs 275 legacy (NVENC), 189 vs 374 (x264, legacy frozen so not comparable); plateau
after ~5 min (+10 MiB, then +1 MiB) in both — not a leak trend. Replay buffer 30 s × 8 Mbit/s ≈ 30 MiB of packets;
the rest is CUDA/NVENC context and FFmpeg pools (upstream-shaped, same in legacy).

Shadowless-specific holders to measure, not change blindly: replay snapshot retained across eviction during a save
(0407 invariant), dynamic-audio stems spooled to disk (not RAM), managed microphone buffering bounded by 0408.

**Investigation:** `smaps_rollup` + `/proc/<pid>/smaps` grouped by mapping (anon vs `nvidia`/`cuda` vs file) at
buffer-full, during a 5-save burst, and after 10 min; repeat with 120 s replay. **Acceptance:** engine PSS growth
from buffer-full to 10 min ≤ 15 MiB; peak during a 5-save burst ≤ buffer-full + 64 MiB; PSS at 120 s replay ≤
buffer-full(30 s) + 4 × the packet-size delta.

## 4. Background application activity

Measured idle app ≈ 33 Hz (worker), dashboard pages poll system info 3 s / 500 ms only while those panels are shown,
audio discovery 5 s → 15 s back-off gated by capture/visibility (Core `audio_watch.rs`). Recovery/library metadata
duplicates (CODE_HEALTH (c)2) cost only at large libraries.

**Acceptance (0.4.2):** hidden resident app CPU 0.0 % over 60 s and ≤ 2 wakeups/s; a 5,000-clip library opens the
gallery in ≤ 1 s with ≤ one index read per page.

## 5. Order and ownership

1. Per-thread sampler + stock-vs-patched A/B (bench-lab, ~1 lab hour) → attributes §1. Claude (integration, lab).
2. App worker / Core wake-driven loops (§2) — bounded Rust change with existing tests; Codex-suitable (medium) with a
   brief naming `worker.rs`/`core.rs` lines and the acceptance numbers above.
3. Engine fix for whichever thread dominates (§1) — engine patch + upstream proposal; Claude, after 1.
4. Memory and library items (§3, §4) only if §1–2 numbers leave them as the top cost.
