# Shadowless: overnight maintenance report (2026-12-11)

**Branch:** `dev/0.4.0-unified`, from a729e44 to HEAD (see Resume point). All commits are local.
**Not done:** no push, no publish, no RC9 build, RC8 untouched, no personal capture, no installs, no PipeWire,
DMS or Hyprland changes. Every test ran in isolated labs: the private sway, PipeWire and portal sandbox, and
`agent-gui`.

**Final gate at HEAD:** workspace 505/0, app (mpv) 104/0, overlay-layer 2/0, helper Qt 14/14 (plain and under
`unshare -r`), MSVC `--tests` check green. The release dev bundle builds and passes a runtime smoke (dashboard
renders; Core answers `bye` and exits).

## 1. Release blockers (source of truth: `docs/migration/RC9_READINESS.md`)
| Blocker | State | Evidence |
|---|---|---|
| **B6 engine audio integrity** | Closed at the synthetic level | 0412 + 0413. Opus mutation check: 5/5 killed. Engine suite 92/1 skip. E2E NVENC 6/6. x264 5/6: scenario 5 is an intermittent, pre-existing video freeze; the rerun passed. Physical P1/P3 still pending. |
| **B7 launcher/migration** | Re-review blockers and findings 3–5 fixed | 5cabbf1, then Opus a0bb338, efcad84, f13b24c, 5e90844. Codex 79e7433: full W2 schema validation, Windows alias, S4 reconnect, Windows L6 order. Opus correction **00b3005**: Windows 0.3 keys are case-sensitive, as 0.3 reads them (checked in the dotnet docs via Context7). Open: Linux L6 reconciliation, native Windows registry and runtime, L1/W1, L3, L4, L7–L9, S5, S6, W3–W5. |
| **B8 security (R4)** | Re-review holds fixed | Round 1 958aa0c. Re-review e172f84 found holds. Fixes: **2774643** (Codex; Opus read the root helper diff line by line): cleanup UID recorded and foreign retries refused, pending-state UI, HUD reset on feed loss. **0867785** (Opus): structured diagnostics redaction. Final re-review rc9sec3rev held B8 on 3 small items: escaped-quote/apostrophe/comma leaks, over-redaction, and a post-cleanup sync failure reported as "nothing changed". **d1a7b1b** (Opus) fixes all three, each with a test that failed first. The narrow check rc9sec4rev found 3 regressions *in my own d1a7b1b*, fixed in **db479b2** (tests failed first). **B8 needs owner sign-off**: known first-party leaks are closed by tests; the free-text fallback stays heuristic (0.4.1: quote paths at the producers). |
| **Updater, decision #9** | Decided | RC9 ships `public-updates` **off**. U1/U3 are recorded as unresolved requirements (a signed manifest and verification), not as fixed vulnerabilities. The bundle script builds Core with default features (checked). |
| **R5 engine pinning / O5** | Done | Opus pass 677ab07: the stale-snapshot refusal is correct; O5 renders the real components, 12/12. |

