# 0.4.0 release readiness: RC9 gate

Living checklist, owned by Opus. Status at 2026-12-11. RC9 is **not authorized** and not built. Sources are
cited per item. Nothing here repeats a completed review. Completed work is listed in
`H1_H7_REVIEW_COVERAGE.md`, `CORE_REVIEW_PHASE_B.md`, `ENGINE_REVIEW_PHASE_B.md` and `HANDOFF.md`.

Legend:
- **B** confirmed release blocker.
- **R** review in progress or queued; it becomes B or closes when it reports.
- **K** non-blocking known limitation.
- **P** physical test.
- **W** Windows-specific.

## 1. Confirmed release blockers

1. **B1 Production AppImage (U1).** `linux/packaging/build_appimage.py` still packages legacy Qt. Gaps 1–6 in
   `APPIMAGE_PRODUCTION_REQUIREMENTS.md` remain open:
   - payload;
   - libmpv bundled or required on the host;
   - engine staging and the KMS helper permission model;
   - AppRun lifecycle;
   - release paths;
   - release autostart entry.

   S3 migration and the release launcher exist, but they never run until this package exists.
   **2026-12-11:** the plan and per-gap state are in `APPIMAGE_PRODUCTION_REQUIREMENTS.md` (top table). Gaps 4-6 were
   already done; the packager payload (1, 3, 9) is in `duo/b1pkg-codex`. Open decisions: libmpv (recommend bundle, as
   0.3) and KMS (recommend portal-only, no helper shipped).
2. **B2 Full layer-shell overlay experience in the production package.** Owner requirement for RC9 (HANDOFF). The
   dev launcher has it: resident Core plus overlay, Alt+Z through the GlobalShortcuts portal, and the Escape/Alt+Z
   hide contract from `RC4_PHYSICAL_FIXES.md` §4. The production AppRun must reproduce it. Depends on B1.
   **2026-12-11 fixes (b1pkg-claude):** the release launcher never started the overlay process, so a production launch
   had no indicator, toasts or saved sound: it now does, and the overlay exits with Core (29d50bf). Hyprland binds
   were tagged "Shadowless dev:" in every profile, so release and dev Cores removed each other's Alt+Z: now tagged per
   app id (127c740). Remaining: physical P5 on the production AppImage.
3. **B3 Departure boundary written into the engine contract** (text DONE 38ea3f6, `ENGINE_CONTRACT.md` "Dynamic app-route lifecycle in 0.4.0"; engine fixes for the false-success/false-failure findings are the new B6).
   - `AUDIO_ROUTE_LIFECYCLE.md` ranked recommendation 1 (0.4.0) says: spell out Ready, late PTS, first-attempt
     grace, ordinary departure, and the loss-before-departure ambiguity.
   - `engines/gsr/ENGINE_CONTRACT.md` does not mention departure yet.
   - Behaviour stays unchanged in 0.4.0 (recommendation 5). The fix is planned for 0.4.1 (recommendation 2).
4. **B4 O5 (d): dashboard fit on a software-only Windows build.** Needs a decision: either a femtovg Windows release
   renderer or a dashboard reflow. Then a Windows check (`LEGACY_PARITY.md` O5).
5. **B5 Physical gates.** See §3. No RC9 before the owner-run items marked "before RC9".
6. **B6 Engine audio-integrity fixes.** 0412 (2276fd9) plus 0413 (25c52f6) fix `RC9_ROUTE_REVIEW.md` items 1–3 and the
   0412 re-review findings 1–4. Evidence:
   - fresh build 0001–0413, engine suite 92 run / 1 skip;
   - Opus mutation check: each 0413 mechanism reverted is caught by its test (`RC9_AUDIO_0412_REVIEW.md`, "0413 verification");
   - isolated E2E on 0413: NVENC 6/6 PASS (`e2e-capture/2fa7fc5+0413-20261211-013758-all-gpu`). x264 5/6: scenario 5 A/V sync failed once
     on a 167 ms video freeze under the synthetic 4-worker load. A rerun passed (`...-014729-s5-cpu-rerun`). The same intermittent
     failure hit the 2fa7fc5 baseline and the 0410 runs. It is a video stall under load, unrelated to the audio patches.
   B6 is **closed at the synthetic level**. Remaining: physical P1/P3. Low residuals (5.1 startup subset; background checkpoints at
   about 10 round trips/s while a healthy route exists) go to 0.4.2 measurement.
