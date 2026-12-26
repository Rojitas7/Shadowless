# Capture benchmark: legacy 0.3 vs unified 0.4 (2026-12-11)

**Setup.** Both apps ran in the isolated E2E lab. The lab has a private headless sway on the GTX 1650 (driver
620.85.02), a private PipeWire and portal, and no host desktop, audio or input. Harness: `tools/dev/bench-lab`
(commit a15b5dc). Raw data, per-run logs, the clips and the exact matrix script (`matrix.sh`) are in
`~/.local/share/dev-artifacts/shadowless/bench-20261211/`.

**Subjects.**
- **Unified:** Core and app from `dev/0.4.0-unified` acdd533, a release build (`build-dev-linux.sh`). Code up to
  5d2b5d7 differs only in diagnostics rendering. The engine is GSR 6.2.1 with patches 0001–0413 (sha256 in the
  bundle's `PROVENANCE.txt`).
- **Legacy:** the 0.3 Linux release build at 023bb25 with its managed engine (GSR 6.1.7, 1d4946a1) and overlay plugin.
  app `8fb9b7fd…`, engine `3df1df71…`, plugin `5f2998a7…`.

**Identical settings.** portal, h264, mp4, 60 fps, CBR 8000 kbps, 30 s replay buffer, AAC at the default bitrate,
system audio only (one track). The lab passes `-encoder gpu|cpu -fm cfr` to both. Each run records its engine argv
(`logs/1/engine-argv.txt`). Remaining argv differences are inherent to each app:
- legacy passes `-p <overlay plugin> -cursor no` and `-a "name:PC|default_output"`;
- unified passes `-restore-portal-session yes`.

**Workload.** A 60 fps marker plays fullscreen: a box that moves every frame, a continuous 440 Hz tone, and a flash
plus 2.4 kHz beep every 2 s. Each run lets the buffer fill for 35 s, then samples for 60 s at 1 Hz and saves 5 clips.
Runs were strictly sequential (flock), with guards on GPU ≤ 70 °C at start, disk and memory, and a stop at
85 °C. GPU peak was 42 °C. `unified-app` is Core, the engine and the app, which is the fair counterpart to the legacy
app.

## Results (mean ± sd over repetitions)

| metric | unified-app GPU (n=3) | legacy GPU (n=3) | unified-app x264 (n=3) | legacy x264 (n=3) |
|---|---|---|---|---|
| CPU %, all processes | 5.1 ± 0.1 | 5.3 ± 0.0 | 47.2 ± 0.1 | 23.1 ± 0.1 ⚠ |
| CPU %, app + Core | 0.1 | 0.3 | 0.1 | 0.3 |
| PSS MiB total (RSS) | 434 (599) | 438 (612) | 351 (514) | 541 (706) |
| PSS MiB engine | 274 | 275 | 189 | 374 |
| PSS MiB app + Core | 161 (app 156 + Core 5) | 163 | 162 | 167 |
| engine context switches/s | 318 | 71 | 531 | 83 |
| GPU util % / NVENC % (whole GPU) | 21.6 / 13.2 | 21.9 / 13.0 | 29.1 / 0 | 32.1 / 0 |
| VRAM over idle, MiB (max) | 205 ± 34 | 167 ± 2 | 122 ± 24 | 89 |
| repeated frames % (longest run) | 0.1 (1) | 0.2 (1) | 0.0 (0–1) | **100 (≈1890)** |
| pts gaps, audio gaps, audio pts jumps | 0, 0, 0 | 0, 0, 0 | 0, 0, 0 | 0, 0, 0 |
| A/V offset median ms (max) | 40 ± 3 (60) | 75 ± 14 (80) | 50 ± 12 (64) | n/a (frozen video) |
| clip size MB (30 s) | 31.8 | 31.9 | 18.5 | 0.7 |
| save latency s, median (max) | 0.050 (0.050) | 0.156 (0.157) | 0.033 (0.035) | 0.157 (0.207) |
| quit time s | 0.42 | 0.46 | 0.27 | 0.36 |
| leaked processes / runtime and tmp leftovers | 0 | 0 | 0 | 0 |

**Other runs.**
- **Core-only reference** (unified without the app, GPU, n=1): CPU 5.0 %, PSS 288 MiB (Core 5, engine 283).
- **x264 with 4 busy CPU workers** (n=2 each): unified 47.9 % CPU and clean video; legacy 26.2 % CPU and still
  100 % frozen.
- **Sustained 10 min on the GPU encoder** (n=1 each):
  - CPU: unified 4.9 %, legacy 4.8 %.
  - PSS per window, unified engine/app: 0–60 s 273.8/155.5, 240–300 s 283.5/158.5, 540–612 s 284.6/158.6 MiB.
  - PSS per window, legacy engine/app: 275.4/162.9, 285.1/163.4, 286.2/163.5 MiB.
  - Both engines grow about 10 MiB in the first 5 min, then about 1 MiB in the next 5: a plateau, not a leak trend.
  - Neither run froze; each clip has two 10 ms 440 Hz dips in both subjects. Likely cause, not confirmed: the source
    file's loop seam at 125 s, which only these longer runs cross.
- Raw table of all groups: `aggregate.md` in the artifact directory.

## Findings

1. **Recording performance is at parity with the NVENC encoder** (the default path): same CPU, PSS, GPU and NVENC
   load, frame pacing, and audio continuity. Unified is better on:
   - A/V offset: 40 ms against 75 ms;
   - save latency: 50 ms against 156 ms (see the limits below);
   - engine context switches: 318/s against 71/s, which is worse. CPU cost is identical, so this is a 0.4.2
     wake-up item, not a regression in throughput.
2. **Unified's idle memory advantage does not carry into capture.** During capture the app and Core total about
   161 MiB, against legacy's app at 163; the engine dominates in both.
3. **x264 freeze: reproduced, but in legacy 0.3, and attributed.** Every legacy x264 clip is a single uniform gray
   frame (luma 44). x264 reports 100 % skip and 20 kb/s, while capture reports 60 fps with damage.
   - Single-variable A/B with the legacy engine alone (same argv, env and x264): with the overlay plugin loaded, the
     video is 100 % frozen; without it, 0.05–0.1 % single repeats and normal 19 MB clips. The plugin reports
     `draws=0`, so loading it alone breaks the CPU frame path.
   - Unified never passes `-p`. Its x264 clips are clean in replay and in E2E scenario 5 (recording under load,
     2 of 2 runs: 0.15 % and 0.05 % single repeats).
   - The earlier unified freeze report did not reproduce at this revision.
   - No fix assigned. The exact mechanism inside GSR 6.1.7 plus the plugin's CPU path was not traced.
4. **x264 cost:** unified x264 uses about 47 % of a core at 1280x720@60 and writes clips of 18.5 MB. Legacy's lower
   CPU figure only reflects encoding a frozen frame.
5. **Cleanup:** no leaked processes, sockets or temporary files in any run, for either subject.

## Limits

- **Save latency is not measured the same way.** Unified: from the `save` request to Core's published-clip event.
  Legacy: from the `--save` CLI call (process start included) until the file is complete.
- **GPU numbers are whole-GPU.** They include the host desktop on the same GPU (idle baseline 0 % util, 323 MiB),
  plus the lab compositor and the mpv source.
- **One machine and one resolution** (1280x720 in a headless lab). No game load and no real KMS capture. RSS and PSS
  come from `/proc/<pid>/smaps_rollup`.
- **Source drops** (mpv `frame-drop-count`, 110–240 per run) vary run to run in both subjects. They come from the
  headless source and cannot be attributed to either recorder.
- **Revisions:** Unified Core/app is acdd533 code; legacy is the 023bb25 build. The sustained and diagnostic runs
  are n=1 or n=2.