## 2. Fixes beyond the review findings (Opus; failing-first tests where behaviour changed)
| Commit | Fix | Evidence |
|---|---|---|
| **63b1566** | **Real defect:** Quick Copy's keyframe cut silently stopped working on recordings over about **19 min** (2 s GOP; about 10 min at 1 s), because the keyframe list exceeded the 4 KiB reply line. Core and the client now page it the way marker pages work. **No Quick Editor UI change.** | Reproduced on a real Core with a 25-min synthetic MKV: the old request errors; the paged request returns all 750 keys in 2 pages. An older Core's reply is still accepted. Found by the legacy comparison. |
| **6b06c55** | **Real defect:** Core could exit before "bye" reached the quitting client | Deterministic slow-writer test; 317 stress runs, 0 failures (before: 1 in 6 to 4 in 25) |
| 9281445 | Test-only race in the launcher fake | Injected-delay proof: 3/3 failures before, 19/19 passes after |
| 0867785 / 302f700 | Diagnostics leaked parts of private paths | Structured: Core passes its known private roots (home, runtime, clips, output, config, state, cache, recovery), plus quoted paths, path keys and Unicode extensions. The test failed without the roots. The heuristic remains only for unknown roots. |
| dd3d872 | Ignored Core release profile removed; bundle stripped, with symbols kept beside it | app 52.6 to 36.3 MB, Core 9.6 to 7.1 MB, overlay 12.2 to 9.8 MB. **Disk and download only, no runtime change.** Build-ids match; addr2line works. |
| b7c641d | Windows `--tests` build broken since 1e45122 | MSVC check green |
| 5e90844 | A symlinked 0.3 config would have blocked Core startup | Own test; fail-open only for unreadable files |
| d1a7b1b | Root helper reported "nothing changed" after a *completed* revoke when only the final directory sync failed, so Core kept the reader open | New fault hook; the test failed with exit 3 before the fix and passes with 0 after |
| 6b6a3bd | Duplicate evdev rescan branch merged; unused `Catalog::is_empty` removed | Behaviour-neutral; Windows warnings unchanged |

