# Dynamic app-route lifecycle and audio integrity

Scope is Linux GSR dynamic application audio at Shadowless `c83394d`, including
0409–0411. The patched engine is `9b694a0` in
`~/.cache/agent-scratch/gsr-engine-merge-P8kg/src`. Engine `src/...` citations
are relative to that checkout. `GPU` and `CPU` refer to the saved NVENC and x264
runs `2fa7fc5+0411-20261210-185118-all-gpu-final` and
`2fa7fc5+0411-20261210-185535-all-cpu-final` under
`~/.local/share/dev-artifacts/shadowless/e2e-capture/`. Both used the private
PipeWire/Pulse graph and portal capture. The analysis uses saved E2E artifacts
and synthetic fixture source. The departure race has no physical validation.

| Behavior | Definition | Observed values | Mechanism | Reported? | Verdict |
| --- | --- | --- | --- | --- | --- |
| 1. Initial app-route setup | Already-playing apps acquire separate stems after the video clock starts. | S5 first audio relative to video, in attachment order: GPU 106.5 / 206.5 / 326.5 ms, CPU 106.5 / 226.5 / 326.5 ms. Across initial app events in both runs, 75–411 ms after Core logs Ready, with 100–151 ms between events. See `measurements/05-continuous-under-load.json` and `logs/*/core.log:5–8`. | One preparation job and a nominal 100 ms discovery tick, then registration, Pulse stream creation and native link negotiation. `src/recorder/recorder.c:1048–1065,1144–1156,1183–1232,2125–2134`. | App registration and the output timestamp are visible. S5 has `omitted:[]` in GPU `logs/5/engine.stderr.log:124`, CPU `:126`. | **Intentional lifecycle boundary.** Serial preparation is an implementation choice. |
| 2. Unreported audio at the edges | 0410 exempts short first-route setup. 0411 can discard a real loss still pending departure confirmation. | The code threshold is 500 ms for each timed interval. S3 succeeds with no omissions (GPU `logs/3/engine.stderr.log:66`, CPU `:67`). Those logs establish ordinary join/leave behavior. The amount of actual PCM lost in either edge case is unknown. | Setup timeout and pending-departure discard in `src/pipewire_audio.c:421–469,481–511,1113–1126`. | Short setup has no gap entry. A still-pending loss can disappear with the node. Confirmed losses and expired setup enter the save inventory on overlap. | **Intentional boundary** before the first route is usable. **Contract violation** if the departure heuristic hides a real established-route outage. |
| 3. Established route outage (0409 H3) | A previously usable route loses a required link in the saved interval. | S4 intentionally cuts and restores Chat's two links, then requests save. Both first saves fail with `Chat / route-unavailable`. A later window publishes with no omissions. GPU `logs/4/engine.stderr.log:53,81`, CPU `:54,82`. Recovery at 50 ms and 125 ms is covered by synthetic fixtures. | Loss callback timestamps, retained history, and window-overlap checks in `src/pipewire_audio.c:197–220,386–409,430–453,481–511,632–665`. | Yes for observed, retained outages overlapping the save, including brief recovery. The pre-confirmation departure race in row 2 makes an unconditional guarantee false. | **A real outage is an integrity failure.** Reporting and rejecting the affected save satisfies the contract. Suppressing a real overlapping outage violates it. |
| 4. Normal app startup and shutdown | Playback begins or ends inside a clip, with ordinary link teardown at exit. | S3 Music first audio is +10.3265 s GPU / +10.9398 s CPU. Tone runs are 10.4–13.8 s / 11.0–14.3 s, followed by silence to 16.7 s / 17.2 s. See `measurements/03-app-join-leave.json` and GPU `logs/3/engine.stderr.log:66`, CPU `:67`. | Clock offset on registration, silence padding after registration, and stable stem lifetime across node removal. `src/recorder/recorder.c:1057–1065,1100–1129`; `src/recorder/audio_capture.c:320–322,414–422`; `src/pipewire_audio.c:1113–1126`. | Included Music stem, no omission. A playback node and a registered capture stem have different lifetimes. | **Intentional lifecycle boundary.** |

## Contract basis

