# RC9 PipeWire route review

Independent review of 0410 and 0411 in the full 0001–0411 Linux GSR series.
Patch citations use patch-file line numbers. Engine source citations refer to
the applied tree at `9b694a0`. This covers R3 and the B3 contract text.
[0410](../../engines/gsr/patches/0410-pipewire-route-startup.patch)
[0411](../../engines/gsr/patches/0411-pipewire-route-departure.patch)
[RC9 readiness](RC9_READINESS.md)

## Independent findings

### 1. Medium — A save can still miss a queued established-route loss (0411, H3)

The inventory waits for PipeWire only when a node already has a nonzero
`route_loss_sync`. That marker is created by a loss callback. With the first
callback still queued, reconciliation can read cached healthy links and pass both
replay and recording validation. There is a second failure even if the event
gets drained. If a link stops carrying audio at 11.10 s, the saved window ends
at 11.20 s, and the callback runs at 11.25 s, the recorded outage starts at
11.25 s. The overlap test accepts the affected window. The node can stay alive
and continue playback in both cases.

Fence graph events for each dynamic save before using the route snapshot, and
report an unresolved fence as incomplete. Carry a server-side loss time or
conservatively account for the interval since the last verified healthy state
when the loss time is unknown. A barrier alone leaves the timestamp failure open.
`0411:106–126,141–156`, `0409:428–441`,
`src/pipewire_audio.c:430–434,632–665`,
`src/recorder/replay_save.c:263–279`, `src/recorder/recorder.c:1697–1703,1905–1909`.

### 2. Medium — A confirmed partial outage closes against a smaller port set (0411, inherited)

An established stereo node loses its right output port and remains in the graph
with the right channel awaiting restoration. Removal opens an outage and the
sync reply confirms it. The next reconciliation builds desired links from the
remaining ports. The left link alone satisfies readiness and closes the outage.
A later window wholly inside the period without the right channel can pass.
This path uses a completed sync and a surviving node. The readiness rule
predates 0411 and also applies after its confirmation.

Remember the required channels of the established layout until a replacement is
ready or a layout change is confirmed. Keep genuine one-channel routes usable.
`0410:89–95`, `0411:129–140,189–195`,
`src/pipewire_audio.c:143–176,448–451,541–551,1170–1177`.

### 3. Medium — Property changes can detach a live node without recording loss (0411, inherited)

0411 correctly ignores state-only and port-count-only node events. Those
events preserve the name, app classification, and route history on the
existing node. A real property update still takes the old reclassification
path. For example, an active app below the stem cap changes its application
name while playing. The engine updates the name, destroys its existing links
and removes their listeners. The original stem no longer matches and the
remainder excludes named apps below the cap. While the new stem is awaiting
discovery or preparation, the node can have neither links nor an outage
timestamp. A replay spanning that gap can publish, with the old stem still
carrying packets. The same node ID and `ever_routed` survive the rename.

Preserve the existing route across metadata-only updates, or track an
established-route interruption from detachment through a successful transfer
for a live node that remains eligible for capture. Apply the same check to
genuine classification changes that still require capture.
`0411:157–167`, `0411:106–126`,
`src/pipewire_audio.c:243–251,311–335,939–967`,
`test_route_departure.py:115–126`.

### 4. Medium — First-attempt grace can falsely fail a healthy save (0410)

Setup timeout uses the time of reconciliation, although link callbacks can
establish the full route earlier. If the last required link is ready at
0.49 s and the next reconciliation runs at 0.51 s, the timeout promotes setup
before the ready path closes it. A save now sees an outage. Also, the loss
callback for one early negotiated channel can clear the grace timer and open
an outage before the full route has ever been ready. A definitive error on
that channel at 0.30 s can reject a save even if both channels attach by 0.45 s.

Capture when all required links first become ready and compare that time with
the setup deadline. While full readiness is still unobserved, keep individual
link retries in the original setup interval and promote it only on actual
expiry. Preserve immediate loss reporting after full readiness.
`0410:33–39,60–75,80–95`, `0411:74–93,106–126`.

### 5. Medium — The departure heuristic has a false-positive edge (0411)

