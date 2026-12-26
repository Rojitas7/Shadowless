# RC9 engine re-review

Scope is 0408 followed by 0409. Patch citations use patch-file line numbers.
Engine source citations refer to the combined tree ending at 0409 (`3c5e3bf3`).
The route lifecycle document supplies context for 0410 and 0411.
[0408](../../engines/gsr/patches/0408-Bound-managed-microphone-buffering-and-wait-for-PCM.patch)
[0409](../../engines/gsr/patches/0409-Preserve-dynamic-audio-across-drains-and-route-outages.patch)

## 1. Five G3 items

| Item | Disposition | Evidence |
| --- | --- | --- |
| H1 · START during drain | **Confirmed.** The recorder leaves the START in the request slot until drain and finalization end. Discovery continues during drain, new stems skip the closing spool, and STOP latches the closing media end and any pending discovery omission. | 0409:292–312, 445–480, 520–529 |
| H2 · Late spool-open failure | **Confirmed.** The affected recording gets a `spool-open` omission and fails. The app keeps its live stem and route, so the next recording can open a new spool. A failure reopening an existing spool also stays local to that recording. | 0409:256–267, 301–312 |
| H3 · Loss and recovery within 500 ms | **Finding, medium.** The original between-polls case is fixed once PipeWire delivers the loss callback. Both save paths now check overlapping intervals independently of the diagnostic debounce. Delivery and route lifecycle still leave gaps in the standalone pair, detailed below. | 0409:61–77, 151–185, 205–217, 428–461 |
| H5 · STOP waits on discovery | **Confirmed.** STOP and destroy abandon an in-flight private job through the atomic exchange. The worker can finish after teardown and clean up independently. Live route staging runs on the recorder thread under the router lock without a server round trip. | 0409:319–356, 360–417, 530–536 |
| Outage retention · Pinned pruning | **Confirmed for the bound.** The router retains at most 1,024 closed entries, reuses the oldest allocation at capacity, and still rejects overlaps with evicted history. The summary can reject healthy windows as described in section 3. | 0409:17–31, 88–145, 190–201, 503–509 |

- **Medium — A save can validate before the link-loss event is dispatched.**
  A required established link drops while the app still produces PCM. The capture
  path can already have a gap while the PipeWire thread has yet to deliver the
  loss event. The save check locks the local loop and reconciles cached link state.
  It can see the cached ready link, find no omission, and publish. Drain pending
  graph callbacks with a bounded server barrier before the inventory check and
  treat an unresolved check as incomplete. The fixture delivers loss and recovery
  synchronously and explicitly reconciles before querying history.
  `0409:69–77,160–185,190–201,428–441`, `src/pipewire_audio.c:565–589`,
  `test_audio_fix4.py:218–247`.

- **Medium — Ordinary app lifecycle can fail a healthy save with the standalone pair.**
  A newly activated stem can be missing its first link for 100 ms. Reconciliation
  opens and then records that interval, and a save spanning it fails even though
  PCM delivery was healthy throughout the stem's usable lifetime. An exiting app
  can also lose its link or port before the output-node removal arrives. 0409
  opens an outage on that event and node removal closes it into history. Distinguish
  first attachment and normal departure from loss of an established route. The
  lifecycle document describes the subsequent 0410 and 0411 handling.
  `0409:61–77,151–185,205–217`, `src/pipewire_audio.c:407–429,455–485,1034–1043`.

- **Medium — A pause-only outage can fail a recording.** For example, a continuous
  recording pauses from wall time 20 to 30, and an established app route drops
  from 22 to 23 and fully recovers before resume. The recording contains no media
  from that pause, but the latched wall interval includes the outage and finalization
  rejects the recording. Intersect outages with unpaused capture intervals.
  `0409:428–461,512–519`, `src/recorder/recording_clock.c:55–80`.

## 2. Risk A · Private recorder setup

**Not a problem.** `recorder_discover_audio_thread` is the sole caller of
`recorder_prepare_app`. The function constructs one APPLICATION input with a
STEM route. That makes the setup single-source and bypasses mux stream creation,
metadata writes and encoder registration. The aggregate initializer zeroes the
rest of the recorder. Setup uses the copied FPS, codec, bitrate, owned FFmpeg
options, offset flag, and explicit dynamic mode. The NULL router is deliberate.
The application-input helper opens the private input, stores its route name and
activation callback, and returns without touching a live router. The fixed-track
setup is the other `recorder_setup_audio_track` caller and uses the live recorder.
`0409:218–225,325–339,391–405`, `src/recorder/recorder.c:489–557,967–975`,
`src/recorder/audio_capture.c:691–745`.

**Not a problem on failure or teardown.** Job allocation, option-copy, and
thread-create failures release what they acquired. On preparation failure the
job owns the partial track. Its destructor handles the initialized device
count, frame and codec pointers, and private Pulse handle. A failed live stage
leaves the job's router NULL and frees the staged names. If staging succeeds
but track allocation fails, job teardown removes the staged route. If capture
thread start fails after transfer, registration cleans up the stored track and
zeros the job's copy. Success transfers ownership and zeros that copy as well.
STOP and destroy both use the same abandonment helper. If READY wins, the
recorder frees the job. If ABANDONED wins, the worker frees it after opening
returns. No worker access follows READY publication except on the worker-owned
ABANDONED path. The stall test substitutes setup and deinit, so it verifies
handoff and option lifetime. The production field and cleanup trace is static.
`0409:319–356,360–417,420–425,530–536`,
`src/recorder/recorder.c:1057–1092,2181–2186,2216–2222`,
`src/recorder/audio_capture.c:792–819`, `test_audio_fix4.py:111–153`.

## 3. Risk B · Healthy gap rejected after eviction

