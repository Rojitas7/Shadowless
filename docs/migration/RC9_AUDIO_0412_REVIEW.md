# RC9 audio integrity review of 0412

**Hold RC9.** Both save inventories can accept a missing established
channel after a replacement port appears on the wrong side. They can also miss
a loss delivered in the same callback batch as first readiness. A separate
classification change can leave both inventories rejecting indefinitely.
Reviewed merge `2276fd9` and applied engine tree
`ac9ef694badec7745e3cd5f8f51933f9daf05a1d`.
[0412 patch](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch)
· [RC9 fix status](RC9_ROUTE_REVIEW.md#fix-status)

## Findings

Line numbers prefixed with 0412 refer to the patch file. Engine paths refer to
the applied source. The four findings below reproduced in temporary probes
using the production inventory entry points and a fake graph.

| Rank | Severity | Failure scenario and fix direction | Patch evidence |
| --- | --- | --- | --- |
| 1 | **Blocker** | An established FL/FR source loses FR at 11 s and survives confirmation. At 12 s an RL port replaces it in the inventory while the declared count stays at two. FL and RL both link to the left input. The count match bypasses the side requirement and resets the baseline to left-only. Both saves accept 12.5–13 s with the right side still missing. Keep the established channel mapping through port churn. Adopt changed coverage only on independent evidence of a layout change, with the new mapping fully ready. | [0412:283–328](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L283), `src/pipewire_audio.c:182–200` |
| 2 | **Medium** | First full native readiness occurs at 10.1 s, then a required link drops at 10.2 s with the source still alive. Deliver both callbacks at 10.3 s, in order. Readiness sets the healthy point to callback time, and the loss copies it. Both inventories accept 10.15–10.25 s after processing the loss and its confirmation. Use the initial attempt time as the conservative bound until a healthy fence completes. Keep callback-time readiness for the setup grace decision. | [0412:223–232](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L223), [0412:268–280](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L268), [0412:450–463](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L450) |
| 3 | **Medium** | A source declares stereo but only exposes FL through the setup deadline. All the stored coverage requirements start at zero, so the first FL link promotes the node to fully ready and clears the grace timer. Both saves accept windows after the deadline with FR still absent. When the source declares stereo, require its full coverage for first readiness as well. Keep single-channel startup for genuine mono and streams whose layout is unspecified. | [0412:283–328](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L283), [0412:508–524](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L508) |
| 4 | **Medium** | An established app stream gains `node.virtual=true` and retains `application.name`. The router intentionally detaches it. The metadata handler still opens a missing-route interval because the app property exists, although both stem and remainder routing exclude virtual nodes. Both inventories reject later windows while that node stays alive. Use the same source eligibility rule for the transfer and route creation, including sources still awaiting stem creation. Close any existing real outage at the eligibility transition and retain it for earlier saves. | [0412:532–554](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L532), `src/pipewire_audio.c:125–127,348–372` |

## 1a. Established loss and recording pauses

- **Yes, an outage can pass outside the documented departure race.** Findings
  1 and 2 keep the source alive, and their loss confirmations complete. In the
  ordinary late-delivery case with a prior healthy checkpoint, the request-time
  watermark gives the intended reach-back. Both retained history and an open
  outage use `route_loss_from`. The first-ready callback can instead seed it
  with a timestamp already later than the cut. A prior retained outage can
  cover the same time after a recovery, so first readiness gives the clean
  reproduction. These fences order graph notifications. They provide no
  timestamp for PCM loss before a notification is emitted.
  [0412:78–106](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L78)
  · [0412:195–211](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L195)
- **The pause overlap check preserves any positive active overlap.** It clamps
  to the save window, then skips only if one closed pause contains the entire
  intersection or the intersection starts within the open pause. With pauses
  at 11–12 s and 13–14 s, the helper accepted an outage at 11.25–11.75 s and
  rejected 11.25–12.50 s and 11.25–13.75 s. An outage confined to an open pause
  passes even at STOP. Endpoints are inclusive, so zero-duration contact at a
  save boundary can yield a conservative omission. A backdated interval that
  reaches active time before pause entry also rejects as the contract states.
  [0412:379–392](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L379)
  · [Recording pause contract](../../engines/gsr/ENGINE_CONTRACT.md#recording-lifecycle)

## 1b. Healthy saves, core lifetime, and concurrent fences

- **Dynamic audio unused.** Stock replay leaves the route callback unset.
  Stock recording never enables spooling. Neither enters this fence, even if
  the CLI has a router for static app audio. A direct call with a loop would
  fence anyway because the helper has no dynamic-mode guard.
  `src/recorder/recorder.c:620–629,1729–1738,1963–1977`.
- **NULL core and reconnect.** A router with a loop and NULL core emits
  `route-fence-failed`. With no loop and no pending marker, it bypasses the
  fence. The CLI exits on dynamic router initialization failure and destroys
  the router after recorder shutdown, so neither NULL state is a normal
  dynamic save path. Native core errors latch `core_failed` and emit
  `router-disconnected` even for a window ending before the disconnect, as
  before 0412. The native router has no in-session core reconnect. Link
  recreation on a healthy core can complete the fence, with the save result
  governed by retained history. PulseAudio input reconnect is separate.
  [0412:404–448](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L404)
  · `src/cli/main.c:418–429,527–535,591–599,688–694`.
- **Replay worker plus recording STOP.** Each waiter links its live stack
  entry under the same loop lock. The timed wait releases the lock, a done
  event finds the matching sequence and broadcasts, and each waiter unlinks
  its own entry under the lock on exit. This allows either completion order.
  Global STOP joins the replay worker before its own recording route check.
  The simultaneous recording STOP can overlap the replay worker safely.
  A caller on the PipeWire callback thread would wait for that same thread
  to deliver its reply and time out. Current callbacks do not call save
  validation, and the omission callback only updates its save inventory.
  [0412:95–106](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L95)
  · [0412:404–448](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L404)
  · `src/recorder/replay_save.c:266–268`, `src/recorder/recorder.c:1776–1778,2223–2244`.

## 1c. Cost

The only production call to `gsr_pipewire_audio_route_failures` is
`src/recorder/recorder.c:2160–2168`. The dynamic discovery loop schedules its
next pass 100 ms later, so the change adds up to **10 local PipeWire round
trips per second per dynamic recorder** during steady capture, including when
no app is routed. Each trip has one request and one reply, roughly 10 server
and 10 client wakeup opportunities per second if they are asleep. Actual
wakeups depend on batching and existing loop activity. A pending checkpoint
or slower recorder ticks reduce that rate. Pause entries can send a separate
checkpoint and each save runs its mandatory fence.

The discovery cadence already rate-limits the poll. Keep the 100 ms cadence
for established healthy routes pending profiling. Slowing it would widen the
conservative reach-back and reject more healthy windows between outages or
near pause boundaries. Skip background checkpoints when there is no healthy
established route whose watermark could advance. Preserve pause and save
fences.
[0412:487–504](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L487)
· [0412:601–606](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L601)

## 1d. Callback and pause-history ownership

- **Ready callbacks.** PipeWire dispatch and recorder-side graph mutation
  share the loop lock. The callback passes `create=false`, only scans the
  link array, and updates the node and outage history. It neither waits nor
  creates or destroys a proxy. Normal link creation registers listeners
  and inserts the link before later native dispatch. Removal unhooks both
  listeners before proxy destruction, then swap-removes the entry. The
  descending removal loops preserve unvisited entries. I found no new
  owned-link iterator invalidation path.
  [0412:125–147](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L125)
  · [0412:283–345](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L283)
  · `src/pipewire_audio.c:276–285,310–345,1359–1370`.
- **Pause history.** IPC and signals queue atomic requests. The recorder thread
  applies pause changes, handles synchronous video pauses, starts the spool,
  and reads the history at STOP. The latched wall end freezes history through
  the stop drain. Replay checks pass no pause history, and the finalizer gets
  a copy of the inventory after validation. The pause path releases the
  audio filter lock before acquiring the loop lock for its checkpoint.
  [0412:595–634](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L595)
  · `src/recorder/recorder.c:778–785,1593–1630,1680–1695,1763–1778,2307–2312`.

## 1e. Fixture effectiveness

The fixture includes the actual router, recorder, and recording clock C files.
It exercises real link and registry callbacks, outage overlap and inventory
code. The clock, wait, sync delivery and graph objects are fake. Link arrays
are installed by hand, so the retry test can pass with broken native proxy
recreation or a broken 100 ms retry threshold. The stalled-fence test checks
any omission and can pass with the wrong reason. Queued loss keeps the node
alive, so even a missing second fence can still reject from the pending open
outage. The test would miss a healthy departure delivered during confirmation.
The fake wait and lock functions also leave concurrent waiters and deadline
behavior untested. The fixture stops at inventory and cannot prove PCM
continuity or publication behavior.
[Fixture](../../engines/gsr/tests/rc9_route_fixture.c#L1)
· [Test cases](../../engines/gsr/tests/test_rc9_routes.py#L25)

## Simplicity

Use one owned-link lookup in both modes of reconciliation. The existing
establishment helper can return the same readiness predicate for the matching
port pair and return immediately on an unready or absent match when creation
is disabled. With creation enabled it still applies the existing retry and
creation logic. That removes the duplicate array scan from the caller while
preserving callback-time readiness and keeping callbacks free of proxy changes.
[0412:157–170](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L157)
· [0412:289–310](../../engines/gsr/patches/0412-pipewire-save-route-integrity.patch#L289)

## Ranked fixes and verification

1. Preserve required coverage on the same layout and enforce declared coverage
   at setup. Test FR removal followed by RL addition with the count unchanged,
   stereo advertised with one bound port past grace, and explicit mono
   conversion with both destination sides ready.
2. Separate the setup-ready observation time from the fence watermark. Deliver
   full readiness and a subsequent loss in one batch after the save window.
   Assert `route-unavailable` for both saves with the source still present.
3. Align transfer tracking with eligibility. Mark a named app virtual and
   verify a later window passes, while a confirmed outage before the change
   still rejects an earlier overlapping window.
4. Extend the fence fixture with a healthy departure during confirmation,
   exact failure reasons, and two overlapping waiters with different replies
   and timeout order. Keep the active gap between two pauses as an explicit case.

Fresh local-mirror build succeeded for both binaries. The engine suite ran
84 tests with one skip (the binary `--info` check). Temporary probes used
the same fake graph and production code. Verification was hardware-free and
offline. The repository deliverable is this review.

## Fix status

### 0413

[0413](../../engines/gsr/patches/0413-pipewire-route-coverage-followup.patch)
preserves established per-side coverage through port churn. It requires
both sides at declared stereo startup and adopts a new mapping once an
explicit count change or a genuine mono output backs fully ready links.
The initial attempt bounds losses until the first healthy fence. Virtual
sources stop accruing outages at the eligibility transition, and earlier
overlaps remain in history. Background checkpoints run when a healthy
established route can advance its watermark. Pause and save fences remain.

The hardware-free suite ran 92 tests against each tree. The 0001–0412 run
had eight failing cases and one skip. A fresh 0001–0413 build produced
`6addaec99ce32443c85fe3f4c58cecebb5d323aa` and both engine binaries.
The suite passed 91 tests with one skip (the binary `--info` check).
The fixture also checks departure during confirmation, exact omission
reasons, overlapping waiters, the active gap between two pauses, and the
100 ms setup retry boundary.

## 0413 verification (Opus, independent of the Codex author, 2026-12-11)

Merged as 25c52f6 on dev/0.4.0-unified. Fresh local-mirror build of 0001–0413: engine suite **92 run, 1 skip**
(binary `--info`). The author's 0412 run showed 8 failing cases on the new tests.

**Mutation check.** Each 0413 mechanism was reverted in a scratch copy of the patched source, and the targeted tests rerun:

| Mutation (0413 mechanism reverted) | Finding | Result |
| --- | --- | --- |
| Drop established per-side coverage check (`else if(!mono && !changed_declaration)` → never) | 1 | `wrong-side` and `port` fail: `replay_rejected(11.5)` assertion |
| Drop first-ready loss bound (`route_verified_at` seeded from setup time) | 2 | `first-batch` cases fail (2) |
| Restore the old eligibility test in the metadata handler | 4 | the three `virtual-*` cases fail |
| Accept declared stereo with one side at startup | 3 | `partial-stereo` fails |
| Always issue the background checkpoint | §1c | `checkpoint` fails |

**Logic read of the new state** (`layout_declaration`, `required_left/right_links`, `route_ready_at`):
- A 2→1 declaration with one output, and a genuine `_MONO` output, both adopt the new mapping. A declaration
  change without matching ports keeps the old coverage requirement, which is conservative.
- Losing eligibility first promotes expired setup, then closes the outage into history and resets `ever_routed`.
  Re-eligibility restarts the grace period as a first layout. History survives through
  `remember_replay_route_failure`.
- Residuals, low and not blocking:
  - First-layout readiness only enforces full coverage for a declared 2 channels. A declared 5.1 source can start
    with a subset of ports, and is then held to that subset.
  - The background checkpoint still runs at the 100 ms discovery cadence whenever a healthy routed source exists,
    which is the normal capture state: about 10 PipeWire round trips per second. Reducing it widens the
    conservative loss window, so it stays a 0.4.2 measured-performance item.

**Verdict for B6:** ranked items 1–3 of `RC9_ROUTE_REVIEW.md` and findings 1–4 here are fixed, with mutation-checked
tests. Isolated E2E with NVENC and x264 on 0001–0413 is pending (`e2e-capture/2fa7fc5+0413-*`). The live P1/P3
physical gates remain.