**Intermittent tests:** both "flaky" tests had root causes (one product defect, one test race). No retries or longer
timeouts were added.
**Rejected on purpose:** `panic=abort` (it would bypass Core's unwind and join cleanup), `opt-level=z`, LTO
(unmeasured runtime changes; 0.4.2 with a benchmark); removing code in the frozen Quick Editor area.

## 3. Code health (`docs/migration/CODE_HEALTH_040.md` plus `~/.local/share/dev-artifacts/shadowless/code-health-20261211/`)
- **Tools:**
  - clippy: workspace 49, app 31 diagnostics; real findings fixed or filed;
  - clang-tidy on the root helper: style only, analyzer clean;
  - dead code: about 85 lines (0.1 %) as an upper bound, measured with the shipped features.
- **0.4.0 items:**
  - a1 and a4 applied (6b6a3bd);
  - a2 (two clones in the app worker) skipped: no measurable gain;
  - a3 (an unused dependency in a dev-only QA tool) skipped: it needs a lockfile regeneration for a tool that ships nowhere.
- **0.4.1 structural (10 items, ranked in the doc):**
  - split Core dispatch from transition effects;
  - give the overlay worker an acknowledged intent: a *source-traced* path can leave the overlay shown with Core
    off; runtime confirmation needed;
  - split app composition;
  - stable rejection codes;
  - name durability guarantees per artifact: settings and migration records lack a parent-directory fsync;
  - media-work admission;
  - deterministic tests;
  - legacy-path retirement after cutover;
  - GSR patch consolidation.
- **0.4.2 performance:** idle wake-ups, duplicate recovery metadata, audio round-trip attribution.
- **Justified, leave alone:** separate lockfiles, journal and compatibility checks, the frozen editor.

## 4. Legacy vs unified (`docs/migration/LEGACY_VS_UNIFIED.md`)
- **Architecture:** the Core boundary buys capture continuity when the UI exits, a single owner for capture and
  media jobs, and one failure model across GSR and Windows. The cost is extra hops and polling.
- **Ranked adoption candidates:**
  1. keyframe paging: **done tonight**, 63b1566;
  2. a "saved in main folder" toast cue: a 0.4.0 candidate, an owner UX call;
  3. game snapshot at the action (0.4.1);
  4. a single chapter/layout pass (0.4.1);
  5. a shared audio selector catalog (0.4.1);
  6. event-driven wake-ups (0.4.2);
  7. event-driven preview updates (0.4.2);
  8. one correlated save result (0.4.2).
- **Measured idle footprint** (`docs/perf/BASELINE_IDLE_20261211.md`, n=5): unified PSS **261.6 MB vs 330.1 MB**
  (about 21 % lower).
- **Measured idle CPU:** **0.133 % vs about 0 %**, from two polls: app io every 30 ms and Core every 50 ms.

## 5. Performance
- Only the idle baseline was measured. The capture-time comparison (CPU, GPU, latency, GSR, legacy vs unified)
  needs the bench-lab harness. I held it back to preserve Codex's weekly quota (21 %).
- **Preserved finding:** the x264 scenario-5 freeze (167 ms, intermittent, under load) predates 0410 and needs a
  source-side frame-time trace before a fix is assigned.
- Isolated NVENC E2E results are not gameplay results.

## 6. Skills and tools (evidence: `code-health-20261211/skills-usage.md`)
**Ponytail (7 logged uses):**
- Accepted:
  - reuse Core's known roots and key redaction instead of a new parser (P5);
  - a 2-line case-sensitivity fix after the docs contradicted the tests (P6);
  - briefs that keep every protection while choosing the smaller design (P7: refuse a foreign-UID retry rather
    than clean up for another UID);
  - keyframe paging reuses the existing marker-page model.
- Rejected:
  - enlarging the path heuristic;
  - bundled unmeasured runtime flags (P1–P2);
  - deleting frozen-area code (P3–P4).

**Other skills and tools:**
- systematic-debugging: two flakes became one product defect and one test race;
- TDD: every behaviour change started from a failing test;
- context7: dotnet JSON case rules;
- agent-gui: idle benchmark and bundle smoke;
- parallel-duo: 7 Codex jobs tonight (prodfix2, secrev, secfix2, health040, legacycmp, sec3rev, sec4rev);
- clippy, clang-tidy, binutils, and a manual mutation check.

Not installed: cargo-mutants, deny, machete, llvm-cov, hyperfine, perf and valgrind. Installing them would mean
pulling unreviewed code from the network.

## 7. Incidents
- **/tmp full:** a merged Codex job left 7.7 GB of build dirs in tmpfs `/tmp`, which caused 46 ENOSPC test failures.
  I deleted them after an `agent-env inuse` check. Briefs now use `~/.cache/agent-scratch`.
- **Shared Windows check dir:** a shared target dir mixed worktrees and produced a spurious E0061. Every check now
  uses its own target dir.
- **Disk:** /home went from 91 % to 89 % (merged targets and incremental caches removed; regenerable only).

## 8. Decisions needed from the owner
0. **B8 sign-off**, or another review round of db479b2 (see section 1).
0. Helper post-cleanup sync: accept a success report that self-corrects through *pending*, or add a distinct outcome in 0.4.1.
1. Legacy rank 2: restore the "saved in main folder" cue in 0.4.0, or leave it for 0.4.1?
2. `ui_state.rs` (editor layout persistence, dead since the rewrite): restore it or delete it in 0.4.1?
3. Schedule event-driven idle wake-ups for 0.4.2?
4. Should the bench-lab capture benchmark use Codex quota this week, or run with Opus later?
5. Open decisions in `RC9_READINESS.md` section 6.

## 9. Risks
- Physical validation is still open: real input devices and polkit revocation, real P1/P3 audio, Windows registry
  and runtime.
- Free text that names a path under an *unknown* root still goes through the heuristic.
- `~/shadowless-rc4-logs` and `~/shadowless-rc6-failure` sit loose in $HOME (from earlier RC sessions, not tonight).
  I left them alone; move or delete them yourself.
- A direct root run of the input helper without `PKEXEC_UID` records UID 0; a later user retry then needs root
  (documented, low).

## Resume point
HEAD **9158ebd** (59 commits since a729e44, all local) on `dev/0.4.0-unified`. The HANDOFF.md "RESUME HERE (05:20)" section is current. No Codex job is
running. Codex quota at about 05:15: 42 % of the 5-hour window, 21 % weekly.
Next, in order: owner decisions in section 8; then bench-lab; then the 0.4.1 backlog (`CODE_HEALTH_040.md` (b),
`LEGACY_VS_UNIFIED.md` ranks 3–8, producer-side path quoting).