**Finding, medium — Yes.** Consider this ordering with all other replay
validation checks passing.

1. The router closes an outage at `[10.0, 10.1]`. It is still in live history
   when a save clones a fully healthy packet window `[20, 30]`.
2. The save worker stalls in muxing or file validation before its route check.
   The in-flight save pins pruning. The router closes another outage at
   `[31.0, 31.1]`, then closes 1,024 more intervals under churn while the worker
   is still stalled. The first two records are now evicted.
3. The summary becomes `[10.0, 31.1]`. Every real outage is outside the clone,
   but the summary intersects it. The worker adds `PipeWire route history /
   route-unavailable` and rejects the save as incomplete.

Scope the eviction summary to the pinned save or latch its omissions when the
snapshot window is known. A bounded list of disjoint eviction ranges can
preserve gaps for other windows, with conservative fallback at saturation.
The existing fixture checks rejection inside evicted history and acceptance after
all outages. It does not query a healthy gap between evicted entries.
`0409:95–124,142–145,190–201,503–509`,
`src/recorder/recorder.c:1911–1924`, `src/recorder/replay_save.c:230–234,260–279,313–323`,
`test_audio_fix4.py:249–270`.

## 4. Managed microphone

- **Confirmed — Request and wait bounds.** The request is one fragment per
  codec frame and eight fragments of server capacity. The size guard rejects
  zero and prevents overflow into Pulse's `UINT32_MAX` sentinel. At 480 stereo
  S32 samples per frame this requests 3,840 and 30,720 bytes, or 10 and 80 ms at
  48 kHz. The server negotiates its effective size. For a ready stream the
  reader reuses one monotonic frame deadline across every empty peek and bounded
  poll. Partial PCM survives an ordinary timeout. The caller paces an empty
  read with only the remaining frame time. Immediate dispatch can repeat under
  event load until the deadline. Paused reads skip the sleep only after making
  chunk progress and check `running` again each iteration. There is no unbounded
  PCM wait or empty-stream spin and shutdown can wait for the current frame
  budget plus dispatch and scheduling time. `0408:16–24,43–68,80–105,114–126`.
- **Finding, medium — Remaining loss can be silent.** The muted case still
  delivers timed silence, so exceeding the negotiated ring capacity can skip
  sample positions when muted or live. The wider ring protects the observed
  burst in the model. An overrun beyond that headroom can leave the stream READY.
  The reader accepts later PCM, fills holes with zeros, and the caller's sync
  logic pads elapsed deficits with silence or drops excess chunks. Padding
  preserves timing but neither records a PCM-loss omission nor proves a deficit
  was permanent. Disconnect still reports microphone loss through the existing
  state path. Surface confirmed discontinuities using available server overflow
  signals or sample-position evidence and carry the affected interval to save
  validation. `0408:47–56,86–109,114–126`,
  `src/recorder/audio_input.c:793–821`, `src/recorder/audio_capture.c:414–429`,
  `test_microphone_overrun.py:58–86`.
- **Finding, low — Capture pause and resume still have a queue boundary race.**
  Pause discards are intentional. If the mic thread stalls while paused and
  wakes after resume, the generation check clears only the local partial chunk
  and current peek. Older fragments still queued in Pulse can pass the first
  unpaused read. A read that straddles resume can instead discard fresh samples
  along with paused samples. The larger queue and the timed read can widen those
  existing boundaries. Flush or classify queued PCM against the resume boundary
  with a bounded operation. Hardware mute alone does not change capture
  generation or trigger these discards. `0408:16–24,47–56,86–105`,
  `src/recorder/audio_capture.c:353–383`, `src/recorder/audio_input.c:731–741`.

## 5. Combined ordering

**Not a problem.** 0408 changes the managed mic reader and its pause pacing.
0409's worker opens a one-app Pulse input through the ordinary sound-device
path and stages its PipeWire route only after handoff to the recorder. A stem
never owns the managed mic's Pulse context, partial PCM, or generation state.
Mic pause sampling still runs in its capture thread. The stored engine checkout
contains adjacent 0408 then 0409 commits whose stable patch IDs match both
repository patches. `0408:12–28,69–126`, `0409:325–339,360–383,520–529`,
`src/recorder/audio_capture.c:331–369,731–745`.

## 6. Engine-fix3 lows

- **Outage allocation bound — Confirmed resolved as a growth issue.** 0409
  caps closed records and recycles them. Below the cap an allocation failure
  still records a conservative span and fails an overlapping save. The OOM
  fallback remains low as hardening. Its potential to extend a summary across
  a healthy gap is the medium in section 3. `0409:95–145,190–201`.
- **Final short-outage diagnostic — Confirmed still low.** The legacy message
  still requires 500 ms and teardown has no forced diagnostic. A short outage
  already observed by the router can reach the save inventory without that
  message. The pending-event race is a separate save-integrity finding in
  section 1. A final diagnostic could report observed short intervals without
  changing save validation. `0409:151–159,190–201,428–461,530–536`.

## Verification

Ran the existing offline fixtures against the preserved 0408 + 0409 checkout
with temporary builds under `/tmp`. `test_audio_fix4.py` passed 6 of 6 and
`test_microphone_overrun.py` passed 3 of 3. No live server, display, portal,
microphone, or capture was used. The event orderings and the pause-boundary
findings above come from source tracing.

**Verdict.** The standalone 0408 + 0409 pair is **not releasable for RC9**.
0408 addresses the observed microphone burst in the hardware-free model, and
0409 fixes H1, H2, H5 and the outage growth bound. The pair can still publish
after a route loss whose notification is pending and reject healthy saves on
normal app lifecycle, a pause-only outage, or a saturated history spanning a
healthy replay. Later lifecycle patches require their own acceptance decision.