7. **B7 Production launcher/migration fixes.** 5cabbf1 (L2, L5, S1–S4, W2, L6). The re-review
   (`RC9_PROD_FIX_REVIEW.md`) found blockers 1–2; Opus fixed them in a0bb338, efcad84, f13b24c and 5e90844.
   Findings 3–5 and the Windows override alias are fixed in 79e7433 (Codex, rc9prodfix2), Opus-verified natively
   (workspace 496/0, app 104, MSVC `--tests`).
   Opus correction 00b3005: the Windows migration now matches property names case-sensitively, as 0.3 reads them
   (default System.Text.Json options; checked against the dotnet docs).
   **Owner-visible decision (Opus):** arbitrary external writers to Core's settings while Core runs are unsupported.
   Core is the single writer under the profile lock.
   Still open:
   - L6 Linux startup reconciliation: **done toward off** in 952d8f1. A production launch with the committed
     setting off removes a generated entry or Hyprland block left behind; user entries are preserved. It never
     re-enables, because a deleted entry with the setting on is indistinguishable from a user removal (documented
     limit). Unit-tested on the `apply_linux` path; not exercised end to end through a production launch;
   - a Windows settings save followed by a Run-value failure leaves settings ahead of the registry (documented);
   - native Windows registry and runtime verification;
   - L1/W1 (B1); L3, L4, L7–L9, S5, S6, W3–W5.