Ordinary link-first teardown passes if removal of the playback node arrives
with the marker still pending and before 0.5 s. If playback has already ended
normally but node cleanup spans the reply or the deadline, the router retains
an apparent outage and rejects a save through that otherwise healthy end.
Synthetic ordering confirms this; the frequency of that ordering on supported
desktops is unknown. A real loss followed by node removal before the reply can
instead disappear from inventory. This second case is the documented K1
residual. The 0.5 s expiry caps the pending-marker test. The actual ambiguity
lasts until confirmation, commonly one round trip.

Use source-lifecycle or PCM evidence to distinguish stopped playback from a
source that kept producing while its required link was down. Exercise both
orders before changing acceptance.
`0411:28–41,106–126,129–153,168–195`,
`test_route_departure.py:30–43,137–175`.
[Lifecycle recommendations 2 and 5](AUDIO_ROUTE_LIFECYCLE.md#ranked-recommendations)

## Carry-over from the 0408 + 0409 review

| Finding | Full-series disposition | Evidence |
| --- | --- | --- |
| H3 pending loss | **Still open (medium).** | 0411 adds a bounded wait for an already observed possible departure. It neither fences a wholly queued loss nor backdates a callback delivered after the window. See finding 1. |
| Ordinary-lifecycle false failure | **Still open (medium), narrower.** | Short first attachment and removal ahead of confirmation pass in the covered cases. Readiness observed just after the deadline, incomplete first-link negotiation and teardown spanning confirmation can still reject saves. See findings 4–5 and `0410:60–95`, `0411:168–185`. |
| Pause-only outage rejects a recording | **Still open (medium).** | Recording passes a single wall-clock start/STOP interval to the route check. A fully recovered outage confined to paused time still overlaps. `0409:428–461,512–519`, `src/recorder/recorder.c:1697–1703,1728–1734`. |
| Eviction summary rejects a healthy gap | **Still open (medium).** | The 1,024-entry cap still widens a single min/max summary across disjoint evictions. A stalled pinned save can overlap the summary while missing every real outage. `0409:95–145,190–201`, `src/recorder/recorder.c:1911–1924`. |
| Silent muted-mic loss | **Still open (medium).** | The managed Pulse reader still has finite negotiated headroom. Overrun while READY can lose sample positions without an omission. Silence padding and packet coverage can pass. `0408:16–24,47–56,86–126`, `src/recorder/audio_input.c:793–821`, `src/recorder/audio_capture.c:414–429`. |
| Pause/resume mic queue race | **Still open (low).** | The generation edge clears local partial PCM and the current peek. Queued server fragments can cross resume, or a straddling read can discard fresh samples. `0408:47–56,86–105`, `src/recorder/audio_capture.c:353–383`, `src/recorder/audio_input.c:731–741`. |
| Engine-fix3 outage allocation bound | **Closed for growth. OOM fallback still open (low).** | Cap and recycling remain in place. Below the cap, allocation failure still records a conservative span. The healthy-gap consequence is the medium above. `0409:95–145,190–201`. |
| Engine-fix3 final short-outage diagnostic | **Still open (low).** | Save inventories can reject an observed and retained sub-500 ms outage. The legacy diagnostic still uses the threshold, with no forced short-outage report on teardown. `0410:45–55`, `0411:168–185`, `src/pipewire_audio.c:430–453`. |

[Prior engine re-review](RC9_ENGINE_REREVIEW.md)

## Verification

The preserved applied checkout was clean. Its ordered stable patch IDs
matched every repository patch from the pinned upstream through 0411. Six
targeted C fixture cases built from that source under `/tmp` reproduced the
queued and late-timestamp loss, smaller port set, live rename, delayed setup
evaluation, partial first-link loss, and teardown after confirmation. The
fixture models event ordering and save-inventory results. It did not measure
PCM loss or exercise publication against live services. The existing startup
and departure fixtures and the recorded E2E runs supply the baseline.
[Startup fixture](../../engines/gsr/tests/test_route_startup.py)
[Departure fixture](../../engines/gsr/tests/test_route_departure.py)
[Prior E2E evidence](AUDIO_ROUTE_LIFECYCLE.md)

## RC9 verdict and ranked fixes

**Hold RC9 for engine audio integrity.** The B3 text records the intended
0.4.0 lifecycle and known departure ambiguity. The full series still has
established-route false successes outside that ambiguity and reachable false
failures on setup and pause.

1. **Before RC9 — Fence H3 and handle late delivery (finding 1).** Queue a real
   modeled loss until save validation, then deliver it after the window end.
   Assert an overlapping replay and recording fail, a healthy later window
   succeeds, and a stalled fence terminates with a failure result.
2. **Before RC9 — Track established coverage through graph changes (findings 2–3).**
   Remove one required output port and keep the source alive through confirmation
   and several save windows. Rename a live source below the cap and delay
   new-stem preparation. Assert overlapping saves reject or the engine preserves
   capture. Include clean mono, state-only updates and actual layout changes.
3. **Before RC9 — Correct false rejection at startup and during pause.**
   Deliver complete link readiness just before 500 ms and reconcile afterward.
   Also test partial retry, true timeout, and loss after full readiness. A
   recording test should accept a fully pause-confined outage and reject one
   that crosses resume.
4. **Before RC9 — Run the existing P1 owner gate with 0408.** If muted overrun
   recurs, fix it before RC9. For the follow-up, inject a confirmed overflow
   beyond negotiated capacity while the stream stays READY in both muted and
   live modes. Check inventory alongside PCM continuity.
5. **0.4.1 — Resolve departure ambiguity in both directions (finding 5).**
   Pair clean teardown with a real cut while the app keeps producing right
   before it exits. Vary removal before and after confirmation and verify
   save results against a PCM oracle.
6. **Follow-up — Preserve healthy gaps under eviction and address the lows.**
   Pin a healthy replay between disjoint evictions, force allocation failure
   separately, move identifiable mic fragments across resume, and stop after a
   short confirmed outage. Check that diagnostics and save rejection each
   reflect the affected output.

## Fix status

[0412](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch)
implements ranked items 1–3 in the Linux engine.

| Item | Implemented behavior | Hardware-free evidence |
| --- | --- | --- |
| 1. H3 fence and late delivery | Both saves fence pending graph events and departure confirmation under one one-second deadline. Link loss without a native timestamp can reach back to the latest verified healthy graph checkpoint. | Queued loss, independently delivered late loss, and stalled fences each allowed both save inventories through on 0411. They reject both on 0412. Later healthy windows pass. |
| 2. Established coverage | A surviving route keeps its required coverage until replacement links are ready or the graph confirms a different layout. A live rename or reclassification preserves compatible links and records a gap when a transfer is required. | Both a smaller stereo port set and live metadata transfers allowed overlapping saves on 0411. They reject on 0412 and recover. Clean mono, state-only updates, and both mono layout confirmations pass. |
| 3. Startup and pause | Full link readiness is observed on link events. Partial retries share the setup deadline. Recording checks exclude pause-only overlap using the recording clock's pause boundaries. | On 0411, 490 ms readiness reconciled at 510 ms and a partial retry failed healthy saves. Pause-only and stop-while-paused recordings also failed. On 0412 they pass. True setup timeout, loss after full readiness, and outage crossing resume reject the affected windows. |

The new [fixture](../../engines/gsr/tests/rc9_route_fixture.c) drives the
recorder's replay and recording inventory entry points using a fake PipeWire
graph. The baseline 0001–0411 tree was
`2d816751d6507182b28645a1176c6273316fc37e`. It built successfully and ran
73 engine tests with one skip before the fixture was added. The 11 new test
methods produced 16 failing assertions across their cases on that tree.
A fresh 0001–0412 build produced tree
`ac9ef694badec7745e3cd5f8f51933f9daf05a1d` and ran 84 tests with one skip
(the binary `--info` test).

The 0.4.0 departure ambiguity remains scheduled for 0.4.1. The eviction
summary and its allocation fallback, the muted-mic overrun and pause-queue
findings, and the final short-outage diagnostic remain open. The P1 owner mic
gate and live E2E verification remain pending. Graph checkpoints order
notifications. When the exact loss time is unknown, the conservative interval
can include active time adjacent to a pause.