- **Initial setup and normal lifecycle.** The engine contract says a stem
  “discovered late starts at its media-clock offset” and “the capture thread no
  longer pads silence from time 0 for it.” Replay keeps the video clock origin
  for late and reopened sources. “Readiness covers initialization. Source
  availability and save completeness are tracked by later events.” There is no
  deadline for app discovery or attachment, no promise to backfill audible PCM
  before the first usable link, and no explicit rule for ordinary departure.
  The 250 ms recording coverage tolerance is relative to the required stream
  bounds, including the late stem's expected start. It is neither a cap on
  attachment latency nor an allowance for silent route loss. `ENGINE_CONTRACT.md:52–61,82–86,172–177`;
  `src/recorder/muxer.c:782–803`; `src/recorder/replay_save.c:119–131,346–357`.
- **Failure and reporting.** The engine contract says “A route still missing
  after 500 ms reports `reason:"route-unavailable"`” in the overflow/link
  paragraph and says “App route failures affect the recording save, even if a
  later retry restores audio.” For replay, “Any overlapping route outage
  affects the save even if the route has already recovered.” Failed app setup
  must identify the source and fail an affected recording save when the source
  cannot be included. The contract leaves first-link grace and how to distinguish
  teardown from an outage implicit. It gives no exemption for an actual outage
  on a previously usable route just because the app exits soon after. Inventory
  counts retained packets and coverage. Silence can carry valid packets, so
  those counts cannot prove PCM integrity. `ENGINE_CONTRACT.md:45–50,164–169,187–209`.
- **Core and the migration docs.** `CORE_AUDIO_ROUTING.md:241–248,310–335`
  describes v1 and the app registration and failure events. For this engine,
  positive Ready supersedes the old activity-based confirmation description
  (`crates/gsr-adapter/src/lib.rs:492–505`, `crates/core/src/ipc/audio_layout.rs:114–121`).
  `DYNAMIC_AUDIO_REVIEW_PHASE_A.md:17–27` calls out startup/reopen timing,
  preservation of the video origin, and moving server waits off publication.
  `AUDIO_PARITY_PLAN.md:19–23` includes `first_audio_frame_us` in the internal
  recording manifest and promises no drop or duplication for overflow at the
  stem cap. That promise applies to overflow routing. The terminal inventory
  has no explicit late-join or first-link timestamp.

## 1. Where attachment time goes

1. **Engine discovery and scheduling.** PipeWire supplies the registry.
   GSR iterates known playback nodes and selects one unseen app. A single
   detached worker prepares its codec and a private Pulse context. The next
   job can start only once the recorder consumes the previous result. A job
   that finishes between ticks waits for the next tick. The recorder assigns a
   stable index and clock offset, starts the track, and activates the native
   route before emitting the app event. `src/pipewire_audio.c:1554–1568`;
   `src/recorder/recorder.c:1048–1065,1100–1135,1144–1232,2125–2134`.
2. **Pulse input and native links.** Setup opens a per-stem `gsr-combined-*.monitor`
   Pulse context with autoconnect disabled and waits for context readiness and
   server info. The stream itself is created lazily in the capture read path.
   Its ports must exist before GSR can link the app to that input. Link readiness
   requires a bound, negotiated owned link on each required port. For S5, the
   playback streams already existed seconds earlier. The three engine app
   inputs took **94–134 ms** from Pulse `SET_CLIENT_NAME` to `CREATE_RECORD_STREAM`
   and **3.4–5.4 ms** from create request to reply. Consecutive create requests
   were 100/138 ms apart on GPU and 140/105 ms on CPU. This brackets the wait
   around engine publication and Pulse input setup. The logs lack timestamps for
   individual discovery job completion, native link readiness and first PCM,
   so the exact split among setup, tick scheduling, negotiation and buffering
   is unknown. `src/recorder/audio_capture.c:342–369,731–745`;
   `src/sound.c:249–295,366–437`; `src/pipewire_audio.c:271–273,516–551,1513–1525`;
   GPU `logs/5/pipewire-pulse.log:170–362,572–738`, CPU `:168–343,551–717`.
