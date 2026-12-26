# H1–H7 independent-review coverage (reconciled 2026-12-10)

Rule: an item is **verified** only when an independent review covered the code that implements it,
and its findings were fixed and re-reviewed on the affected contracts. Tests written by the
implementer, mutation checks and green suites are implementation evidence, not review coverage.
Physical acceptance is a separate gate (F), and nothing below claims it.

Review sources on record (`.duo/<slug>/review/result-*.md`):

| Review | Scope | Outcome |
|---|---|---|
| core-recovery rounds 1–3 (Sol, high, then focused) | Recovery Store spool transactions, retained handles, root history (2dbce89, 1e2a77f, 3ee0414) | Findings fixed. The round-3 findings were fixed post-merge by Claude (019f805, 724ff49, 3384015, 8267c12). |
| engine-fix3 rounds 1–3 (Sol) | Patches 0400–0407: ready ack, publication receipt, terminal inventory, replay validation, mic loop | Findings fixed. Two lows remain open: the outage allocation-failure bound and the final short-outage diagnostic at teardown. |
| verifycp round 1 (Sol, high, read-only) | `d930aa0..181d8f6` in crates: the 4 post-merge fixes plus Core adoption of the engine contract | 3 high and 1 medium. All 4 were reproduced, fixed and covered by failing-first tests in b38b592. |
| verifycp round 2 (Sol, medium, focused) | `86ab0ca..b38b592`: the fixes themselves | 2 medium (a mismatched replay was still announced as saved; cleanup removal re-listed entries after validation). Both reproduced and fixed with failing-first tests in b206d66. |
| verifycp round 3 (Sol, medium, focused) | `b38b592..b206d66` | 1 medium (a cleanup journal rewritten in place, same inode, could still be removed). Fixed in 5ca2174 (removal compares the stamp captured at validation; mutation-checked test). The mismatch test now runs Core's event loop. **5ca2174 is re-reviewed inside G1.** |

No review result is recorded for core-audio (27a413b), core-lifecycle (a63f11c/2d949b8), engine-fix2
(0300–0303, ba7ead4), or engine-gain/stab. Their dispositions in `CORE_REVIEW_PHASE_B.md` and
`ENGINE_REVIEW_PHASE_B.md` were written by their implementers.

## Core review (`CORE_REVIEW_PHASE_B.md`)

| Finding | Implementation | Independent review | Status |
|---|---|---|---|
| H1 dynamic negotiation, pinned executable, ready ack | Pinning: core-audio/core-lifecycle. Ready ack: engine 0400, Core 181d8f6. Confirmation needs the ack: b38b592 | Engine 0400: fix3 rounds. Core ack path: verifycp r1 (findings fixed). Pinning/re-probe: none | **Ready ack: reviewed** (r1, fixes re-reviewed in r2). **Pinning: unreviewed.** Physical: not done |
| H2 capability gating | core-audio | none recorded | **Implemented, unreviewed** |
| H3 native routing independence | core-audio | none recorded | **Implemented, unreviewed** |
| H4 Core lease across lifecycle | core-lifecycle | none recorded (the lifecycle-rev2 review covered app quit/shutdown, not the lease) | **Implemented, unreviewed** |
| H5 terminal report / inventory / cleanup | Engine 0402/0403/0406/0407; Core 181d8f6 (recording, receipt); b38b592 (replay check vs probe, flag recheck) | Engine: fix3 rounds. Core: verifycp r1 and r2 (all findings fixed; r2 fixes re-reviewed in r3; the r3 fix 5ca2174 is in G1) | **Reviewed; the last fix awaits a focused re-review** |
| H6 retained handles, reopen/unlink windows | core-recovery (Recovery Store); 019f805, 724ff49; b38b592 (creation race, nested quarantine) | core-recovery rounds 1–3; post-merge fixes in verifycp r1 and r2 (all findings fixed; r3 fix 5ca2174 in G1) | **Reviewed; the last fix awaits a focused re-review** |
| H7 gain/role negotiation | core-audio, engine-gain 0200, 0303 | none recorded | **Implemented, unreviewed.** Physical PCM readback still required |

## Engine review (`ENGINE_REVIEW_PHASE_B.md`)

H1 (`-ro` with continuous spooling), H2 (spool-open failure at simultaneous start), H3 (overflow
before link), H4 (durability barriers), H5 (discovery join at stop), H6 (fixed-track identity) and
H7 (simultaneous finalizer failure) were targeted by engine-fix2 (0300–0303). No per-finding
disposition or independent review of 0300–0303 is recorded. engine-fix3 built on that series, and
its review covered only the 0400–0407 diff, although 0401/0406/0407 reworked the H4 durability path.
**Status: H4 durability as reworked in 0401/0406/0407 reviewed. H1–H3 and H5–H7: implemented,
unreviewed.** Dispositions are written down (`ENGINE_FIX2_DISPOSITIONS.md`, implementer claims); G3 reviews them.
The two engine-fix3 lows are classified there as non-blocking for RC9 (still tracked).

