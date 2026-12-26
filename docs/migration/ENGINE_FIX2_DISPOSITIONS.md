# engine-fix2 (0300–0303) dispositions against ENGINE_REVIEW_PHASE_B H1–H7

Written 2026-12-10 by Claude (integration owner), from the patch text in `engines/gsr/patches/`. These are
**implementer-side claims with evidence pointers**, not review results. Each row stays "unreviewed" until
grouped review G3 (see `H1_H7_REVIEW_COVERAGE.md`) confirms or rejects it. Line numbers are lines of the
patch file, so a reviewer can open the hunk directly.

| Finding | Claimed fix | Evidence (patch:line) | Residual question for the reviewer |
|---|---|---|---|
| H1 `-ro` with continuous dynamic spooling | Dynamic audio with `-ro` is rejected unless replay mode is active, so a regular continuous recording can never start a second spooled output | 0301:86–90 (args_parser); begin guard `if(self->spooling)` 0301:1085 | Can a replay-mode recording start while a previous recording's spools are still finalizing (begin called twice)? |
| H2 spool-open failure at simultaneous start | Every spool-open failure, app or fixed, sets `spool_failed`, so the save fails instead of publishing a reduced stream list | 0301:777 (moved before the app branch) | Is an app whose spool failed still excluded from the remainder for later recordings ("permanently excluded below the cap")? |
| H3 overflow before link | Link state tracks bound/established/rejected; a stem counts only when established; failed links increment `route_failures`, and a recording whose failures grew is marked incomplete | 0300:85, 111, 168, 246, 325; 0301:1323, 1428 | Is the overflow event still emitted before a usable port pair is confirmed (0300:307)? Is the port-pair cache invalidated on link-global removal? |
| H4 durability barriers | Superseded by 0401/0406/0407 (receipt and durable journal retirement) | engine-fix3 review rounds 1–3 | Reviewed in engine-fix3; no G3 work beyond confirming nothing in 0301 contradicts 0401 |
| H5 discovery join / blocking server waits at stop | PipeWire syncs use a 1 s monotonic deadline; Pulse startup and default-device waits use nonblocking polls with 1.0 s / 0.1 s monotonic deadlines; discovery still pending at stop marks the recording incomplete | 0300:371–436, 469–529; 0301:1325–1327 | Is the discovery-worker join itself bounded, or can it still block on an inherited blocking Pulse call? |
| H6 fixed-track identity | One `Microphone` track, single input device, on its own track; the input-count bound is enforced in the parser and the track parser; the simultaneous fixed-track snapshot checks the bound | 0301:92–94, 163–164, 175–180, 1414 | Can an app-containing or duplicate device track still capture the mic source twice outside stem/remainder ownership? |
| H7 simultaneous finalizer failure | `recording_save_failed` persists into the terminal result; the recording-stopped callback reports no path when STOP ended in error | 0301:1316–1317, 1479, 1531, 1548 | Is a failure consumed by the run-loop poll for one recording still reported if a later global STOP succeeds? |

Related mediums claimed in the same series (no separate review): M1/M2 replay window and pre-origin trim
(0302), M12 gain refresh off capture threads (0303, also the engine half of Core H7).

## engine-fix3 open lows (classified 2026-12-10 from the code; the review text was not saved)

| Low | Actual impact | Class |
|---|---|---|
| Outage history allocation bound (0407 `remember_replay_route_failure`) | One heap node per route outage, pruned once the oldest replay packet passes it. Growth only under sustained route flapping within one replay window. On allocation failure the save is marked history-lost and **rejected** (conservative, never a false success) | Hardening, 0.4.x. Not an RC9 blocker. Physical test watches recorder RSS under app churn |
| Final short-outage diagnostic at teardown | A short outage just before teardown may be missing from the final diagnostic text. Save validation does not depend on it | Diagnostic only. Not an RC9 blocker |