3. **Core and IPC.** The adapter consumes the app event, updates the choices
   file, and forwards it. Core records the stem for classification and display.
   There is no per-stem request/ack gate. S5 `logs/5/requests.log:13–23` on both
   runs shows the recording start and status queries followed by stop. Core's
   timestamp is receipt time. The broad 0.13–0.41 s / ~140 ms summary describes
   the attachment scale. It is not the exact S5 packet range or a fixed interval.
   `crates/gsr-adapter/src/lib.rs:642–652`, `crates/gsr-adapter/src/process.rs:72–86`,
   `crates/core/src/ipc/audio_layout.rs:68–80`.

The per-stem dependency on its own input and ports is necessary. Serializing
every app's preparation is optional. Independent preparation could overlap
while the recorder still publishes stable indices, attaches spools, activates
links and handles STOP in a controlled order. The existing Phase A review and
0409's detached worker design explain why simply moving the waits back to the
recorder thread would regress shutdown (`src/recorder/recorder.c:1144–1169`).

## 2. Exact limits of the unreported intervals

- **0410 first link.** For each eligible playback node, the timer starts at
  the first failed reconciliation of an **active** route while `ever_routed`
  is false. If it becomes ready or the node leaves before 500 ms, setup is
  discarded as normal and live audio produced during that interval can be
  absent with no omission. At 500 ms or later, the next evaluation of readiness
  or node removal promotes the interval from its original start. Once promoted,
  a save overlapping it fails even after relink or departure. A save checked
  within the grace period can already have succeeded. The 500 ms clock excludes
  time before the first attempt, including discovery backlog and worker setup.
  So 500 ms is **not an end-to-end bound** on missed initial PCM. A named app
  below the cap normally has no remainder fallback while waiting, and a source
  that leaves before ever being seen can have no stem or route timestamp. A
  recording STOP with an in-flight job has its own `discovery-pending-at-stop`
  omission. `src/pipewire_audio.c:311–330,421–469,516–551,1118–1123`;
  `src/recorder/recorder.c:1728–1738`;
  `engines/gsr/tests/test_route_startup.py:31–37,113–135`.
- **0411 departure.** An established owned link falling below negotiated state
  or being removed can be marked as possible departure. GSR timestamps the
  loss immediately and requests `pw_core_sync`. If the playback node disappears
  with that marker still set and **less than 500 ms** since the timestamp, GSR
  discards the interval. This can hide the tail from the first loss until the
  app actually stops producing audio, only for the affected route and only in
  that ordering. The effective race is removal ahead of confirmation, often
  one server round trip. There is no blanket 500 ms post-loss exemption. A
  matching server reply, a recovered link callback, an explicit link error that
  confirms the pending loss, or expiry preserves the loss for overlap checks.
  Replay and recording inventory collection try to drain pending PipeWire events
  with a sync wait of up to one second. A still-present pending outage counts if
  sync fails. `src/pipewire_audio.c:29–38,197–220,474–511,535–539,638–657,1113–1126,1157–1177`;
  `engines/gsr/tests/test_route_departure.py:30–43,137–175`.

GPU and CPU S3 show ordinary departure accepted, and S4 shows confirmed loss
rejected. Neither run isolates real PCM loss followed by exit before the sync
reply. The false-negative tail follows from the removal predicate and the
fixture's event ordering. Its frequency and missing PCM duration are unknown.

## 3. Per-save inventory and short recovery

- **Within the debounce:** a callback opens the interval. Recovery moves it
  to history even if the 500 ms legacy `app-failed` event never fires. The 0410
  fixture checks a 125 ms gap while open and after recovery.
  `src/pipewire_audio.c:430–453`; `engines/gsr/tests/test_route_startup.py:34–35,124–131`.
- **Before the next poll:** the timestamp originates in the owned-link
  callback. 0409's fixture sends a 50 ms negotiated-state loss/recovery pair
  with no discovery tick between them. 0411 also tests recovery before the
  confirmation reply followed by departure. `src/pipewire_audio.c:197–220,481–511`;
  `engines/gsr/tests/test_audio_fix4.py:155–156,218–247`;
  `engines/gsr/tests/test_route_departure.py:153–175`.