## Grouped reviews (2026-12-10, medium effort, scenario briefs in `.duo/g{1,2,3}rev/tasks.json`)

| Group | Contracts | Result | Fixes |
|---|---|---|---|
| G1 | Core H1 executable pinning, H2 capability gating, re-review of 5ca2174 | 5ca2174 confirmed fixed; confirmation needs the bit and the ack (confirmed). Two mediums: an engine advertising only one of `shadowless_audio_ready` / `_terminal_inventory` passed the gate; a same-inode rewrite with restored mtime passed pinning | e42a979 (both bits required; fake engine speaks the full contract); pinning hardened in 5502bd0 |
| G2 | Core H4 lease, H3 Windows routing independence, H7 live gain/roles | H3 confirmed fixed. High: a dynamic launch could run without Core's lease. Medium: System mute leaked into Game and Music | e42a979 (lease mandatory, `with_launch_audio_spool`; independent levels) |
| Fix re-review (gfix) | e42a979 | All four fixes closed. Two new mediums: ctime pinning rejects nothing useful and breaks on atomic replacement; the scoped lease leaked across nesting and panics | 5502bd0 (pinned inode bytes compared; drop guard restores the previous lease). See the `gfix2` row |
| Fix re-review (gfix2) | 5502bd0 | Lease: closed. Pinning, 2 mediums: (1) a snapshot taken before an atomic path replacement still launched the old engine with the old caps; (2) a same-user in-place rewrite in the instant between the last byte check and exec, or a rewrite followed by a restore, can change what runs | (1) fixed: a stale snapshot refuses that start and the next start probes the new engine (mutation-checked). (2) accepted residual. The release engine sits on the AppImage's read-only squashfs, so it cannot be rewritten in place, and a same-UID writer is outside the threat model (THREAT_MODEL row 18). A sealed-memfd snapshot would close it but changes the engine's `/proc/self/exe`; revisit with packaging |
| G3 | Engine H1–H3, H5–H7 (patches 0300–0303) vs `ENGINE_FIX2_DISPOSITIONS.md` | H6 and H7 confirmed fixed. The review found five RC9 mediums in H1, H2, H3, H5 and outage retention. The teardown diagnostic stays low | Engine-fix4 (0409) addresses all five. Hardware-free regressions in `engines/gsr/tests/test_audio_fix4.py`. Re-reviewed as R1; follow-ups in B6 |

**Classification of the G3 items.**

- **H1 (medium)** — A START stays queued through drain and finalization. App discovery continues during the
  drain and publishes stems for replay and future recordings. STOP latches the closing recording's end and
  any pending discovery omission before draining.
- **H2 (medium)** — A late spool failure marks that recording incomplete and retains the live app stem.
  The next recording opens a fresh spool for that stem. The recording inventory carries the spool omission.
- **H3 (medium)** — PipeWire link loss starts an outage at the callback, including loss and recovery between
  discovery ticks. Recording and replay inventories include overlapping outages regardless of their length.
  The 500 ms debounce still applies to legacy diagnostics.
- **H5 (medium)** — STOP abandons an unfinished discovery immediately. The detached worker owns its settings
  and unopened track and can clean them up independently. Only the recorder thread publishes the route.
- **Outage history (medium)** — The engine retains at most 1,024 closed outage records, even while a video
  stall or save pins pruning. An overlapping evicted range produces a route-history omission and rejects
  the save. The summary can conservatively reject healthy gaps between evicted outages.
- **RC9** — Re-review the five fixes before release. Physical acceptance still covers link notifications,
  late-stem timing and real saves during drain or rapid app churn.

## Open review obligations (preserved; not waived for quota)

1. Packaging: Core runs the engine through `/proc/<pid>/fd/N`, so the `--gsr-bin` path must be the engine ELF. The
   0.3 `launch-recorder` wrapper resolves `${0%/*}` and cannot run that way.
2. ~~Re-review engine-fix4 for the five G3 mediums.~~ Done as R1 (`RC9_ENGINE_REREVIEW.md`). Its findings flowed into
   R3 and B6 (0410–0413), which are closed at the synthetic level on 2026-12-11; see `RC9_READINESS.md` B6.
3. ~~New 0.4 upgrade paths.~~ Status as of 2026-12-11 (`RC9_READINESS.md`):
   - launcher, identity, autostart and the Windows `config.json` migration: reviewed (`RC9_PROD_REVIEW.md`), fixed
     (5cabbf1) and re-reviewed (`RC9_PROD_FIX_REVIEW.md`); follow-ups are in B7. They compile under MSVC (`cargo check`),
     but have never run on Windows;
   - O5 (e1429e6): R5 pass.
4. ~~The earlier ledger: updater and input access.~~ Reviewed as R4 (`RC9_SECURITY_REVIEW.md`); fixes in B8. The SOLO-mode
   merges listed in HANDOFF are still unreviewed except where R4 or B7 covered them.