8. **B8 Security (R4).** First round 958aa0c (I1, U2, I4, I5, C2, I3), Opus-verified. The independent re-review
   (`RC9_SECURITY_FIX_REVIEW.md`) found holds:
   - I4 retry ownership: fixed in 2774643 (Codex, rc9secfix2), Opus-verified;
   - first-party diagnostics path leaks: fixed in 0867785 (Opus, structured redaction with Core's known private roots);
   - HUD held keys after feed loss: fixed in 2774643.
   Merged-tree gate: workspace 500/0, app 104, overlay 2, helper 13/13, MSVC `--tests` green. The release dev bundle
   builds and runs (agent-gui smoke).
   **Owner decision #9 (2026-12-11):** RC9 ships with `public-updates` disabled. U1/U3 are unresolved requirements
   (a signed manifest and verification) before public updates may be enabled, not fixed vulnerabilities. Verified:
   `tools/dev/build-rc-bundle.sh` builds Core with default features.
   Open:
   - U4, U5, I2, C1, the C2 ancestry hardening, and the U2 final mode (only relevant before updates are enabled);
   - I4 seat-change, rule-replacement and node-identity limits (documented);
   - diagnostics: replaced by the fail-closed design below;
   - physical revocation and polkit tests.
   Final re-review rc9sec3rev (52cb58a) closed the original cases and held B8 on three small items. Opus fixed all
   three in d1a7b1b. The narrow check rc9sec4rev (de5c5c2) found 3 redaction regressions in d1a7b1b, fixed in db479b2
   (tests failed first; workspace 505/0). db479b2 is unreviewed. Pattern: each free-text scanner fix exposes new edge
   cases. The structural fix is to quote or structure paths at every first-party producer (0.4.1), with the scanner
   kept only as a fallback.

   **Diagnostics redesign (owner decision 1, 2026-12-11): fail-closed instead of guessing.** Ponytail ultra rejected
   another heuristic round. Exported lines are rendered at the source:
   - a7b64f7: `notice!` keeps the format string's literal text, plus a placeholder value only when its whole shape
     is a number, boolean, none/ok or UTC timestamp. Unstructured `note()` lines are omitted. The engine log drops
     every quoted string.
   - acdd533: the report keeps an allowlist of settings fields; sources, devices, apps, rules and paths are `<set>`.
     Audio state is reduced to its shape (booleans, numbers, sizes). Ambiguous template splits are hidden. Shortcut
     ids come from a fixed name list.
   - 0bb7725: no `(os error N)` exception.
   Independent reviews: rc9diagrev held a7b64f7 (3 findings). rc9diag2 closed two and held one. **rc9diag3 closed
   0bb7725:** no fixture digits or names reach `log.txt` or `report.txt`. Kept for support: message text, counts,
   numbers, error variant names, settings enums, audio readiness.
   Documented limit: a free-text argument made only of digits is shown. The old scanner still runs as an extra layer.
   Gate: workspace 513/0, MSVC 0.
   **Owner 2026-12-11: the fail-closed diagnostics design at 0bb7725 is accepted.** B8 is still not closed. Proposed
   dispositions (owner acceptance required, none silently waived):
   - U2 final mode, U4, U5: updater only. They stay prerequisites for enabling `public-updates` (off, decision #9).
   - I2 (helper hashed before staging on a writable bundle): the release AppImage is read-only squashfs; only an
     extracted, user-modified bundle is affected, and the user still approves the polkit prompt. The pre-staging limit
     was already accepted (`LINUX_INPUT_ACCESS.md` l.86). Proposed: accept for 0.4.0, root-owned helper in 0.4.1.
   - C1 (same-UID clients can drive Core): once access is granted, a same-UID process can read the granted
     `/dev/input` nodes directly, and the OS prompt still gates the grant itself; Core adds no capability beyond that. Proposed: accept "same-UID clients are trusted" (THREAT_MODEL).
   - C2 ancestry: only custom runtime paths; release uses `$XDG_RUNTIME_DIR/Shadowless` (0700) and `SO_PEERCRED` is
     checked. Proposed: accept for 0.4.0.
   - Physical revocation and polkit test: owner session B (`tools/dev/physical-test/OWNER_SESSION.md`).
   B8 closes when the owner accepts these and session B passes.

9. **Maintenance fixes found overnight (Opus, failing-first tests where behavior changed).**
   - 6b06c55: Core could exit before "bye" reached the quitting client, so a clean quit could show as an error in the
     app under load. Found by root-causing a flaky test; 317 stress runs, 0 failures after.
   - 302f700: diagnostics export leaked the tail of paths with spaces. The bounded heuristic goes to the security
     re-review, with structured redaction as the target.
   - dd3d872: dropped the Core release profile, which was never applied. Bundles ship stripped binaries (app 52.6 MB to
     36.3 MB, Core 9.6 MB to 7.1 MB, overlay 12.2 MB to 9.8 MB) and keep the symbols beside the bundle. This is a
     disk/download change only, with no runtime effect.
   - b7c641d: the Windows `--tests` build was broken since 1e45122.
   - 9281445: a test-only launcher race.

## 2. Reviews and fixes in progress or queued (Codex, medium, max 2)

| Id | Scope | State |
| --- | --- | --- |
| R1 | Engine 0408 + 0409 independent re-review: the five G3 mediums, plus the partly initialised recorder struct and false save refusals under churn | **done** (`RC9_ENGINE_REREVIEW.md`). Standalone pair: H1, H2, H5 and outage retention fixed. 4 mediums: H3 pending-loss miss, ordinary-lifecycle false failure, healthy-gap rejection after eviction, silent muted-mic loss. 1 low: pause/resume queue race. Risk A clean. Carry-over against 0410/0411 → R3 |
| R2 | Launcher/identity/autostart 1340e56, S3 0.3 migration 2e67588, Windows `config.json` migration abd3139 | **done** (`RC9_PRODUCTION_MIGRATION_REVIEW.md`): all three paths not releasable. Blockers: L1 (AppImage can't start the release launcher, part of B1), L2 (launcher socket cleanup/probe), L5 (dev autostart overwrites production), S1 (no settings single-writer lock), S2 (explicit path can overwrite the legacy INI), W1 (no Windows production entry point, part of B1). 11 mediums, 3 lows. Fixes for L2/L5/S1/S2 plus data-loss mediums S3/S4/W2/L6: **running** (`rc9prodfix`, implementation) |
| R3 | Engine 0410 + 0411 independent review (Opus-only so far), R1 carry-over on the full series, plus the B3 contract text | **done** (`RC9_ROUTE_REVIEW.md`). Verdict: hold RC9 for audio integrity. New mediums: queued H3 loss / late delivery; partial outage vs smaller port set; property change detaches without loss; first-attempt grace false failure; departure false-positive edge (0.4.1). Still open from R1: pause-only outage rejects a recording, healthy-gap rejection after eviction, muted-mic loss; lows unchanged. Contract text written (B3 text done). Fixes for ranked items 1–3: **running** (`rc9audfix`, new patch 0412) |
| R4 | Security: updater 858193c/a025114, input-overlay authorization 844f3e8/336bb0a, input grant re-verification (Opus self-review only) | **done** (`RC9_SECURITY_REVIEW.md`): hold. Blockers U1 (no signed release metadata; digest from same transport), U2 (install staging can be group-writable), I1 (revocation leaves Core's open descriptors live). 9 mediums, 1 low. Fixes I1, I5, C2, I4, I3 text, U2 staging: **running** (`rc9secfix`). Owner decision #9: RC9 ships with `public-updates` off; U1/U3 are prerequisites for ever enabling it |
| R5 | gfix2 follow-up fix (stale pinning snapshot refuses start); O5 renderer fixes e1429e6 | **done (Opus, 2026-12-11): pass.** 933def4: `capabilities()` probes inside `probing_capture_launch()` and `start` consumes that same snapshot, so the stale check covers exactly the plan-to-start gap. The next start plans and runs on a fresh probe of the new engine. The supervisor test proves nothing runs on the stale plan. Residual (2), a same-UID in-place rewrite, stays accepted (read-only squashfs; THREAT_MODEL row 18). e1429e6: `tools/dev/o5-shots` renders the real overlay and editor components with the software renderer: 12/12 PASS. Dashboard fit (d) is still open as decided. Whole-workspace gate: 490 pass / 0 fail |

H6 Recovery Store: reviewed in core-recovery rounds 1–3 and verifycp r1–r3. The last fix, 5ca2174, was confirmed in G1.
No open Recovery Store review.

Engine contract H1–H7: G1/G2/gfix/gfix2 closed. The G3 follow-up is R1.

## 3. Remaining physical tests (owner desktop; bundle built only on request)

Before RC9:
- P1: real microphone with 0408. Look for no overruns while muted (Physical test 2 showed 21).
- P2: the DMS crash on `stop` is not claimed fixed.
- P3: real apps and games with dynamic audio: join/leave, saves during drain and rapid churn, link
  notifications, late-stem timing (G3 physical acceptance).
- P4: confirm the test-2 "Replay audio is incomplete" rejection is gone (0410).
- P5: overlay on real Hyprland/xdph: Alt+Z, picker UI, focus/fullscreen.
- P6: Quick Editor and player playback on real hardware: volume, seek, groups, exports.

Also needed, but can follow an RC9 test build:
- `LEGACY_PARITY.md` phase F matrix: Arch/CachyOS on Hyprland and Plasma, clean install/upgrade, KMS (needs privilege).

## 4. Windows-specific validation

- **W1** `cargo check --target x86_64-pc-windows-msvc`. Passed 2026-12-11 for Core/client/media (includes abd3139)
  and for the app crate. Compile only; abd3139 has never run on Windows.
- **W2** Runtime of the `config.json` migration with a copy of a real 0.3 Windows config. Synthetic only so far.
- **W3** O5 (d) dashboard fit (B4) and the software-renderer pixel checks on Windows.
- **W4** Windows GPU capture: the black-recording issue is **not solved** (`WINDOWS_GPU_CAPTURE.md`). No hybrid-laptop
  test.
- **W5** Phase F on Win10 19045 and Win11: recording/pause (V4), HUD/toasts/sound (O1), app/device discovery
  (A1/A3), live gain (A4), mic hotplug (M2), Trash (L2), updater channels (U2).
- **W6** Microsoft Store paths: investigated, not supported (`PRODUCTION_PATHS.md`). Needs a release-notes decision.
- **W7** Windows playback: the player and Quick Editor need libmpv/femtovg on Windows (O5 note). Unverified.

## 5. Non-blocking known limitations (document in release notes)

- **K1** 0410/0411 debounce: up to 0.5 s of unreported loss at an app's start, or at its exit after a real link loss.
  Fix planned for 0.4.1.
- **K2** Dynamically attached app stems start 0.13–0.41 s after capture start, attached serially. 0.4.1 candidate.
- **K3** The two engine-fix3 lows (outage allocation-failure bound; final short-outage diagnostic at teardown),
  classified non-blocking in `ENGINE_FIX2_DISPOSITIONS.md`. R1 rechecks them.
- **K4** Pinning residual: a same-UID in-place rewrite at the instant of exec is outside the threat model.
  The release engine sits on read-only squashfs.
- **K5** Quick Editor: on long MKV clips (MP4 is the default), saving with a non-zero start is blocked (keyframe probe
  line limit). No wrong cut is produced.
- **K6** Partial or missing legacy rows deferred by owner decision:
  - O3 capture layers;
  - P4 idle compression;
  - continuous-recording, routing-mode and scene values are preserved in the migration record but not applied.
- **K7** Notification style and size labels are untranslated.
- **K8** Repo test suites write waveform thumbnails into `~/.cache/shadowless-dev/thumbs` (dev cache only).

## 6. Requirements before RC9 can be authorized

1. B1–B4 resolved, or explicitly deferred by the owner with release-note text.
2. R1–R4 reported. Every blocker or medium either fixed with a failing-first test and re-reviewed, or dispositioned
   by the owner.
3. Owner decisions: release paths (U1 gap 5); libmpv bundled vs host; the KMS helper permission model; the
   O5 (d) approach; the Store stance; updater for RC9: **decided (#9), `public-updates` off**; a signed manifest is required before enabling.
4. Physical P1–P6 passed on a bundle built from the candidate commit.
5. Workspace and app suites green. Engine suite green on a fresh build. E2E capture suite re-run (NVENC + x264) if the
   engine changed. Windows check (W1) green.
6. Quick Editor: d234648 accepted and frozen (2026-12-11). Only the polish candidates in HANDOFF, and only on request.

## 6b. Personal RC9 status (2026-12-11 22:40)
- **Installed for the owner's daily use:** rc9-candidate-6fec74b (personal use only; not public 0.4.0 approval).
- Physical: session A #2 (c7301f5) + targeted run (0cafc9f) + final checks (e89ef25/6fec74b) cover P1, P3, P5, P6,
  first-launch picker, migration, storage path, admin-dialog input suspension, live HUD opacity, shortcut recovery
  after compositor reload, XDG-only login. Session B (grant/revoke/restore) PASS on 0cafc9f; B0 done.
- Remaining FAIL rows in session reports are runner/marking artefacts (documented in HANDOFF), not product defects.
- Open for public 0.4.0: gap 10 licence notices, phase F matrix, release notes (K1-K10, L3/L4/S5, XDG-only login and
  manual lines), Windows W2-W7 (D3), U1-U5 before updates. Login change: release note "0.2/0.3 Hyprland block is no
  longer managed; remove it by hand in XDG-autostart sessions".

## 7. Final checklist (2026-12-11, finishing session)

Verification classes: **PHYS** owner-run on real hardware · **SYN** synthetic/isolated (headless compositor, fake
engine, synthetic media) · **WINC** Windows compile check only · **WINR** Windows runtime.

**Confirmed blockers (open)**
- B1 production AppImage: **SYN complete** (packager merged into b1pkg; AppImage `v0.4.0 · 8702138` + packager c377658
  passes `tools/dev/rc-verify --capture` 13/13, e2e capture 78/78 on NVENC). Open for B1: gap 10 licence notices
  (public-distribution review, APPIMAGE_ASSESSMENT_040 A2) and D1/D2 confirmation. PHYS in session A.
- B2 overlay in the production package: launcher/shortcut fixes done (SYN; overlay starts and exits with Core in
  the AppImage); P5 PHYS pending.
- B5 physical P1–P6: owner session A (OWNER_SESSION.md).
- B7 Linux: L6 not exercised end to end through a production launch (session A covers it with `--legacy-config`).
- B8: closes on owner acceptance of the §1 dispositions + session B (polkit grant/revoke) PHYS.
- B4 + B7 Windows items + W2–W7: see owner decision D3 (Windows scope).

**Fixed in the finishing session (all SYN on the real AppImage, regression tests first)**
- Overlay never started by the release launcher (29d50bf); release/dev Hyprland binds removed each other (127c740).
- Cold `--show`/double-click showed no dashboard: Core now replays `interactive on` to a late subscriber (8e0411e).
- `--quit` left the resident app running forever (orphan, then a second app at the next launch): a resident app now
  exits when Core's socket is gone (8702138).
- Bundled libmpv needed `/usr/lib/libmujs.so` by absolute path: the app could not start without the host `mpv`
  package (0.3.3 has the same defect). The packager now bundles such libraries and rewrites the reference (c377658).
- B7 L8/L9 core parts (ec435c5, 3be87fc), see below. Physical-test runner review fixes (07fa8e7, merged 151a17a).

**Resolved blockers**
- B3 (text), B6 (SYN; P1/P3 PHYS remain under B5), B8 diagnostics (owner-accepted 0bb7725), B7 L2 L5 S1–S4 W2 L6
  (toward off), the R1–R5 reviews.

**Accepted limitations** K1–K8 (§5). Proposed additions (owner): K9 portal-only capture on Linux, no direct KMS
(D2); K10 diagnostics show digit-only free-text arguments (documented B8 limit).

**Pending physical tests (PHYS)** P1–P6, cleanup/resources, polkit grant/revoke, 0.3 → 0.4 upgrade with a copy of
real preferences, autostart on Hyprland. Phase F matrix may follow the RC9 test build.

**Pending Windows runtime tests (WINR)** W2–W5, W7. WINC W1 is green for Core.

**Owner decisions (2026-12-11)**
- Recorded as decided by the owner: D1 bundle libmpv and its runtime closure · D2 portal-only capture, no
  privileged KMS path (K9) · D3 RC9 is Linux-only; Windows stays on 0.3.x for now and remains a 0.4.0 goal · public
  updates stay disabled (decision #9) · D5 the B8 dispositions (I2, C1, C2 accepted for 0.4.0; U2/U4/U5 stay
  prerequisites for updates) · the independently verified B8 fixes.
- Owner 2026-12-11 (second round): D4 accepted (Store stays on 0.3 for now) · L4 deferred to 0.4.1 with the
  documented `Shadowless --quit` workaround · S5 deferred to 0.4.1 on the condition that an interrupted migration
  stays recoverable and the 0.3 settings are preserved. Checked in code: the 0.3 file is only read; settings and
  record are each fsynced and renamed, settings first. A killed or crashed process leaves either nothing, or settings
  without a record, and the next start finishes the migration. On power loss, ext4 and btrfs keep rename order. Manual
  fallback: delete `legacy-0.3-migration.json`. Only the "nothing carried over" message can be wrong. K10: assessment
  requested before acceptance (see K10 below). Candidate 342faba (sha256 de2bff06…9671) is frozen until physical validation.
- **K10 accepted for RC9 (owner 2026-12-11)**, based on the current reviewed production call sites only. Digit-only
  user strings are not considered safe in themselves. The numeric-type-only correction is scheduled as 0.4.1 item 2.0.
  Reassess this disposition whenever a `notice!`/`note_safe` call site is added or changed before 0.4.1.
- K10 assessment: `safe_value` shows any placeholder whose whole text is a number, whatever its type. Today none of
  the 20 production `notice!` sites can produce a user-controlled digit-only value. Their placeholders are error
  values (fixed text plus an OS code), path displays (contain `/`), a Debug-quoted path, migration results and the
  device fallback message, all with fixed words. Engine-log free text is quoted at the source and removed whole. The
  report keeps only allowlisted settings. Exported numbers today: counts, sizes, durations, timestamps, OS error
  codes, engine numbers (PIDs, PipeWire node ids). None of these are personal. The guarantee is not structural: a
  future `notice!("{x}")` with a user string made of digits would be shown. Proposed 0.4.1: show a value only when
  the argument is a numeric type, checked at compile time, so the decision does not depend on the text.
- Originally to confirm explicitly (the owner asked for exact texts before treating them as approved):
  - D4 Store stance: follows D3. Release note "Microsoft Store builds stay on 0.3".
  - D6: sessions A and B start only when the owner starts each one (procedure: `tools/dev/physical-test/OWNER_SESSION.md`).
  - K10: diagnostics show free-text arguments made only of digits (documented B8 limit).
  - L4 and S5 deferrals (below).
- Local RC9 build authorized once the prerequisites below hold. Not push, not publish. Before any public
  distribution: regenerate dependency licence notices (gap 10) and check the redistribution requirements.

**B7 leftovers against the owner's deferral rule** (defer only if no impact on security, existing user data,
migration correctness or essential functionality)
- Fixed instead of deferred (failed the rule):
  - L8 core: a login entry the user disabled (`Hidden=true`, `X-GNOME-Autostart-enabled=false`) was migrated as
    autostart on (ec435c5).
  - L9 core: a cold `--capture` toggled off the replay that replay-on-launch had just started (3be87fc).
- Deferrable to 0.4.1, no owner action unless you disagree:
  - L3 0.3/0.4 legacy-instance race: release note "quit 0.3 before the first 0.4 start".
  - L7 symlinked autostart/applications/log paths: same-UID only, consistent with C1.
  - L8 remainder: Hyprland exec repair after moving the AppImage; filename validation.
  - L9 remainder: `--version`/`-v`; surfacing launcher errors.
  - S6 rare legacy read edge cases (symlink, FIFO, encodings).
  - W3–W5: Windows, deferred with D3.
- Needs explicit owner confirmation (borderline "essential functionality"):
  - L4: a partial start (app missing or crashed, launcher killed or timed out during Core startup, overlay spawn
    failure) can leave Core running without a UI. The next invocation only forwards commands, so the window does
    not come back until `--quit` or a re-login. No data loss and no capture is started by it. Proposed: defer with a
    release note ("if the window does not open, run `Shadowless --quit` and start again").
  - S5: a crash inside the migration window can report "nothing carried over" or leave the record unsynced. The 0.3
    file is never modified, so nothing is lost and re-running migrates again. Proposed: defer.

**Exact RC9 build prerequisites (open)**
1. L8/L9 core fixes merged into dev. Review rc (result-2): the L8 check had gone into an unused copy of the migration
   entry point; now in the real path (`legacy_migration.rs`), oversized entries rejected, unused copy removed. Not
   fixed: a pre-profile dev build still running can lose its "Shadowless dev:" binds; only unreleased 0.4 dev
   bundles ever wrote that tag.
2. Owner confirmation of D4, K10, the L4 and S5 deferrals.
3. Session A run by the owner and its `verify` report without FAIL rows (P1–P6, L6 migration with a copy of real
   preferences, cleanup).
4. Session B run by the owner: grant, revoke, and restoration rows PASS (closes B8).
Build order: after step 1, Claude builds one AppImage from dev HEAD (`tools/dev/build-rc-bundle.sh` +
`build_appimage.py`) and runs `tools/dev/rc-verify/rc-verify.sh --capture` on it. Sessions A and B use that exact
file. If dev does not change before steps 2–4 close, that tested file is RC9 (checksum recorded, no rebuild);
any code change means a rebuild, a new rc-verify run, and a decision on which session rows to repeat.
