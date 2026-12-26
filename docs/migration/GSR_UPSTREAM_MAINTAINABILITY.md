# GSR engine: upstream maintainability review (read-only, 2026-12-11)

Scope: `engines/gsr` at `duo/b1pkg-claude` (identical series to dev 24f9263): upstream **6.2.1** (`663efa8`) plus
29 patches (0001–0007, 0100–0101, 0200–0201, 0300–0303, 0400–0413), ~13,000 patch lines. Deferred, not applied:
`deferred/0900` (6.1.7 live gain) and `deferred/0901` (KMS helper staging). Upstream mirror:
`~/.local/share/dev-artifacts/shadowless/gsr-upstream.git` (latest tag there: 6.2.1; not refreshed from the network for
this review). **No rebase, upgrade or patch rewrite was done; 0.4.0 keeps this series frozen.**
Complements CODE_HEALTH_040.md (b)10, which already lists the fold-up candidates.

## 1. What the series is

| group | patches | Shadowless-specific? | upstream equivalent? |
|---|---|---|---|
| Contract and lifecycle | 0004 (+0007) parent-death binding, 0005 engine contract + spool dir, 0006 spool path length | yes: Core supervision, capability probe (`shadowless_engine_contract|1`) | none upstream |
| Track metadata | 0001 track titles as `handler_name` | yes (Shadowless track naming) | none |
| Recording position | 0003 `shadowless-recording-position` IPC + collision-free names | yes (markers) | upstream has the IPC socket (6.2.x) but no position request |
| **Dynamic application audio** | 0002, 0100, 0101, 0300, 0301, 0302, 0400–0404, 0406–0413 | yes: late app discovery, stable tracks, spooled stems, durable saves, route verification | **none**: upstream has static `-a app:` only. This is ~85 % of the series. |
| Live gain | 0200 + 0303 (role gains read from a file by one reader thread every 60 ms) | yes | none (upstream has no runtime gain) |
| Managed microphone | 0201, 0405, 0408 | partly | **overlaps** upstream 6.2.0 `00aa82e Compensate audio device clock drift` (same file `audio_capture.c`, same read/sleep loop) |
| Stock behaviour guard | 0100 "restore stock replay timing, RAM retention, names" | yes: keeps the non-dynamic path stock | n/a — it is a fix-up of 0002 |

Everything is opt-in: `SHADOWLESS_DYNAMIC_AUDIO=1`, `SHADOWLESS_GSR_PARENT_PID`, `SHADOWLESS_AUDIO_*` variables; without
them the binary behaves like stock (0007, 0100). That is the right shape for a fork and should stay.

## 2. Overlap with upstream and redundant compatibility code

1. **x264 + `-p` plugin freeze (0.3).** Upstream 6.2.1 contains `f41980a Fix -encoder cpu with -p option`, the likely
   upstream fix for the 0.3 freeze attributed in CAPTURE_BENCH_20261211 (finding 3). 0.4 never passes `-p`, so no
   action — but it closes the open "mechanism not traced" item for 0.3: record it there.
2. **Microphone clock handling.** 0201/0402/0408 add `audio_device_sleep_until_next_frame`, capture-clock recovery and
   bounded buffering in the same loop upstream rewrote for drift compensation in 6.2.0 (`audio_capture.c` changed 230
   lines between 6.1.7 and 6.2.1; `audio_resampler.c` is new and 0402 edits it). Port evidence says both are needed
   today; on the next upgrade check whether upstream drift compensation makes part of 0201's recovery redundant
   (measure with `tests/test_microphone_overrun.py` + e2e scenario 2, not by reading).
3. **0100 exists only to undo 0002 side effects on the stock path.** Fold into 0002 when the series is regenerated.
4. **Live gain (0200/0303) vs deferred 0900.** PROVENANCE says "live gain … not applied (deferred/)": that refers to the
   *6.1.7* implementation; 0200/0303 are a new implementation. **Fix the wording** in PROVENANCE.md when the engine is
   next touched (documentation only; 0.4.0 can ship as is but the sentence is misleading for GPL readers).