- **Departure after a real loss:** removal saves a confirmed interval, even
  within 500 ms. Removal before confirmation can erase it as described above.
  The tests cover a surviving node whose sync reply precedes departure, plus
  removal before reply treated as teardown. They give no PCM oracle for that
  second ordering. `src/pipewire_audio.c:1118–1126`;
  `engines/gsr/tests/test_route_departure.py:30–40,150–175`.

Replay checks overlap against its saved packet window before publishing.
Continuous and simultaneous recording use their latched wall-clock interval
and the same route history, then fail finalization on omissions. History
eviction and allocation failure retain a conservative range so overlap can
still reject the save even when the exact source is unavailable. This covers
observed route failures. Loss without a route signal, such as PCM missing while
the graph still appears healthy, is outside H3's detection mechanism.
`src/recorder/replay_save.c:230–234,260–279`; `src/recorder/recorder.c:721–725,1691–1703,1728–1744,2207–2210`;
`src/pipewire_audio.c:370–409,632–665`; `engines/gsr/tests/test_audio_fix4.py:158–195`.

In S4 the harness verified new active Chat links before the first save. Both
engine failures have `path:null`, `reason:"incomplete-replay"` and a Chat
omission without a preceding legacy `app-failed` line. The exact wall-clock
gap is unknown. Core returns a failed save with no published clip. After a
21 s wait on a 16 s buffer, the recovered window succeeds. The adapter uses
engine terminal inventory for completeness and avoids promoting the legacy
route warning to a permanent session flag. The failure details in these runs
are in engine stderr. Core's failed request log carries the generic error.
`tools/dev/e2e-capture/session.py:344–385`; both `measurements/04-route-interruption.json`
and `logs/4/{graph-before-outage.json,graph-after-relink.json,requests.log:23–26,core.log:9–12}`;
`crates/gsr-adapter/src/lib.rs:462–489,603–611,628–633`.

## 4. What the normal clip contains

A clip spanning a join has a late stem on the shared video timeline. Before
the first packet, the listener hears silence from the absence of stream data.
After registration, the capture thread can encode silence when there is no
input, including after a clean departure. The stem can continue to clip end
with its existing identity, including if the same app returns. Normal absence
produces no omission. On both S3 clips, the analysis explicitly pads the
pre-stream timestamp gap for its `runs` display. The Music stream begins at
10.320 s GPU / 10.933333 s CPU in ffprobe and lasts 6.420 s / 6.320 s, so
the long lead is a timestamp gap and the post-tone interval is encoded audio
with silence. Both inventories include Music with zero omissions. The other
app stems remain audible. `tools/dev/e2e-capture/audio.py:55–71,101–114`;
`ffprobe/03-app-join-leave.json` in both runs; S3 evidence in the table.

## Ranked recommendations

| Rank | Release | Recommendation | Value and risk |
| --- | --- | --- | --- |
| 1 | 0.4.0 | Document the lifecycle boundary in the contract. Spell out Ready, late PTS, first-attempt grace, ordinary departure, and the outstanding loss-before-departure ambiguity. | High value, low risk. Avoids interpreting packet coverage or the 500 ms diagnostic as a PCM guarantee. |
| 2 | 0.4.1 | Add evidence and tighten confirmed-loss handling at departure. Exercise real loss immediately followed by node removal and distinguish it from normal teardown before changing save rejection. | High integrity value, medium/high risk. A blunt rule would revive false save failures on app exit. |
| 3 | 0.4.1 | Expose optional late-join/setup metadata in terminal inventories. Capture the known media-clock boundary and distinguish first packet from observed route readiness. Keep `omitted` for failures. | Medium value, medium risk. Makes a late stem explainable while preserving save semantics. Neither timestamp proves when audible PCM began. |
| 4 | 0.4.1 | Instrument the discovery, Pulse and native-link phases, then consider bounded parallel preparation or publication on worker completion. | Medium value, higher concurrency risk. Preserve index ordering, spool ownership, STOP and route isolation. |
| 5 | 0.4.0 | Leave initial attachment scheduling and normal join/leave behavior unchanged for this release. Track the departure false negative explicitly. | Low change risk. Keeps expected saves working and retains the documented residual integrity risk until it can be tested. |