5. No dead compatibility shims found for upstream versions older than 6.2.1 (the 6.1.7 fork was replaced, not layered).

## 3. Fragile integration points (Core ↔ engine)

| contract | where | why fragile |
|---|---|---|
| Log-line protocol (`shadowless_*` lines, audio inventories, route events) | engine stderr → `crates/gsr-adapter/src/backend.rs` (event loop 709–755) | free-text lines; a reworded upstream log or interleaving breaks parsing silently. Tripwires exist (`tests/test_engine_contract.py`) but are source-string tests. |
| Environment variables (9: `SHADOWLESS_DYNAMIC_AUDIO`, `_AUDIO_SPOOL_DIR`, `_AUDIO_APPS_FILE`, `_AUDIO_LEVELS_FILE`, `_GAME_AUDIO_APP`, `_FOUR_TRACK_AUDIO`, `_MICROPHONE_SOURCE`, `_MICROPHONE_FOLLOW_DEFAULT`, `_GSR_PARENT_PID`) | `gsr-adapter/src/{backend,process,lib}.rs` | unversioned except by the contract line; Core refuses dynamic audio without `shadowless_engine_contract|1` (good). |
| Upstream IPC socket (`-ipc`) + 0003 request | `src/cli/ipc.c` | upstream evolves this protocol (6.2.x); our request rides on it. |
| Replay buffer internals (RAM/disk, snapshot retention across eviction) | 0302, 0406, 0407 | deep edits in `replay_buffer_*.c`; upstream refactors here would conflict hardest and are invariants for save validation. |
| PipeWire graph handling | 0300, 0409–0413 (`pipewire_audio.c`, 12 of 29 patches) | the largest private surface; depends on PipeWire node/port semantics, not on GSR. |

## 4. Likely rebase conflicts (next upstream bump)

Ranked by (our patches touching the file) × (upstream churn 6.1.7→6.2.1):

1. `src/recorder/audio_capture.c` — 7 patches × heavy upstream churn (drift compensation). **Highest risk.**
2. `src/recorder/recorder.c` — 17 patches; upstream changed it lightly but it is the hub.
3. `src/pipewire_audio.c` — 12 patches; upstream rarely touches it (low conflict, high private surface).
4. `src/recorder/replay_save.c`, `src/replay_buffer/*` — 6–7 patches; conflicts whenever upstream fixes replay.
5. `src/recorder/muxer.c`, `src/encoder/encoder.c`, `src/cli/main.c` — moderate.

## 5. Making the next upgrade cheaper (proposals for 0.4.1+, none for 0.4.0)

1. **Regenerate the series as ~8 topic patches** (contract/lifecycle; metadata; position; dynamic audio core; dynamic
   audio durability/saves; route verification; live gain; microphone), keeping each original regression test. Gate:
   identical tree hash (`build.sh` prints `HEAD^{tree}`) for old vs regenerated series on 6.2.1 — zero behaviour change,
   cheap to prove. Order from CODE_HEALTH (b)10: 0403+0404, 0412+0413, 0007→0004, 0006→0005, 0100→0002.
2. **Move private logic out of upstream files** where it is already self-contained (`dynamic_audio.h`,
   `audio_spool.h`, `audio_inventory.h`, `audio_gain.h` exist): keep upstream files to call sites only. Reduces conflict
   area in `recorder.c`/`audio_capture.c` without changing behaviour.
3. **Version the log protocol**: prefix every machine line with the contract version and add a compiled fixture that
   parses real engine output (the Rust parser against a recorded stderr), replacing source-string tripwires.
4. **Upgrade procedure**: bump `UPSTREAM`, `git am` in a worktree, resolve, run `engines/gsr/tests/*`, then e2e-capture
   scenarios 1–6 on NVENC and x264 (`tools/dev/rc-verify --capture` covers 1,2,3,6 on a packaged build). Budget the
   `audio_capture.c` conflicts first.
5. Consider proposing the self-contained, generally useful pieces upstream (parent-death binding, track titles,
   recording position) — fewer private patches; owner decision, no action now.
