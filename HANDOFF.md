# HANDOFF: Shadowless 0.4.0 (updated 2026-12-12, 0.4.0 Windows + Linux finish)

## >>> RESUME HERE (2026-12-14 ~02:30): READ THIS BLOCK ONLY <<<
**Owner rules:**
- RC16 (f6f62a8) stays installed. No publication, pushes or releases without explicit approval.
- No new workers or features until physical acceptance.
- Preserve the Claude quota: Antigravity (`duo agy`, max 2 workers) does the work, Opus integrates.

**0.4.0 (branch `rel/0.4.0-preview`, local tip c441a9b, worktree `rel040`):**
- **Backport consolidated:** 5a208da + ecd1fc8 + c441a9b (branch duo/bp040-agy). Report: `docs/dev/040/BACKPORT_RC.md`.
  - thumbnails after a copy;
  - gallery/recents refresh;
  - trim-handle pause/scrub/exact seek;
  - safe Replace original: Fast stream copy, temp+verify+recovery, editor reload paused, confirm names removed tracks, confirm always visible;
  - plus the existing mute/gain stall fix be7353f.
- **Verified by Opus with the real Core** (agent-gui, 1280x720): all of the above. Fast boundary: trim at 0:30, keyframe at 0:25, result 70 s.
  - The worker reports the app tests 114 OK and the mpv build OK.
  - Opus did NOT rerun the full suite after c441a9b.
- **Dev bundle for physical acceptance:** `~/.local/share/dev-artifacts/shadowless/rc040-c441a9b`. Guide: `.../PRUEBA_FISICA_041_040.md` §B.
- **After owner approval of that bundle** (not before):
  1. ONE consolidated Linux RC17 from the same checkpoint;
  2. ONE Windows CI run (`tools/ci/push-ci.sh`; check the Actions allowance first);
  3. a new Windows Portable kit (`tools/windows-kit/make-tester-kit.sh`) for the owner's friend;
  4. rebuild the source archives, licences and checksums (repin, items (b)/(e) below).
  - Publication stays pending explicit approval.

**0.4.1 (branch `dev/0.4.1`, tip f19165c, worktree `dev041`):**
- **Integrated:**
  - shared mixer;
  - Quick Editor: landscape, Compose with imported audio, full-mix preview WAV;
  - all 0.4.0 fixes above;
  - the audio-degraded event Core→app (non-blocking notice);
  - patches 0419/0420 with lab coverage 20/20 PASS (evidence `dev-artifacts/shadowless/evidence-041/route-recovery-m3-pass`).
  - `ADVANCED_APP_AUDIO` stays false.
- **Dev bundle:** `dev-artifacts/shadowless/dev041-41704c0`, with the test engine 0419/0420 in `engine/`. Use `SHADOWLESS_DEV_GSR=$PWD/engine/gpu-screen-recorder`. Guide §A.
- **Benchmark PENDING:** run only when the owner's monitor is ACTIVE (KMS capture needs a connected NVIDIA connector; check `/sys/class/drm/card1-*/status`).
  1. Preflight: `LAB_RENDER_NODE=/dev/dri/renderD128 LAB_NVIDIA=1 bash tools/dev/audio-bench/bench-replay-lab.sh --self-check <engine> <core> <dir>`.
  2. Only if that passes: `--quick`, then the full 2/5/10-minute run.
  - Never retry while the display is off. Script problems go to an agy worker (aud041), not to Opus.
- **Open:**
  - the bench numbers;
  - the owner's physical test (the imported-audio drag with a real mouse);
  - the decision on save-time vs direct group mixing (A's estimate: keep save-time; `docs/design/AUDIO_ARCH_041.md` §5).

**Quota (2026-12-14 ~02:30):**
- Gemini: weekly 72.4%, 5h 11% (resets 03:15 local).
- Claude: weekly ~93% used per claude-mem (reset 12-18).

**Worktrees:**
- `aud041-agy` and `qed041-agy` are merged into dev/0.4.1.
- `bp040-agy` is merged into rel.
- Keep them for resume (`duo agy … --resume`). Run duo from rel040/dev041, never from inside an agy worktree.

## (superseded) RESUME block of 2026-12-13 night
**Where:**
- Integration worktree: `~/.local/share/duo-worktrees/windows-a270f9/rel040`, branch `rel/0.4.0-preview`, tip 6c45a91. Run git and duo from there; the session cwd is not a repo.
- The main repo is `~/Desktop/Projects/Codex/Shadowless/windows`.
- Memory index: `~/.claude/projects/-home-zefth-Desktop-Projects-Codex-Shadowless/memory/MEMORY.md`.

**Production (owner daily build, NOT public):**
- RC16 = f6f62a8, AppImage sha c776f097…, installed at `~/.local/bin/Shadowless-0.4.0-linux-x86_64.AppImage`. Autostart and launcher are unchanged.
- RC9 backup and rollback: `~/.local/share/shadowless-backups/rc9-before-rc15-20261213T232411.004261Z/ROLLBACK.txt`.
- Build dir: `~/.local/share/dev-artifacts/shadowless/rc16-f6f62a8/` (RESULTS.txt; `run.sh` is the candidate pipeline: seed `.qa/appimage-tools` from `appimage-tools-pinned/` before the release step; tail rerun in `run-tail.sh`).
- Acceptance is PARTIAL. Remaining checks: `~/.local/share/dev-artifacts/shadowless/physical-acceptance/RC16-ACCEPTANCE.md`:
  - recording + pause/resume;
  - a session of 30 minutes or more;
  - Quick Editor trim and export;
  - gallery and recent-clips playback;
  - F8 on production;
  - long GIF overlay.
- Physical harness: `tools/dev/physical-test/session.sh` (prepare/start/mark/stop/finish-archive). Production upgrade: `tools/dev/rc-upgrade/personal-upgrade.sh plan|backup|install|verify|rollback`.

**0.4.0 scope (frozen) and release requirements:**
- Scope list and gates (`contracts::ADVANCED_APP_AUDIO=false`, `contracts::INPUT_OVERLAY=false`): `docs/roadmap/ROADMAP_0.4.1_0.4.2.md` §"0.4.0".
- Checklist: `docs/release/OWNER_ACCEPTANCE_040.md`. Owner decision: legacy 0.3→0.4 hotkeys are NOT blocking; 0.4.x→0.4.x shortcut preservation IS.
- Still open for a release candidate (none block daily use):
  - (a) next candidate RC17 from the rel tip (includes be7353f, the mute/gain 0.5 s stall fix);
  - (b) source repin and reassembly for the new engine (patches 0417, 0418; tree ef6905e6), which fixes the 3 notice mismatches; `tools/release/source/repin_release.py`, `docs/release/SOURCE_DISTRIBUTION_040.md`;
  - (c) one Windows CI run. The last green run, 49143034907 on 28409ec2, PREDATES device Dual, portal, Capture Overlays and noinput. Push only via `tools/ci/push-ci.sh rel/0.4.0-preview shadowless-private` (audit first), check the Actions allowance first;
  - (d) a new Windows Portable kit (`tools/windows-kit/make-tester-kit.sh`) and the friend's test; the old kit is at 28409ec2;
  - (e) restage `release-staging/0.4.0`;
  - (f) owner decisions 6-9 and final publication approval. NO publication without approval.

**Known bugs / debt:**
- The mute/gain 0.5 s stall: fixed on rel, not in RC16.
- `personal-upgrade.sh verify` false positives: "shortcut keys present" when all are default; additive migration keys counted as changes. Its backup dir label says "rc15".
- The Linux sandbox leaves home readable for agy workers (see Duo below).
- Codex worktree `unified` (fix/040-app-audio-parity) is dirty with an 11 GB target. Keep it; ask the owner before removing.

**Branches / worktrees worth knowing:**
- Merged into rel: `duo/{portal,dual}-codex`, `duo/{capov,migr,lab1213}-agy`, noinput.
- Keep:
  - `duo/replaysave-codex` @ cbcc696: the Zen `route-unavailable` investigation, patch 0417-reason, fixture tests and the Details control. Reuse in 0.4.1; NOT merged.
  - `capov-codex`: the original Codex WIP; backup under `dev-artifacts/shadowless/briefs/capov-wip-*`.
  - `parity-codex`: dirty.
  - `r6a`, `r7c`, `r8b`, `winfolders`: unmerged.
- `duo clean --merged --into rel/0.4.0-preview` lists what is safe.

**0.4.1 and later (decided; document-only until the owner says start):** `docs/roadmap/ROADMAP_0.4.1_0.4.2.md`.
- Covers: detection service first; the advanced audio architecture with mixer order Game/Chat/Music/PC/Microphone; the main player; logo and dynamic tray; Discord RPC; the Quick Editor (approved layout, extra audio first); the Gallery; Input Overlay; HUD; Studio.
- Reuse:
  - the per-app engine patches 0401-0416 (`engines/gsr/`, `docs/release/AUDIO_MODES_040.md`);
  - the advanced settings kept on disk;
  - the replaysave branch above;
  - the Input Overlay code behind its gate;
  - RC15 failure evidence `dev-artifacts/shadowless/physical-acceptance/rc15-L2-fail-1512/`.

**Duo / providers (tooling repo `~/.claude/scripts`, master d624d60, clean):**
- **Antigravity** = primary delegated provider: `agy` 1.5.30, paid Google AI Pro, Gemini weekly ~95% left, resets 2026-12-20.
  - `duo agy|agy-status|agy-result|agy-wait|agy-cancel|agy-quota`.
  - Tiers: eco Hydrogen Low, balanced Neon Low, deep Neon Medium; escalation with a reason up to Neon High. Never xhigh, max, Carbon, the Orchestrator, or Claude/GPT via agy.
  - Live quota admission with cooldown; no retries; `useG1Credits:false`; sandbox plus deny rules; `--skills` links only the named skills.
  - Facts: `~/.claude/scripts/docs/ANTIGRAVITY.md`. Matrix: `docs/CAPABILITY-MATRIX.md`. Raw inventory: `docs/inventory-raw.json`. Usage: the parallel-duo skill §"Antigravity provider". Worker rules: `~/.gemini/GEMINI.md`.
- **Codex:** weekly quota out until ~12-19. The adapter is unchanged and works; don't resume on a 5-hour reset alone.
- **Sonnet:** optional only.
- **find-skills** is installed (Claude, linked into Codex). Discovery rule in `~/.claude/CLAUDE.md`.
- **MCP:** context7 works from an agy workspace `mcp_config.json` (verified). Blockbench and roblox-studio are stdio (shareable, untested in agy). claude-mem search and the claude.ai connectors are unsupported in agy.
- **Open Duo issues:**
  1. The agy sandbox hides `~/.config`, the network and writes, but the rest of home is readable. Copy needed inputs into an excluded worktree dir; never point workers at personal paths.
  2. The agy and Codex concurrency caps are counted separately; keep the total ≤ 2 by hand.
  3. The real quota-exhausted error text is still unknown (simulated in tests); record it when it happens.
  4. 13 skills are marked `ADAPT?` in the matrix and unverified in agy; the superpowers meta-skills reference Claude-only tools.
  5. Cancel needs a process-group SIGTERM; `agy -p` ignores SIGINT (handled by `agy-cancel`).
  6. The sandbox's /tmp lacks the sticky bit, so 7 `launcher::tests` fail inside agy. Run those on the host.

**Resume steps (fresh session):**
1. Read this block and `MEMORY.md`.
2. `cd rel040 && git status && git log --oneline -3`, and confirm the tip is 6c45a91 or a descendant.
3. Check `~/.claude/scripts/duo agy-quota`.
4. Ask the owner for tonight's RC16 physical results. Triage any failure via `duo agy <slug> <brief> --tier balanced|deep`, with evidence copied into the worktree. Opus reviews, merges and builds.
5. Then RC17: steps (a) to (e) above. Opus stays lead; Antigravity implements; no 0.4.1 work until the owner says so.


**Goal / done when:** one trunk, one codebase/version/roadmap for Windows+Linux; headless Rust Core outliving UI; no recurring Linux password prompts (including after restart); all existing features preserved. **Nothing merged to main, pushed, tagged, published. No sudo/privileged change was ever made.**
**From/To:** Claude -> next Claude session (after /clear) or Codex. Integration branch: `dev/0.4.0-unified` in worktree `~/.local/share/duo-worktrees/windows-a270f9/unified` (all work committed; `git log --oneline | head`). Rollback: `~/.local/share/shadowless-backups/` (ref list + bundle); old branches untouched.

## (superseded) RESUME HERE (2026-12-13 ~16:40 local): FINAL 0.4.0 SCOPE; integration in progress
**Goal:** reliable 0.4.0, Linux and Windows. Scope as in `docs/roadmap/ROADMAP_0.4.1_0.4.2.md` "0.4.0 final scope". Everything else is deferred. No publication without owner approval.

**Why the scope changed:** RC15 (0a15b10) physical L2 failed.
- (a) The ScreenCast portal opened behind the overlay.
- (b) Replay save was rejected: the engine refuses a dynamic replay when one app route fails (Zen `route-unavailable`).
- Evidence: `~/.local/share/dev-artifacts/shadowless/physical-acceptance/rc15-L2-fail-1512/`.
- The production-profile hashes from before the test are in `.../physical-acceptance/prod-profile-before-rc15.sha256`.
- The isolated RC15 session `tools/dev/physical-test/runs/20261213-150552-13hloyhb` is still on disk. Archive it with `session.sh finish-archive`, then remove it.

**Integrated on rel/0.4.0-preview:**
- `ebe6d22`: personal-upgrade tooling, `tools/dev/rc-upgrade/personal-upgrade.sh` (plan, backup, install, rollback, verify). verify allows intended shortcut rebinds and new clips.
- Merge of `duo/portal-codex` (34d3887). Overlay and dashboard unmap before any picker, with shared dialog state, no duplicates, and the view restored.
- Merge of `duo/dual-codex` (288eee9), committed with this checkpoint:
  - device Dual behind `contracts::ADVANCED_APP_AUDIO=false`;
  - Linux `-a name:PC|default_output -a name:Microphone|default_input`;
  - Windows `wasapi_output/input_capture`;
  - exclusion disclosure plus acknowledgement;
  - a mic outage does not block saves;
  - engine patch `0417-Follow-default-output-on-device-stream`;
  - lab scenario 12.
  - Conflicts resolved in `worker.rs` and `ipc/capture.rs`.
  - `crates/core/tests/lifecycle.rs` was adapted to the gate.

**Update 2026-12-13 ~18:30 local: RC16 IS THE OWNER'S DAILY BUILD (not public).**
- RC16 = f6f62a8, AppImage c776f097…, installed at `~/.local/bin/Shadowless-0.4.0-linux-x86_64.AppImage` (RC9 backup and rollback: `~/.local/share/shadowless-backups/rc9-before-rc15-20261213T232411.004261Z/ROLLBACK.txt`).
- Acceptance is PARTIAL: `~/.local/share/dev-artifacts/shadowless/physical-acceptance/RC16-ACCEPTANCE.md` lists the remaining checks (recording + pause, long session, Quick Editor, production F8).
- rel since RC16:
  - 3c06fa9: rc-verify follows the 0.4.0 scope;
  - be7353f: scenario 13 follows device Dual; gsr-adapter caches app-support, so mute/gain takes no 0.5 s stall.
- **Owner decision:** legacy 0.3 → 0.4 hotkey migration is no longer release-blocking; keep the existing improvements and do no further edge-case work. Preserving custom shortcuts across future 0.4.x upgrades IS mandatory (check: keep F8 on RC16, then upgrade to the next candidate and confirm it is still assigned and works). Recorded in OWNER_ACCEPTANCE_040.md before H1.
- **Separate release requirements (not blocking local use):**
  - source repin and reassembly for the new engine; fixes the 3 notice mismatches;
  - one Windows CI run;
  - Windows Portable kit and friend testing;
  - the verify-script false positives (shortcut keys when all are default; additive migration keys).

**Update 18:30 (Antigravity era):**
- Codex's weekly quota is out until ~12-19. Work is delegated to Antigravity (`duo agy`, validated; see ~/.claude/skills/parallel-duo "Antigravity provider").
- **Merged:**
  - ae1129c Capture Overlays: Codex WIP finished by agy. UI, Core, migration, Windows OBS scene, Linux GSR patch 0418, lab scenario 13.
  - 0b62101 migration: swapped/shifted custom shortcuts were reset to defaults; now validated against the final set. End-to-end 0.3 + RC9 test.
  - Merge commit f6f62a8.
- **Host verification on f6f62a8:**
  - workspace 39 groups OK; app 119; overlay 7; MSVC check OK;
  - EngineHost build 0 warnings, qa-protocol 98 PASS, 0 FAIL;
  - engine series applies (tree ef6905e6).
- **RC16 pipeline running:** `~/.local/share/dev-artifacts/shadowless/rc16-f6f62a8/run.sh`; see RESULTS.txt there.
- **Still to run after it:**
  - lab scenarios 12 (device Dual) and 13 (overlays) against the RC16 bundle;
  - source repin and reassembly for the new engine;
  - one Windows CI run;
  - physical acceptance;
  - the Portable kit;
  - the RC9 upgrade.

**Update 17:00 (exact resume state):**
- Merged a86a680: Input Overlay off (`contracts::INPUT_OVERLAY=false`); the helper `shadowless-input-setup` was dropped from the AppImage. Tests are green.
- **Codex is blocked.** The weekly window has at most 5% left and resets about 2026-12-19. The 5-hour window resets at 20:52 local, but don't resume Codex just because that window resets. The scheduled 20:54 auto-resume was cancelled. Resume only when the weekly quota is available and the owner agrees.
- **Capture Overlays partial work** is uncommitted in `~/.local/share/duo-worktrees/windows-a270f9/capov-codex` (base aec4ada; Codex session 01a27146-4176-7c31-b9ab-0b99c418f3a6).
  - Backup copy: `~/.local/share/dev-artifacts/shadowless/briefs/capov-wip-*/` (tracked.diff, untracked.tgz, base).
  - Done:
    - contracts `overlays.rs`;
    - settings round-trip and Core IPC, with tests;
    - app `capture_overlays.rs` and the `dialogs.rs` import;
    - Windows OBS scene feed in EngineHost (`ObsRuntimeEngine.Replay.cs`, `ReplayProtocol.cs`).
  - In progress: Linux GSR `engines/gsr/patches/0418-restore-capture-overlays.patch`, porting the legacy framebuffer draw and media worker, with `engines/gsr/tests/test_capture_overlays.py`, `capture_overlay_fixture.c` and the lab `tools/dev/e2e-capture/overlays.py`.
  - Continuation brief: `.../briefs/codex-capov-2.md`. Don't restart the investigation.
- **Migration verification:** not started. Worktree `migr-codex` @ a86a680; brief `.../briefs/codex-migr.md`, which covers Linux legacy, Windows legacy and a COPY of the RC9 profile, with a per-setting table.
- **Future decisions** are documented in `docs/roadmap/ROADMAP_0.4.1_0.4.2.md`: detection service, audio mixer, player, logo/tray, Discord, Quick Editor, Gallery, Input Overlay, HUD, Studio, and the Gemini/Duo tooling. Not to be implemented during 0.4.0.

**Next, in order:**
1. Codex: Capture Overlays recovery from the legacy branches (UI → Core → GSR/OBS). Image or GIF, position and resize, aspect, enable, saved, in replay and recording, invisible during gameplay, both platforms.
2. Codex: disable Input Overlay for 0.4.0:
   - hide its settings;
   - no input readers;
   - no input-access authorization requests;
   - preferences kept;
   - evaluate dropping the pkexec helper from the distribution;
   - global shortcuts unaffected.
3. Migration check: both legacy 0.3 configs and the RC9 profile (shortcuts including F-keys, replay, quality, audio, paths, overlays, autostart). Fix only confirmed blockers.
4. One consolidated build: Linux RC16 and one Windows CI run (check the allowance first), source repin and reassembly against the final binaries, then restage.
5. Linux physical acceptance, essential list in the owner brief 2026-12-13 §10. Prepare the Windows Portable kit for the friend, kept separate from the installer and upgrade acceptance.
6. The authorized RC9 upgrade via personal-upgrade.sh: backup, then install, then verify, with rollback ready.

**Constraints:** Codex does about 80% of the work (max 2 workers, medium effort). Never auto-retry a quota-limited job. No CI rerun without need. Push only via `tools/ci/push-ci.sh` to the private mirror.

## (superseded) RESUME HERE (2026-12-13 morning): FINAL CANDIDATES STAGED; next = owner physical acceptance + decisions <<<
- **Staging (private):** `~/.local/share/dev-artifacts/shadowless/release-staging/0.4.0/` (see `SHA256SUMS-ALL.txt`, `STAGING.txt`).
  - Linux RC14 AppImage `fc65233c…`, from `ef86337`, engine 0001-0416 (tree 33c24447, binary 99f66d90, source 82f13e14).
    - Gates: workspace 600/0, app 113/0, engine reproducible, notices 0 mismatch, rc-verify 13/13, upgrade 9/9, no libdb.
    - Lab, isolated: scenarios 1-10 PASS on the AppImage payload (`e2e-capture/20261213-rc14-fc65233c-s1-10`); scenario 11 PASS with the cap-2 build.
    - Build dir `rc14-ef86337/` (targets deleted; rebuild with `run.sh`).
  - Windows: Setup `55a90fad…`, Portable `24956fe9…`, collector `34f06d0a…`.
    - Package run 49093747705 (package_only + smoke) on mirror `7dabf52` = `96c261a`. Binary sources are identical to `ef86337`.
    - Full tests: run 49091323670 on `193233f4` (all test jobs green; its smoke caught the collector bug).
    - Package in `win-ci-7dabf523/pkg`; remote artifacts deleted; `refs/keep/ci-run17` = 7dabf52.
  - Sources: common `9db06552…`, linux `6bef8456…`, windows `ed797411…`. Re-pinned with `repin_release.py`; the RC13-era archives are deleted.
- **Fixed tonight:**
  - 0415: an excluded app no longer leaks into PC past the cap.
  - 0416: `PC (other)` silent since 0414 (unnamed streams and overflow lost).
  - Adapter tag guard.
  - Win11 isolation-fallback notices.
  - Migration test flake.
  - Collector never ran (multi-path `Test-Path`).
- **Owner:**
  - Physical tests: `docs/release/OWNER_ACCEPTANCE_040.md`.
  - Decisions 6-9 and the input-setup source question: `docs/release/OWNER_DECISIONS_040_RESUMEN_ES.md`.
  - Publication: `docs/release/PUBLICATION_SEQUENCE_040.md`. Nothing published; updater stays disabled.
- **Open (non-blocking):**
  - Ledger review could promote 35 matching Windows rows (see SOURCE_DISTRIBUTION).
  - Optional Quick Editor export check in the Windows smoke.
  - Kept unmerged worktrees: corereview, dynreview, enginereview, parity (dirty), r6a, r7c, r8b, winfolders.

## (superseded) RESUME HERE (2026-12-13 ~00:30 local, Opus lead): CONSOLIDATED CANDIDATES READY; next = owner physical acceptance <<<
- **Linux RC13:** `dev-artifacts/shadowless/rc13-53d1a11`.
  - AppImage `fa597eb1…` from 50ee8ca (engine 0001-0414).
  - Gates: tests 599/113, notices 237/0 mismatch, rc-verify 13/13, upgrade 9/9, no libdb.
  - AppImage tools: use the verified pinned cache copied from `rc12-18e7636/src/.qa/appimage-tools` (upstream "continuous" moved; never re-pin).
- **Windows:** CI run 16 (49065419508) all green at 23bbbb04 (= aee3b94), including Setup smoke and the redistributable signature check.
  - Package in `dev-artifacts/shadowless/win-ci-23bbbb04`: Setup `b1faed84…`, Portable `f3df8f6a…`. No VC DLLs. The remote artifact was deleted.
  - Runs 14/15 failed on CI-only issues (AudioModes.cs missing from the mirror allow-list; ffmpeg-less test). Run 15 caught a real installer bug: `#13#10` at a line start is an ISPP directive (fixed in aee3b94, with a test).
- **Source archives:** `source-040/rc13-94ab790/{common,linux}`, `source-040/rc13-409c103/windows` (fc8e3dd3…, unchanged third-party).
  - db5.3 pins removed; GSR tarball `20e35517…`.
- **Acceptance sheet:** `docs/release/OWNER_ACCEPTANCE_040.md` (435d748), with audio modes/exclusions, the VC++ prompt and `tools/windows-kit/Collect-Diagnostics.ps1` (never executed).
- **Open:**
  - owner physical sessions (Linux, Windows 11/10);
  - remaining OWNER_DECISIONS 6-9 (licence scope, updates, sign-off, publication);
  - intermittent `legacy_migration_windows` test (1 in 6);
  - 4 idle Codex brokers (pids 3396653 2760563 3067178 3169293) ignored SIGTERM, harmless.
- **0.4.1 high priority:** source-level exclusion, direct group mixing in GSR, the >64-stem remainder edge.

## (superseded) RESUME HERE (2026-12-12 ~22:20 local, Opus lead): exclusion invariant DONE (f9d8722) <<<
- **Owner rule:** an excluded app never reaches a clip, including fallbacks.
- **Engine patch 0414** (excluded stems encode silence) is in `engines/gsr/patches`.
  - Patched tree 2555c944; test build in `~/.cache/agent-scratch/20261212-gsr-0414`.
- **Windows:**
  - PC is held silent while an excluded app runs without the complement;
  - Win10 exclusion controls are disabled.
- **Finalize progress:** keyed overlay toast.
- **Bug fixed in e64d324:** Individual mode with the mic on was refused publication (wrong base track order).
- **e2e lab:** full run `dev-artifacts/shadowless/e2e-capture/e64d324-20261212-211658-all-gpu`
  - **PASS 1-10**; new scenario 10 = excluded app plus low-disk fallback.
  - Lab bundle `e2e-bundle-e64d324+0414`.
- **Tests:** 598 workspace, 113 app, QA 90/90.
  - Intermittent: `legacy_migration_windows ... never_touches_config_json` failed once in 6 runs (untouched code; investigate).
- **RC13 must rebuild the engine** (0414) and its source tarball; do not reuse the RC12 engine.
- **Next:**
  1. RC13: fresh clone, engine build, release, rc-verify, upgrade, notices.
  2. Windows CI run 14.
  3. Source archives.
  4. OWNER_ACCEPTANCE.
  5. Linux physical session.

## (superseded) RESUME HERE (2026-12-12 ~21:30 local, Opus lead): audio modes + exclusions INTEGRATED on rel/0.4.0-preview (8a976de) <<<
- **Merged:**
  - VC++ prerequisite (3d136e0);
  - Core modes (dc8b08f);
  - exclusions in Core/UI (ae11375, 6050926);
  - Windows OBS modes plus exclusion-as-subtraction (2bef987);
  - Linux Single/Dual exclusions via app-inverse (a4b5e10);
  - Linux Groups mix-at-save plus excluded stems dropped (8c87c1e);
  - free-space check, interrupted-finalization sweep and measurements (8a976de).
- **Tests:** 598 workspace, 113 app, EngineHost QA 90/90, 0 warnings.
- **Design:** AUDIO_MODES_040.md Decisions 9-10 plus the measurement table and save-time vs direct comparison.
- **Codex:** the 5h window was exhausted ~21:15 (reset ~22:41 local). No jobs running; worker worktrees are merged (targets removed).
- **Next, in order:**
  1. Linux RC13: fresh clone, reuse the rc12 engine (engine unchanged), build-release, rc-verify, upgrade, notices.
  2. Windows CI run 14 (full).
  3. Source archives (Linux pins drop db5.3).
  4. OWNER_ACCEPTANCE rewrite.
  5. Linux physical session.
- **Disk:** 90% used (~47-59 GB free). RC13 build plus archives need room; clean regenerables first.

## (superseded) RESUME HERE (2026-12-12 ~20:30 local, Opus lead): audio recording modes + VC++ prerequisite in flight <<<
- **Owner decisions (2026-12-12 evening):**
  - keep OBS (Windows) and GSR (Linux), no custom engine;
  - four explicit audio modes (Single/Dual/Groups/Individual) are required for 0.4.0;
  - VC++ = option 2 (no Microsoft DLLs shipped; official Redistributable as a prerequisite);
  - Berkeley DB removal approved;
  - one consolidated candidate per platform, then physical acceptance with the owner.
- **Audio design:** docs/release/AUDIO_MODES_040.md (matrix plus binding Decisions 1-9). Contract in crates/contracts/src/audio_mode.rs (3650693). The UI (98cec72) replaces the manual group editor with the mode selector and categories, verified visually in agent-gui with a mock Core.
- **Codex workers:**
  - `audcore`: Core settings, derivation, migration and tests. Next: `codex-lingroups.md`, Linux Groups mixed at save.
  - `vcprereq`: Setup/launcher/CI prerequisite. Its finding is that the binaries need runtime 14.51, so it now uses https://aka.ms/vc14/vc_redist.x64.exe. Next: `codex-winaudio.md`, the Windows OBS modes.
  - Briefs are in the session scratchpad. Re-create them from the doc if it was cleared.
- **Pending integration, in order:** audcore, then vcprereq, then winaudio and lingroups. Then build Linux RC13 (fresh clone, reuse rc12 engine/ only if the engine is unchanged) and run Windows CI run 14 (full). Then source archives (Linux pins: drop db5.3 rows), OWNER_ACCEPTANCE update, and a physical session.
- **Linux libdb removal:** 707cdac (committed, not yet built). The stale evidence-file pin is fixed in a19fb8f.

## >>> (superseded) RESUME HERE (2026-12-12 ~21:00 Peru, Opus lead): distribution corrections in progress; NO candidate rebuilt yet <<<
- **Candidates unchanged**: Windows run 13 (654670f) and Linux RC12 (18e7636) remain the final candidates. RC9 and RC11 are untouched.
- **Owner paused rebuilds** pending the VC++ dependency report: docs/release/WINDOWS_VC_RUNTIME_DEPS_040.md (7e80b67). The engine (OBS, its FFmpeg 62, srt, our bridge and plugin) needs all three VC DLLs. Root Rust executables need vcruntime140 only. libmpv, root FFmpeg 63 and .NET use UCRT only. Root msvcp140/vcruntime140_1 are imported by nothing. Awaiting the owner's choice: app-local DLLs plus a terms page, or the official VC++ Redistributable as a prerequisite.
- **Committed, not yet built**: 707cdac excludes libdb-5.3.so from the AppImage (linuxdeploy --exclude-library, plus a guard against a bundled library or DT_NEEDED). The db5.3 notice and its inventory row are removed (236 rows). Host jack2 depends on db5.3, so a host libjack always brings its own libdb. To build RC13: clone a fresh rc13 dir like rc12-18e7636/run-rel.sh, reuse rc12 engine/, then run rc-verify and the upgrade test. Linux packaging py tests: 34 OK.
- **Sources**: Windows archive assembled at 654670f: `source-040/final-windows.tmp/Shadowless-0.4.0-source-windows.tar.gz` 2444589722 B, sha256 fc8e3dd3… It must be re-assembled if the Windows package changes. Linux assembly failed only because the pin for docs/release/packaging-tree-evidence-040.tsv is stale (the file is now a187e6c5…, 27730 B, after the db5.3 fix). Update the pin and re-run after RC13, dropping the db5.3 rows if libdb is removed.
- **Duo cleanup done**: 27 idle brokers stopped with SIGTERM; 28 merged worktrees cleaned; unmerged or dirty ones kept.
- Acceptance sheet: docs/release/OWNER_ACCEPTANCE_040.md (update it to the new hashes after any rebuild).

## >>> (superseded) RESUME HERE (2026-12-12 ~19:00 Peru, Opus lead): FINAL CANDIDATES BUILT at code commit 18e7636 (docs-only commits after) <<<
- **Windows final candidate**: full CI run 13 (49024727246, mirror 654670f = rel040 18e7636) ALL green: secrets, Linux shared, windows-2022 + windows-2025 (incl. real Core<->EngineHost recording/pause/combined e2e), C# EngineHost, package + native Setup smoke (0.3 upgrade cleanup, migration, single instance, quit, uninstall). Annotation "exit code 101" = experimental continue-on-error Linux app step (runner lacks fontconfig dev; same tests pass locally 113/113). Package downloaded to `dev-artifacts/shadowless/win-ci-654670f/` (verify SHA256SUMS, then delete the remote artifact).
- **Fix found by the native smoke**: libmpv-2.dll imports driver-provided vulkan-1.dll -> app exited 0xC0000135 on a PC without it. 18e7636 delay-loads libmpv + probes (player::available); player shows "Playback is unavailable"; release notes Known limitations updated.
- **Linux final candidate RC12**: `dev-artifacts/shadowless/rc12-18e7636/` (clean clone, own targets): ws 571/0, app 113/0, MSVC checks, all py suites, dotnet 0 warnings, engine rebuilt (tree 6addaec, binary 73f9c285 = RC11), notices 237 rows 0 mismatch, AppImage sha256 90bc9885a4859e007352f7bcfe15248766a95fee94fd74344048279a4b40f0f1, label v0.4.0 · 18e7636, rc-verify 13/13, upgrade-from-0.3 9/9. RC9 install and RC11 dir untouched.
- **Sources**: packaging trees audited + pinned (54, merge 539481a). Linux archive blocked ONLY by 3 owner items (xz.tar digest, gcc-16 patch bytes, Alpine runtime inputs). Windows archive assembles; re-assemble at the final docs commit before any distribution.
- **Owner decisions**: docs/release/OWNER_DECISIONS_040.md (9 items) + physical test cards (OWNER_TEST_RC10_LINUX.md, WINDOWS_NATIVE_TEST_040.md). No publication done.
- **Duo TZ fix**: ~/.claude/scripts 92546b8, regression test, 17/17.

## >>> (superseded) RESUME HERE (2026-12-12 ~17:00 Peru, Opus lead): recording verified natively; Setup smoke blocker = app DLL not found <<<
- **CI**: run 9 (49011913175): ALL test jobs green incl. real Rust Core <-> real C# EngineHost recording e2e (standalone start/pause/resume/stop, combined attach/save/detach, error paths). Setup smoke fails since the 0.3-cleanup merge: resident app missing; run 10 diagnostics: direct app run exits 0xC0000135 (STATUS_DLL_NOT_FOUND). Same runner image as green run 6; app build + deps unchanged -> run 11 (49018948761, package_only) prints unresolved imports of shadowless-app.exe/libmpv-2.dll. Note libmpv imports vulkan-1.dll (driver-provided): if that is the culprit it is a real release risk (app cannot start without a Vulkan loader) -> fix = delay-load/optional mpv or app-local loader.
- **CI cost control**: new dispatch input `package_only` (skips test jobs; final candidate needs a full run). Helper passes extra -f args: `ci-push-run.sh -f package_only=true`. Windows minutes used ~620/~1200 (sum of job minutes).
- **Merged since 14:30**: winui (recording/pause/combined UI + Core caps/capture-state; caps keeps audio= last f527dca), host_real e2e + pipe-wait fix, gsr-adapter CI timing fix, winff/winff2 (Windows FFmpeg 9.1 provenance BUILD_PROVENANCE-0.4.0.json, 95 sources + 576 crates confirmed), pins3 (Linux downloads folded; 4 Linux inputs open: xz tar, gcc patch, Alpine digest, packaging-tree evidence), winclean (Setup [InstallDelete] of exact 0.3 leftovers), cards (owner test cards), notes (RELEASE_NOTES_040_DRAFT + OWNER_DECISIONS_040.md).
- **Source archives**: Windows assembled (pre-final commit): `source-040/out-windows/Shadowless-0.4.0-source-windows.tar.gz` 2.43 GB sha256 9d26980c... (cache-only mpv/OBS inputs recovered by digest from `~/Desktop/Projects/Codex/Shadowless/windows/artifacts/release/0.3.0-verified/`). Re-assemble at the final commit. Linux blocked by the 4 open inputs; packaging trees being archived to `prefetch/packaging-trees/`.
- **Linux final**: rebuild like rc11 (`rc11-b295381/run.sh`: fresh clone, own targets, all suites, engine rebuild, build-release.sh gates) once code is final.

## >>> (superseded) RESUME HERE (2026-12-12 ~14:30 Peru, Opus lead): CI green once, recording UI + sources in flight <<<
- **CI**: run 6 (48998614223.. id 48998983412, mirror d8efeb7) ALL GREEN incl. Setup smoke (seeded 0.3 upgrade, migration byte-identical, single Core, quit, --qa-protocol, uninstall keeps data). Package saved + SHA256SUMS verified: `~/.local/share/dev-artifacts/shadowless/win-ci-d8efeb7/`; remote artifact deleted (500 MB storage cap: ONE package per run, download then delete). Run 7 (49003514752, 6b0788a = +winrec +notices): everything green except host_real caps test (stale expectation: fake engine without fixtures advertises no recording) -> fixed c19db87, NOT yet re-run. Next run must wait for winui merge (avoid redundant runs). Windows minutes used ~470/1200. Linux experimental app test on CI lacks fontconfig headers (continue-on-error, env gap).
- **Push helper**: `/tmp/claude-1000/s/416299127610/scratchpad/ci-push-run.sh` (push-ci + dispatch only if audit 0 blockers AND remote head moved). Changed audited files need a NEW exception line (keep old lines: older blobs stay in scope).
- **Codex running**: `winui` (resumed; app recording/pause/combined controls + AUTHORISED minimal additive Core caps/capture-state fields; worktree winui-codex), `winff` (Windows FFmpeg 9.1 LGPL source provenance BUILD_PROVENANCE-0.4.0.json + pins + TO-FETCH-windows.tsv; brief line 4 lost its test commands: run tools/release/{source,windows} unittests at review).
- **Merged since 11:30**: notice (.NET notices -> existing licenses/third-party/windows copies; duplicate dropped), winrec (recording parity), pins + pins2 (527 -> ~670 confirmed; Linux ELF/closure 142 -> 1 open; assembler --local-tree), notices b6596cb (MsQuic 2.5.12 + DiaSymReader = byte-identical runtime-pack members, nupkg sha512 = NuGet catalog; VC++ 14.44.35211.0 from runner VS Redist).
- **Sources evidence** (`~/.local/share/dev-artifacts/shadowless/source-040/`): prefetch/git-sources.tsv (6 git sources incl. libasyncns from Arch source pkg), prefetch/appimage-runtime/ (fuse/squashfuse match type2-runtime pins; Alpine digest open), prefetch/windows-ffmpeg/ (FFmpeg-Builds 451e14d archive, static stage parse, upstream run 47817122517 logs), prefetch/windows-dotnet/FINDINGS.md, recipes/FINDINGS.md (gcc-16-52cd02606b90.patch: CachyOS PKGBUILD sum 838e14d4 matches NO public bytes; upstream/gitweb/CachyOS file = 09c0fcfb -> owner: ask CachyOS or LEGAL decision). Linux TO-FETCH (80) being downloaded by fetch script -> prefetch/fetched-linux.tsv; 72 Arch allsource pkgs need internal PKGBUILD-sum verification (do NOT execute PKGBUILDs; parse statically).
- **Duo**: TZ bug fixed (~/.claude/scripts 92546b8, regression test; all hermetic tests pass).
- **Open**: winui merge -> one CI run -> green -> final candidates (Windows from CI, Linux via build-release.sh from final commit); Windows FFmpeg source fetch; assemble archives; owner: physical tests (Linux rc11 / final, Windows WINDOWS_NATIVE_TEST_040.md), legal (VC++ grant, gcc patch bytes, LEGAL-QUESTION rows), publication approval.

## >>> (superseded) RESUME HERE (2026-12-12 ~11:30 Peru, Opus lead): private Windows CI live, Windows fixes, sources <<<
- **Private CI**: `Zefth051/Shadowless-Windows-CI` created PRIVATE (owner-authorised), read-only token, 3-day retention, no billing change, Dependabot removed. Push only `bash tools/ci/push-ci.sh rel/0.4.0-preview shadowless-private`, then `gh workflow run unified-ci.yml --repo Zefth051/Shadowless-Windows-CI --ref ci/0.4.0-unified -f release_package=true -f windows_smoke=true`. Do not push while a dispatched run is active (same concurrency group cancels it). Runbook: docs/ci/PRIVATE_WINDOWS_CI.md.
- **CI state**: runs 1-4 drove fixes (Linux ffmpeg n9.1 GPL pinned test fixture; tray assets + AppRun mirrored; LUT/.NET runtime manifest entries; subscribe test; settings byte-compare). Run 4: Linux green, win2025 green, package built+validated, Setup smoke failed at "one Core + one resident app" -> run 5 (48996179012) carries smoke diagnostics. Not yet green end-to-end. Windows minutes used ~300 of ~1200.
- **Windows fixes merged**: redirected Videos known folder; Setup waits for 0.3 to really exit (WMI); autostart registry-first + rollback; settings-dir startup error; launcher restores missing companions (marker mutexes); release-note rule: 0.3 Setup users upgrade with Setup, not portable ZIP. Report: docs/release/WINDOWS_READINESS_040.md. Owner procedure: docs/release/WINDOWS_NATIVE_TEST_040.md (NOT RUN).
- **Running Codex**: `winrec` (Windows continuous recording + pause, parity V4, high), `notice` (.NET runtime/msquic notices + package notice-map check, relaunched after a stalled session).
- **Sources**: assembler tools/release/source/assemble-sources.py (common archive verified c2020660). Evidence `~/.local/share/dev-artifacts/shadowless/source-040/` — recipes/FINDINGS.md (libgomp/lz4/xz/zstd recipes recovered; gcc patch gcc-16-52cd02606b90.patch bytes unrecoverable; libgomp only needed by libsoxr/libvidstab), prefetch/FINDINGS.md (10 signatures gpg-verified vs validpgpkeys; db5.3 = Arch ef842314 + pkgrel=7.1). Pins TSV not yet updated with these (after `notice` merges: it owns the TSV).
- **Open**: CI green end-to-end + artifact; Windows recording parity (winrec); update pins TSV + assemble linux/windows archives (git submodule sources, AppImage runtime inputs open); owner Linux test on rc11 (unchanged, `rc11-b295381`); legal questions in SOURCE_DISTRIBUTION_040.md. RC9 install untouched. No public push/tag/release.

## >>> (superseded) RESUME HERE (2026-12-12 ~07:45 Peru, Opus lead): release prep on `rel/0.4.0-preview` <<<
Nothing merged into dev/main, published, tagged or pushed. RC9 install and production profile untouched; no sudo.
- **Publish audit** (owner-approved approach): `tools/ci/publish_exceptions.tsv` = exact path + blob + check (+ literal)
  + justification; secrets/tokens/security wording/history/workflow checks cannot be waived; secret scan covers exactly
  the branch to push. Tests: `tools/ci/test_audit_publish.py` (12, negative cases incl.). Public target: 11 blockers,
  all protected input-access wording -> stays unpublished by design.
- **Private Windows CI** (Codex wci, merged): `docs/ci/PRIVATE_WINDOWS_CI.md`. `push-ci.sh rel/0.4.0-preview
  shadowless-private` verifies the GitHub repo is PRIVATE before and after the audit, never force/tags; `--private-target`
  only downgrades security wording to WARN (audit of mirror as private: 0 blockers). Package + smoke jobs run only on a
  private repo; `check_workflow_publication.py` blocks release/tag/push steps. OWNER ACTION: create private repo
  `Zefth051/Shadowless-Windows-CI` (Free: $12/month compute, Windows $0.010/min = ~1,200 min, 500 MB storage; over
  the allowance blocked without a payment method). Nothing ran on Windows yet.
- **Build integrity**: shared target fixed (`crates/contracts/build.rs` guard, core `checkout_guard`,
  `tools/dev/test_target_guard.py`). Engine source tarball reproducible (`acd859b7…`, tree 6addaec); `ENGINE-BUILD.txt`
  binds binary to source; `build-release.sh` verifies engine + runs `check_notices.py` (packaged notices == repo
  inventory, GSR SOURCE.txt digest == packaged tarball). RC10 (994374e) FAILS that gate (old notices): final image must
  be rebuilt from the final commit. Clean run of 31af0de: ws 551/0, app 112/0, overlays 6/0 3/0, MSVC x3, python, dotnet
  0 warn + qa: all pass. Scratch: `~/.cache/agent-scratch/20261212-20261212-final/`.
- **Licences/source**: `docs/release/SOURCE_DISTRIBUTION_040.md` + `source-pins-040.tsv` (Codex src). 50/54 exact
  recipes recovered (open: libgomp, lz4, xz, zstd CachyOS recipes); smaller closure proposal (-44 of 178 DSOs) needs a
  custom FFmpeg/libmpv build = 0.4.x scope; libseat crates declare MIT but ship no text and are NOT in production
  graphs; Windows payload ledger with gaps. Direct source download next to binaries is the plan (no written offer).
- Owner Linux test card: `docs/release/OWNER_TEST_RC10_LINUX.md` (update IMG to the final image when built).

## (superseded) RESUME HERE (2026-12-12 ~06:10): FINISH 0.4.0 FOR WINDOWS + LINUX (target: release-ready 2026-12-12 afternoon) <<<
**Priority change (owner, 2026-12-12).** Ship 0.4.0 on both Windows and Linux. This supersedes D3 ("RC9 is Linux-only,
Windows stays on 0.3.x"). 0.4.1+ roadmaps stay intact but deferred: `docs/migration/PLAN_041_PRIORITIES.md` §4/§6/§7
(mixer B1/B2, Input Overlay C1–C5 on d3922ff), `MAINTENANCE_PLAN_041.md`, `docs/perf/INVESTIGATION_PLAN_042.md`,
`docs/design/MODULARITY_050.md`. Nothing pushed, published or tagged; no sudo was used.

**Repo / branches** (worktree `~/.local/share/duo-worktrees/windows-a270f9/unified`, checked out on the fix branch)
- `dev/0.4.0-unified` @ 1c3f653 (integration trunk, unchanged since the 0.4.1 plan).
- `fix/040-app-audio-parity` @ 2bc2e20: 15 commits ahead of dev, **NOT merged**. Merge locally with `--no-ff` after
  the owner's physical audio test. Standing merge authorisation conditions: see memory `project-m3e2e-standing-merge`.
- `ci/0.4.0-unified` @ 4737973 (public sanitized CI mirror, worktree `ci-mirror`; push only via
  `tools/ci/push-ci.sh`, owner approval). RC9 = `duo/rc9fixrev-claude` 6fec74b.
- Untracked `tools/dev/audio-lab/` (not ours; leave it).
- Kept unmerged Duo branches: r6a/r7c/r8b/winfolders-codex. corereview/dynreview/enginereview/parity-codex each have
  one untracked review doc.
- Windows legacy line: `windows-ci-check` ec8be07 in `~/Desktop/Projects/Codex/Shadowless/windows` (stale, do not
  integrate on it); `win-startup-diagnosis` 73e23de in worktree `win034` (0.3.4 tester kit). `linux` 13593dc. Legacy
  0.3.x Windows releases are the Store/GitHub line.

**Audio parity fixes (fix branch).** Detail in PLAN_041 §5.
- f8041b1: Auto → dynamic per-app; a selected output no longer forces static.
- 1a0d946: spool-failure fallback to static (announced, never silent).
- 429e475 + ddfbf77: migration supplement for RC-migrated profiles. The record stays v1 with a `supplement` field. It
  respects 0.4 layouts and exclusions, and retries on an unreadable source.
- 2627a57: editing groups lifts only a static routing.
- cabc02d: explicit groups + selected output keep apps out of PC. Before: duplication, and apps lost on other outputs.
- ad55d36: shared in-tree HoverTip (stuck tooltip / swallowed click).
- 51eb60f: light dev profile.
- d0787b2 / 648ebbb / 36b5f43: e2e scenarios 7–9 and `physical-test ./test.sh owner`.
- Codex review #2: 8 findings, 7 fixed; (1) `node.virtual` exclusion kept by design. Evidence:
  `~/.local/share/dev-artifacts/shadowless/audio-parity-20261211/`. Gates: core 263/0, adapter 51/0, app 111/0
  (`--features layer`), lab 1–9 on the bundle 173/174. The one fail is a host stall (sources missed 29 wakeups),
  and 3 reruns passed.

**Physical audio test (owner action pending).**
- Bundle: `~/.local/share/dev-artifacts/shadowless/physical-audio-ddfbf77/`. Its README is the operator sheet.
- Flow: quit RC9, then `./test.sh owner`, then `./test.sh start`, then checklist steps 1–6 (Discord call, game,
  browser, music, mic, output switch, MCHOSE unplug, YU7 replug), then `./test.sh stop`.
- Afterwards: `(cd runs/current && sha256sum -c source-profile.sha256)`. Owner sends `runs/current/logs/`, the
  status output and any bad clip.
- Owner-mode dry run already verified: 31 choices adopted, automatic routing, MCHOSE kept, no `output_root`,
  `~/.config/Shadowless` unchanged.

**Installed Linux RC9 (unchanged).** `~/.local/bin/Shadowless-0.4.0-linux-x86_64.AppImage` = 6fec74b (sha256
f889b7fc…8706), running from `~/.config/Shadowless` (migration record v1, no supplement yet). Rollback:
`docs/migration/PERSONAL_DEPLOY_RC9.md`. Still pending from 2026-12-11: owner re-login → exactly one Core.

**Linux release blockers** (`RC9_READINESS.md` §1, §6, §7; `APPIMAGE_PRODUCTION_REQUIREMENTS.md`)
1. Owner physical audio test passes, then merge the fix branch, then build an RC10 candidate from dev
   (`tools/dev/rc-verify/rc-verify.sh --capture` 13/13; e2e NVENC + x264 if the engine changed; the engine is
   unchanged at 0413).
2. Gap 10: regenerate licence notices for the 0.4 closure and do a redistribution check. Required before any public
   build.
3. Updater: `public-updates` stays OFF until a signed manifest exists; U2/U4/U5 before enabling updates (B8
   dispositions D5).
4. Release notes: K1–K8 (`RC9_READINESS.md` §5), the `node.virtual` limitation, the per-app "all outputs" behaviour,
   the 0.2/0.3 Hyprland block removal, and the XDG-autostart-ignored note.
5. Known intermittent tests: legacy_migration explicit_new_settings_win; media boot_and_session_expiry;
   gsr-adapter ETXTBSY; core input revocation under load. Re-run before tagging.

**Windows 0.4.0: outstanding** (`RC9_READINESS.md` §4, `STATUS.md`, `WINDOWS_KIT.md`, `WINDOWS_GPU_CAPTURE.md`,
`PRODUCTION_PATHS.md`). Only compile checks (W1) and CI with a fake or real libobs exist. Nothing has run on a
consumer Windows desktop.
- W1 is done. Re-run `cargo check --target x86_64-pc-windows-msvc` (core/client/media/app) on the merged dev.
- W2 `config.json` migration on a copy of a real 0.3 Windows config (synthetic only so far).
- W3 / B4 O5(d): dashboard fit on the software renderer. Decide femtovg vs reflow.
- W4 GPU capture black-recording issue: not solved.
- W5 Phase F on Win10 19045 + Win11: record/pause, HUD/toasts/sound, app/device discovery, live gain, mic hotplug,
  Trash, updater channels.
- W6 Store: not supported, so 0.4 needs a release-note decision (D4: "Store builds stay on 0.3").
- W7 libmpv/femtovg playback for the player and Quick Editor.
- Packaging: there is no 0.4 Windows installer/package yet. The C# EngineHost + libobs 32.2.2 is proven on CI only
  (`STATUS.md` 2026-12-08 rows).
- The Windows FFmpeg pin issue on the stable line is noted in `STATUS.md`. Win10 audio loopback-gate hotfix: memory
  `project-win-033-regression`.
- **Needs an owner decision tonight:** a realistic Windows scope for "tomorrow afternoon". There is no Windows host
  here, so runtime W2–W7 need the owner/friend or a CI runner (`tools/windows-kit/run-kit.ps1`).

**Packaging / migration / updater / redistribution**
- Linux AppImage packager: `linux/packaging` (b1pkg, merged).
- Migration S3 and Windows `config.json` (abd3139 + 00b3005, case-sensitive) plus the new supplement.
- Paths: `docs/migration/PRODUCTION_PATHS.md`.
- Updater manifest signing: open.
- Licence notices: gap 10.
- Distribution docs: `docs/DISTRIBUTION_READINESS.md`, `docs/PUBLICATION_REVIEW.md`, `docs/LINUX_RELEASE_DRAFT.md`,
  `docs/MICROSOFT-STORE-RELEASES.md`.
- Shadowless public repo: sanitized mirror only (`project-ci-mirror-policy`).

**Capacity (2026-12-12 05:02 UTC).**
- Codex has RENEWED: weekly 1 % used, 5 h window 6 %. Max 2 concurrent jobs, medium effort by default.
- Claude hit its usage limit once (reset 2026-12-12); keep reports compact.
- **No active jobs:** no Codex job, no subagent, no lab. The only running process is the owner's RC9 Core
  (do not touch it).

**Duo / storage.**
- `~/.claude/scripts/duo`: safe `duo clean <slug>|--merged [--into REF] [--yes] [--delete-branches]` (P1/P2). The
  in-use check fails closed in clean and gc. Backups are `*.bak-20261211`. `duo-test-all` ALL PASSED (selftest 36).
- Remaining ideas P3–P8: `PLAN_041` §8 and `dev-artifacts/shadowless/duo-storage-proposal-20261211.md`.
- Disk is 81 %, 89 GB free; worktrees total 16 GB. Light dev profile: target/debug ≈ 1.3 GB (root) + 2.3 GB (app).
- Claude-only pattern (validated): background Sonnet subagent with a self-contained brief; Opus verifies.

**Resume commands**
```bash
cd ~/.local/share/duo-worktrees/windows-a270f9/unified && git status && git log --oneline -3   # expect 2bc2e20
cargo +stable test -q --workspace; (cd apps/shadowless-app && cargo +stable test -q --features layer)
tools/dev/e2e-capture/run.sh --bundle <bundle> --out <new dir> --scenarios 1,...,9   # lab
git checkout dev/0.4.0-unified && git merge --no-ff fix/040-app-audio-parity          # ONLY after the owner test passes
duo usage; duo clean --merged --into dev/0.4.0-unified                                # quota; dry-run cleanup manifest
```
Docs: `RC9_READINESS.md` (gates), `PLAN_041_PRIORITIES.md` (audio §5, workflow/storage §8), `STATUS.md`,
`WINDOWS_KIT.md`, `PHYSICAL_ENGINE_TEST_PLAN.md`, `tools/dev/physical-test/README.md`, `PERSONAL_DEPLOY_RC9.md`.

## (superseded) RESUME HERE (2026-12-11 ~22:40): personal RC9 INSTALLED, candidate 6fec74b frozen for daily use <<<
Nothing pushed/published. Installed `~/.local/bin/Shadowless-0.4.0-linux-x86_64.AppImage` = rc9-candidate-6fec74b
(sha256 f889b7fc…8706, `~/.local/share/dev-artifacts/shadowless/rc9-candidate-6fec74b/`, BUILD.txt has the gates).
Legacy 0.3.7 retired into `~/.local/share/shadowless-backups/legacy-0.3.7-20261211/` (AppImage, entries, autostart,
icons, hypr/hyprland.lua.before-0.4 and .with-0.4-block); rollback in docs/migration/PERSONAL_DEPLOY_RC9.md.
- Fixes since 0cafc9f (each with tests; workspace 522/0, app 110/0, rc-verify --capture 13/13 on an idle system):
  dc06759 + e89ef25 input reader stopped (devices closed) during the polkit dialog, held keys dropped after it,
  overlay closed for it; live HUD opacity; one absolute storage path (no $HOME '~'). 2bffa36 shortcuts re-registered
  on Hyprland `configreloaded` (writing hyprland.lua had dropped Alt+Z). 3932c48 login = XDG entry only (Hyprland
  block code removed; UWSM session runs XDG autostart; docs/STARTUP.md has manual lines for other compositors).
  6fec74b RC9 NotShowIn entry normalised at launch.
- Verified on the owner desktop: path display; overlay hides for the admin dialog; Core holds 0 /dev/input fds during
  all 4 dialogs (50 ms sampling); live opacity; install: migration (Shadowless.conf hash unchanged), Core folder
  /home/zefth/Videos/Shadowless, clip Replay_2026-12-11_22-37-12.mp4 saved there; marked block removed from
  hyprland.lua (content-checked, diff = 3 lines); XDG entry normalised; 5 binds back <300 ms after `hyprctl reload`.
  PENDING at write time: re-login -> exactly one Core (owner).
- Codex reviews rc9fixrev #8 (3 fixed), #9 (declined: 250 ms post-dialog tap window; test gap), #10 (1 fixed;
  deferred 0.4.1: Settings notice when the session ignores XDG autostart, and when a 0.2/0.3 block is left).
- Perf finding (not a defect): e2e 02 mic mute window 3.54-3.6 s under heavy game load (limit 3.5 s), 3.42-3.48 idle;
  dropout 0 and PTS gap 0 in every run -> mute apply latency under load, audio intact. Track in 0.4.2.
- Intermittent tests (pass on rerun): legacy_migration explicit_new_settings_win...; media recovery boot_and_session...;
  gsr-adapter a_recorder_replaced_after_probing... (ETXTBSY, 1x). Investigate if they reproduce.
- Test clip Replay_2026-12-11_21-56-53.mp4 in the owner's real folder came from session runner + owner Browse (expected).
- 0.4.1 backlog adds: Medal-like input access research (owner request, read-only), Settings notices above, editor
  playhead follows right trim handle, editor reopen stutter, overlay close/back button, folder full path on hover.

## Resume 2026-12-11 evening (RC9 candidate ca16758)
- Owner session A #2 on c7301f5 (run 20261211-164949-f1vj269o): dashboard mute/unmute, 3 saves → 3 clips, Zen app
  join/leave (captured in all saves, links 0 after leave), Alt+Z over fullscreen osu! (focus returns), player OK, editor
  export OK. FAIL rows P3/P5 are runner artifacts (first app-join was a Discord notification; altz-close mark landed on a
  third Alt+Z). Owner-found bugs, fixed in cbe8a9a + 345574b (Codex review rc9fixrev #2 fixed): editor seeks clamped to
  the trim (legacy parity), editor preview zoomed when opened from the player (stale video rect), double login start
  (XDG entry now NotShowIn=Hyprland; the hyprland block starts it).
- Candidate: ~/.local/share/dev-artifacts/shadowless/rc9-candidate-ca16758/ sha256 91466fb9…dc53, rc-verify 13/13,
  agent-gui editor checks OK. Deploy doc updated (visible launcher entry, icons, hyprland.lua backup, one mechanism).
- Superseded by c14d418 (sha256 50099fd6…d0ae, rc-verify 13/13): replay-on-launch blocked Core on the portal
  picker before it answered, so a first launch (no stored grant) failed with "Core did not start" (seen in the owner
  targeted run 20261211-173301). Now it starts after the launcher's `caps` probe (10 s fallback); explicit start/stop
  cancels it. Codex #4 (dedicated launcher handshake) declined: on a cold launch only the launcher talks to Core
  until its probe is answered; a Core restart under a live app has no launcher deadline.
- Autostart verified in an isolated HOME: on → only the block line changes, XDG entry gets NotShowIn=Hyprland
  (systemd-xdg-autostart-condition: Hyprland exit 1, KDE exit 0); off → both removed; two simultaneous
  --background launches → 1 Core, 1 app, 1 overlay.
- Next: owner targeted session on c14d418 (first-launch picker, editor, P3 with Zen only, P5 from Core events), B0, B, deploy.
- Also intermittent once under the parallel suite: media recovery::tests::boot_and_session_expiry_require_explicit_policies (passed 3 reruns + full rerun).
- Known: legacy_migration test explicit_new_settings_win... failed once under the parallel suite (passed 5 reruns).
- Backlog 0.4.1 (owner, not blocking): close/back button on overlay windows; Medal-like input overlay (no device
  lists, auto-detect incl. gamepads, one authorise/revoke, separate "show in recordings"/"show on screen"; recording-only
  = sidecar + player HUD, export burn-in is new work); dashboard folder could show the full path on hover.

## (superseded) RESUME HERE (2026-12-11 ~17:30, session A diagnostic + fixes) <<<
Nothing pushed/published. Candidate 342faba is SUPERSEDED (kept, not deleted): owner session A (run
`tools/dev/physical-test/runs/20261211-154118-hon7uwwi`, diagnostic by owner choice) found 5 product bugs, all fixed
with tests: dashboard mic/system mute+volume never reached Core (privacy) 340a8e3; Quick Editor cut failed "Empty
output stream" on late-joining app tracks e0aa159; 'WEBRTC VoiceEngine' (Discord call) grouped as PC df06cfe; editor
playback ignored the trim 3e79673; player panel margin see-through 5e53b31. Codex review (rc9fixrev, sol/medium):
4 findings, all fixed 2d5bb78 + c7301f5. Runner fixes: verify OOM (ffmpeg all-stream decode >10 GiB, oomd killed the
owner's terminal twice) 8f040c1; VFR dts false positive 1f188eb. Gates: workspace 521/0, app 108/0, media 76/0,
runner 5/5. Report FAILs that were artifacts: PipeWire (owner apps), cleanup (double stop), P3 leave (Discord kept
streams; redo with a browser). Next: new candidate build (~/.cache/agent-scratch/20261211-rc9b), rc-verify --capture,
then owner session A again, B0, B. Close-button request → 0.4.1 (owner). Codex weekly quota ~11% (reserve).

## >>> (superseded) RESUME HERE (2026-12-11 15:40, validation session) <<<
State verified after cleanup: HEAD 6c611be + this doc commit (docs only; candidate still valid), candidate sha256
OK, no host package change since the 14:06 `-Syu` (candidate built 14:14, after it). Legacy "stopped working":
`~/.local/bin/Shadowless-0.3.3-…AppImage` now holds the **public linux-v0.3.7** asset (installed by the 0.3 updater
at 15:08:48); deps and host tools OK, no crash/coredump, clean exit logged. Not a shared host issue. Legacy backup:
`~/.local/share/shadowless-backups/legacy-0.3.7-20261211/`. Deploy + rollback: `docs/migration/PERSONAL_DEPLOY_RC9.md`.
Next: owner runs A, B0, B (OWNER_SESSION.md quick card). B0 still required (rule present, 4 ACLs).

## >>> (superseded) RESUME HERE (2026-12-11 evening, session closed for the owner) <<<
Nothing pushed or published. RC8 untouched. No personal capture. No system permission changed.
**RC9 state.** Candidate `~/.local/share/dev-artifacts/shadowless/rc9-candidate-342faba/` (sha256 de2bff06…9671,
rc-verify 13/13) is FROZEN until physical validation. Owner decisions all recorded in RC9_READINESS §7: D1–D5, D4,
L4 + S5 deferred (S5 conditions checked in code), K10 accepted on the reviewed call sites (0.4.1 item 2.0).
**Next (owner-initiated only).** Sessions A and B are postponed by the owner. Use the quick card at the top of
`tools/dev/physical-test/OWNER_SESSION.md`: A, then B0 (removes the leftover 0.3.8 grant from Nov 17, which is still
live), then B. If both pass with dev code unchanged, the candidate is RC9 as is.
**Storage (2026-12-11).** Audit: `dev-artifacts/shadowless/storage-audit-20261211.md`. Duo proposal (not
implemented): `duo-storage-proposal-20261211.md`. Approved cleanup stages 1–2 done with `git worktree remove` (no
force), branches kept: 175 worktrees removed, 15.7 GB freed (df). Manifests and summary in
`dev-artifacts/shadowless/cleanup-20261211/`. 22 idle Codex brokers bound to those worktrees were stopped. Kept:
unified + caches, ci-mirror, dev-linux-038, win034, corereview/dynreview/enginereview/parity-codex (untracked review
docs), r6a/r7c/r8b/winfolders-codex (unmerged). Stage 3 (debug caches in unified, old dev bundles, scratch) and the Duo
changes still need owner approval.

## >>> (superseded) RESUME HERE (2026-12-11 ~14:20, 0.4.0 finishing session) <<<
Nothing pushed or published. RC8 untouched. No personal capture. No system permission changed. Supersedes below.
**Repo.** `dev/0.4.0-unified` @ 342faba + this commit. Merged today: 151a17a physical-test runner (Codex review
sol/high, fixes 07fa8e7: systemd-scope cleanup, start rollback, session B restoration checks, bounds, exec bits);
342faba L8/L9 core fixes (review result-2: L8 moved to the migration path Core really runs, a3c61e2).
**Gates at 342faba.** Workspace 519/0 (after the owner's `pacman -Syu`; a run during the upgrade failed only on host
ffprobe missing liblz4 mid-upgrade); core MSVC `--tests` 0; physical-test 5/5.
**RC9 candidate (local).** `~/.local/share/dev-artifacts/shadowless/rc9-candidate-342faba/` AppImage sha256
de2bff06…9671, built from 342faba, `rc-verify --capture` 13/13 PASS (BUILD.txt, rc-verify-RESULTS.txt). It becomes RC9
without rebuild if dev code does not change before the prerequisites close.
**Open (RC9_READINESS §7 "Exact RC9 build prerequisites").** Owner confirmation of D4, K10, L4 and S5 deferrals;
owner sessions A and B on that exact file (`tools/dev/physical-test/OWNER_SESSION.md`, started only by the owner).
Recorded decisions: D1 bundle libmpv, D2 portal-only, D3 Linux-only RC9, updates off, B8 dispositions.
Public distribution additionally needs gap 10 licence notices + redistribution check.
**Codex.** Reviews this session: b1pkg ×2 (sol/medium), p6bundle (sol/high). No job running.
**Skills.** As below, plus TDD for the L8 follow-up (red first), ponytail (scope cleanup instead of per-PID tracking;
deleted the unused migrate_legacy copy). emil-design-eng not used: no visual correction was needed.

## >>> (superseded) RESUME HERE (2026-12-11 ~13:45, 0.4.0 finishing session) <<<
Nothing pushed or published. RC9 not built. RC8 untouched. No personal capture. Supersedes the block below.
**Repo.** `dev/0.4.0-unified` @ cfc907e (merge of `duo/b1pkg-claude`, tree identical to 33a9f48). Untracked
`tools/dev/audio-lab/` is not ours. Not merged yet: `duo/p6bundle-codex` f3094e9 (owner physical-test runner
`tools/dev/physical-test/`, 5/5 tests; reviewed by Claude, no Codex review → needs owner OK or a review to merge).
**Gates at 33a9f48.** Workspace 516/0; app 107/0 (+1 ignored); app `--tests` MSVC 0 errors; core MSVC `--tests` 0;
shortcuts 6/6; packaging 16/16; overlay 3/3.
**Built (scratch, not a release).** `~/.cache/agent-scratch/20261211-b1-engine/out3/linux-0.4.0/` AppImage
`v0.4.0 · 8702138` (+ packager c377658): `tools/dev/rc-verify/rc-verify.sh --capture` 13/13 PASS, e2e 78/78 (NVENC).
**Fixed this session (SYN, tests first).** Overlay not started by release launcher (29d50bf); release/dev Hyprland
binds collided (127c740, + legacy tag 33a9f48); cold `--show` showed nothing (8e0411e); `--quit` left the resident app
running (8702138); libmpv needed host `/usr/lib/libmujs.so` (c377658; 0.3.3 has it too).
**Codex.** One review this session (b1pkg, sol/medium): 4 findings, 3 fixed, 1 → L4. Quota: 5 h 62 %, weekly 12 %
(reserve). No job running.
**New docs.** `docs/migration/APPIMAGE_ASSESSMENT_040.md`, `GSR_UPSTREAM_MAINTAINABILITY.md`, `MAINTENANCE_PLAN_041.md`,
`docs/perf/INVESTIGATION_PLAN_042.md`, `docs/design/MODULARITY_050.md`, `tools/dev/rc-verify/README.md`;
RC9_READINESS §7 updated.
**Owner decisions open (RC9_READINESS §7).** D1 libmpv bundle (done that way) · D2 portal-only, no KMS helper · D3
RC9 = Linux, Windows stays 0.3.x · D4 Store follows D3 · D5 B8 dispositions (I2, C1, C2 accept; U2/U4/U5 before
updates) · D6 sessions A (real capture) and B (polkit) · L4 + deferred B7 items to 0.4.1 · merge p6bundle · then RC9
build authorization. Gap 10 (licence notices regenerated for the 0.4 closure) blocks a *public* build.
**Skill accountability.** ponytail (packaging plan, rc-verify reuse instead of a new framework, `extract_patchelf`
dropped for the already-extracted patchelf, 0.4.1 filter); superpowers TDD (every fix red first; a hung test was a
fixture bug, fixed with a loop bound); parallel-duo (p6bundle job, b1pkg review, merge check); agent-gui (all
lifecycle evidence); ui-ux-pro-max (theme tokens + contrast rule in MODULARITY_050). emil-design-eng / frontend-design
not invoked: no UI was changed (Quick Editor frozen).

## >>> (superseded) final checkpoint 2026-12-11 before /clear <<<
Supersedes the ~10:15 marker below. Nothing pushed or published. RC9 not built. RC8 untouched. No personal capture.
`~/shadowless-rc4-logs` and `~/shadowless-rc6-failure` are kept on purpose (owner).

**Repo.** Branch `dev/0.4.0-unified` in the `unified` worktree. HEAD = this commit (parent 2ccba14). Tree clean except
the untracked `tools/dev/audio-lab/`, which is not ours: leave it. Merged worktrees rc9diagrev, rc9diag2 and rc9diag3
are kept.
**Gate at 952d8f1+.** Workspace 514/0. MSVC `--tests` 0 errors (per-tree target). Not rerun this session: app
`--features mpv` (104 at 05:20) and helper Qt (14/14 at bfa54c3).
**Duo/Codex.** No active job. The `m9aud` job JSON still says "running", but it is a stale record from 2026-12-08.
Idle brokers for rc9eng, rc9prod and rc9route are left over from earlier jobs (nothing in flight).
**Quota.** Last Codex snapshot (`duo usage`, 13:17Z): 5-hour window 74% used, weekly 82% used (about 18% left).
Reserve it for security, data-integrity and independent verification. Never auto-retry.

**B8 security.**
- Diagnostics are fail-closed (a7b64f7, acdd533, 0bb7725). Codex reviews: rc9diagrev held, rc9diag2 held one item,
  rc9diag3 **closed** with no findings.
- Documented limit: a free-text argument made only of digits is still shown.
- Owner decisions still open:
  - the B8 sign-off itself (do not mark it closed without it);
  - the physical revocation and polkit tests;
  - U4, U5, I2, C1, the C2 ancestry hardening and the U2 final mode, which matter only before `public-updates` is
    enabled (decision #9: it stays off for RC9).

**RC9 blockers (exact; see `docs/migration/RC9_READINESS.md` §1 and §6).**
- **B1, production AppImage.** Gaps 1–6: payload, libmpv, engine staging and the KMS helper, AppRun, release paths,
  release autostart. Includes L1/W1.
- **B2, layer-shell overlay in the production AppRun.** Depends on B1.
- **B4, O5 (d) dashboard fit on software-only Windows.** Needs a decision, then a Windows check.
- **B5, physical P1–P6.**
- **B7, open items:**
  - native Windows registry and runtime;
  - L3, L4, L7–L9, S5, S6, W3–W5;
  - settings-save versus Run-value ordering on Windows (documented).
  - L6 toward off is done (952d8f1), but it has not been run end to end.
- **B8, owner sign-off.** See above.
- **Owner-dispositioned:** B3 (text done) and B6 (synthetic-closed; physical P1/P3 remain).

**Production packaging decisions pending (owner).**
- release paths (U1 gap 5);
- libmpv bundled or required on the host;
- the KMS helper permission model;
- the O5 (d) approach: a femtovg Windows renderer or a dashboard reflow;
- the Microsoft Store stance (W6, release-note text).

**Physical and Windows validation.**
- Physical, before RC9: P1 (microphone, no overruns while muted), P2 (DMS crash on stop), P3 (dynamic app audio),
  P4 (the "Replay audio is incomplete" rejection is gone), P5 (overlay on Hyprland), P6 (player and editor).
  - After an RC9 test build: the phase F matrix.
- Windows (`RC9_READINESS` §4):
  - W2: `config.json` migration runtime;
  - W3: dashboard fit;
  - W4: the GPU black-recording issue is unsolved;
  - W5: phase F on Win10 and Win11;
  - W7: libmpv/femtovg playback.
  - W1 is compile-only, and it is green.

**Completed reports.**
- `docs/perf/CAPTURE_BENCH_20261211.md` (7cf40f4). Raw data, commands and revisions are in
  `~/.local/share/dev-artifacts/shadowless/bench-20261211/`; the bundle is
  `~/.cache/agent-scratch/20261211-benchbundle` (PROVENANCE.txt).
  - NVENC is at parity. The x264 freeze is legacy-only and caused by loading the 0.3 overlay plugin
    (engine-only A/B); unified is clean. No fix assigned.
- Tooling: `tools/dev/bench-lab` (a15b5dc).
- Others: `docs/perf/BASELINE_IDLE_20261211.md`, `CODE_HEALTH_040.md`, `LEGACY_VS_UNIFIED.md`,
  `RC9_SECURITY_FIX_REVIEW.md`, and `~/.local/share/dev-artifacts/shadowless/OVERNIGHT_REPORT_20261211.md`.
- Owner decisions 1–6 are done: B8 (above), revoke outcome bfa54c3, saved-in-main-folder notice 23604ae,
  ROADMAP ef773e6, the benchmark, and L6 952d8f1.

**Deferred (`docs/ROADMAP.md`, "Scheduled after 0.4.0").**
- 0.4.1:
  - remove `ui_state.rs`;
  - producer-side path quoting for log lines;
  - `LEGACY_VS_UNIFIED.md` ranks 3–8;
  - `CODE_HEALTH_040.md` (b);
  - K1/K2 audio debounce and stem start.
- 0.4.2:
  - idle wake-ups (baseline file stays unchanged);
  - engine context switches during capture (318/s against legacy's 71/s at the same CPU; bench report).

**Next.** Wait for the owner (B8 sign-off, packaging decisions, physical round). Then B7 items in the order the owner
picks. Quick Editor stays frozen.

## (superseded) RESUME HERE (checkpoint 2026-12-11 ~10:15 local, owner decisions 1–6 session) <<<
Supersedes the 05:20 marker below. Nothing pushed, no RC9 built, RC8 untouched, no personal capture.

**State.**
- **Branch:** `dev/0.4.0-unified`, `unified` worktree, HEAD = this commit. Untracked `tools/dev/audio-lab/` is not ours.
- **Gate:** workspace 514/0, MSVC `--tests` 0 errors (per-tree target), helper Qt 14/14 at bfa54c3.
- **Decision 1 (B8 diagnostics):** fail-closed at a7b64f7, acdd533 and 0bb7725. Codex rc9diagrev held, rc9diag2 held,
  rc9diag3 **closed**. Awaits the owner's sign-off (RC9_READINESS B8).
- **Decision 2 (revoke outcome):** bfa54c3. **Decision 3 (save toast):** 23604ae. **Decisions 4 and 5:** ROADMAP
  ef773e6.
- **Decision 6 (benchmark):** `docs/perf/CAPTURE_BENCH_20261211.md` (7cf40f4); raw data in
  `~/.local/share/dev-artifacts/shadowless/bench-20261211/`. NVENC at parity. The x264 freeze is legacy-only and
  caused by loading its overlay plugin (single-variable A/B); unified is clean. No fix assigned.
- **B7 L6:** startup repair toward off, 952d8f1 (production launch only).

**Codex.** No job running. Used this session: rc9diagrev, rc9diag2, rc9diag3 (all review-only). Quota at 08:11:
5-hour window 31%, weekly 19%.

**Next.**
1. Owner: B8 sign-off; the bench results.
2. B7 open: native Windows registry and runtime; L1/W1 (B1); L3, L4, L7–L9, S5, S6, W3–W5.
3. 0.4.2: engine context switches during capture (318/s against legacy's 71/s, same CPU).

## (superseded) RESUME HERE (checkpoint 2026-12-11 05:20 local, overnight maintenance session) <<<
Supersedes older markers (02:10 is in git history). Nothing pushed, no RC9 built, RC8 untouched, no personal capture.

**State.**
- **Branch:** `dev/0.4.0-unified`, `unified` worktree, HEAD = this commit. Untracked `tools/dev/audio-lab/` is not ours.
- **Gate:** `cargo +stable test --workspace` 505/0; app `--features mpv` 104; overlay-layer 2; helper Qt 14/14 (plain
  and under `unshare -r`); MSVC `--tests` (excluding gsr-adapter) green with a **per-tree** CARGO_TARGET_DIR.
- **Readiness:** `docs/migration/RC9_READINESS.md`. B6 synthetic-closed; B7 and B8 follow-ups merged (79e7433,
  00b3005, 2774643, 0867785); R5 done. Decision #9: `public-updates` off; U1/U3 are unresolved requirements.
- **Reports (merged):** `CODE_HEALTH_040.md`, `LEGACY_VS_UNIFIED.md`, `RC9_SECURITY_FIX_REVIEW.md`, `docs/perf/`.
- **Morning report:** `~/.local/share/dev-artifacts/shadowless/OVERNIGHT_REPORT_20261211.md`.

**Codex.**
- No job running. Collected tonight: rc9sec3rev (holds fixed in d1a7b1b) and rc9sec4rev (regressions fixed in db479b2,
  which is unreviewed). Owner decides on B8 sign-off; 0.4.1: producer-side path quoting.
- Quota at 05:05: 5-hour window 48%, weekly 21% (resets in about 5.8 days). Selective use; never auto-retry.

**Next (in order).**
1. Owner: B8 sign-off (see RC9_READINESS B8).
2. Owner calls: legacy rank 2 (saved-in-main-folder cue), `ui_state.rs`, 0.4.2 wake-ups, bench-lab quota.
3. Bench-lab capture benchmark (`brief-benchlab.md`); it keeps the x264 scenario-5 freeze for attribution.
4. 0.4.1 backlog: `CODE_HEALTH_040.md` (b), `LEGACY_VS_UNIFIED.md` ranks 3–8.

**Pitfalls.**
- Never put build dirs in tmpfs `/tmp`.
- Never share a Windows check target dir between worktrees.
- For legacy in the lab use XDG_CURRENT_DESKTOP=KDE, never Hyprland.

## (superseded) RESUME HERE (checkpoint 2026-12-11 ~06:15, RC9 release-gate wave) <<<
Supersedes the older RESUME HERE markers below; those are history.

**Repo state**
- **Branch:** `dev/0.4.0-unified` in `~/.local/share/duo-worktrees/windows-a270f9/unified`.
- **HEAD:** the commit adding this section, on top of 1d4bc19.
- **Working tree:** clean, apart from the untracked `tools/dev/audio-lab/` (not ours: leave it).
- **Not done:** nothing pushed, no RC9 built, RC8 untouched, 0.4.1 audit not started. All are forbidden until the owner
  says otherwise.

**Owner workflow (2026-12-11)**
- The owner works from a phone through Remote Control.
- Opus is the lead, integrator and acceptance owner.
- Delegate substantial analysis, implementation, regression tests and reviews to Codex through Duo, at medium effort,
  with at most 2 concurrent workers.
- Run authorised isolated tests autonomously.
- Keep reports concise, with exact paths. Send screenshots with SendUserFile.
- Write checkpoints before context or usage runs out.

**Active Codex jobs (do not cancel or relaunch).** Both write, commit nothing, and Opus reviews them.

| Slug | Task | Base | Scope | Brief |
|---|---|---|---|---|
| `rc9prodfix` | task-mxikx9oc-rwsnr8 | dd1a844 | B7: launcher/migration blockers L2, L5, S1, S2 plus mediums S3, S4, W2, L6 in `crates/core` | `~/.local/share/dev-artifacts/shadowless/briefs/brief-rc9prodfix.md` |
| `rc9audfix` | task-mxil273e-fkugvq | 38ea3f6 | B6: engine patch 0412 for `RC9_ROUTE_REVIEW.md` ranked items 1–3 | `brief-rc9audfix.md` (same folder) |

Briefs require tests that fail before the fix, the Core suites, the Windows check, and an app build (prodfix) or a
from-scratch engine build plus the suite (audfix).

**Checking and collecting a job:**
- Check: `cd ~/.local/share/duo-worktrees/windows-a270f9/<slug>-claude && duo job <slug>`, then `duo result <slug> --short`.
- Collect:
  1. Review the diff in `<slug>-codex`.
  2. `duo commit <slug> codex "msg"`. Check that exec bits were kept: `duo commit` can drop them.
  3. In `unified`: `git merge --no-ff duo/<slug>-codex`.
  4. Run the tests: workspace `cargo +stable test -p shadowless-client -p shadowless-core-proto -p shadowless-media`; app
     `cd apps/shadowless-app && cargo +stable test --features mpv` plus `cargo +stable build --release --features layer`.
  5. Windows check: `RUSTUP_TOOLCHAIN=stable CARGO_TARGET_DIR=~/.cache/agent-scratch/wincheck-target cargo check --offline --target x86_64-pc-windows-msvc -p shadowless-core-proto`.
  6. Engine: `GSR_UPSTREAM_URL=~/.local/share/dev-artifacts/shadowless/gsr-upstream.git engines/gsr/build.sh --work <fresh>`
     (needs `PATH=~/.local/share/dev-artifacts/shadowless/build-tools/venv/bin:$PATH`), then
     `SHADOWLESS_GSR_SRC=<work>/src python3 -m unittest discover -s engines/gsr/tests`.
- **After rc9audfix:**
  - get an independent re-review (`duo new` plus a review brief);
  - re-run the isolated E2E lab with NVENC and x264 (Opus only; the Codex sandbox can't): `tools/dev/e2e-capture/run.sh`.
- **After rc9prodfix:** get an independent re-review.

**Queued next** (as slots free; max 2):
- R4 security review: updater 858193c/a025114; input-overlay authorization 844f3e8/336bb0a; the input grant re-verification.
- R5: the gfix2 stale-snapshot pinning fix, and the O5 renderer fixes e1429e6.
- Remaining R2 mediums: L3, L4, L7, L8, S5, W3, W4.
- Lows.
- The 0408/0409 follow-ups: healthy-gap rejection after eviction; muted-mic loss, but only if owner test P1 shows it.

**Blockers and status.** Single source of truth: `docs/migration/RC9_READINESS.md`.
- B1: production AppImage (U1). L1 and W1 belong here.
- B2: the layer-shell overlay with Alt+Z inside the production package.
- B3: departure text. DONE in `engines/gsr/ENGINE_CONTRACT.md`, "Dynamic app-route lifecycle in 0.4.0".
- B4: O5 (d) Windows dashboard fit. Needs an owner decision.
- B5: physical P1–P6.
- B6: engine fixes (running).
- B7: launcher/migration fixes (running).

**Completed reviews this wave** (merged):

| Review | Report | Merge | Verdict |
|---|---|---|---|
| R1 | `RC9_ENGINE_REREVIEW.md` | c9d952d | 0408+0409 standalone: 4 medium, 1 low |
| R2 | `RC9_PRODUCTION_MIGRATION_REVIEW.md` | dd1a844 | 6 blockers, 11 medium, 3 low. L5, S1 and S2 spot-confirmed in code |
| R3 | `RC9_ROUTE_REVIEW.md` | 38ea3f6 | Hold RC9 for audio integrity. Ranked fixes 1–3 must land before RC9; 4 = P1 |

All three reports are in `docs/migration/`. Earlier review coverage is in `docs/migration/H1_H7_REVIEW_COVERAGE.md`,
`CORE_REVIEW_PHASE_B.md` and `ENGINE_REVIEW_PHASE_B.md`. The Recovery Store has no open review.

**Windows:** `cargo check` for MSVC passed on 2026-12-11 for the Core/client/media crates (including abd3139) and for the
app. That is compile-only. Runtime items W2–W7 are listed in `RC9_READINESS.md` §4.

**Owner decisions outstanding:**
1. Release config/data paths (U1 gap 5).
2. libmpv bundled vs required on the host.
3. The KMS helper permission model.
4. The O5 (d) approach: femtovg Windows renderer or a dashboard reflow.
5. The Microsoft Store stance.
6. Authorisation for the next physical bundle and for RC9.
7. Cleanup of the merged worktrees qeassess, volbug and qeimpl (asked, not answered).
8. Cleanup of the finished review worktrees rc9eng, rc9prod and rc9route (merged; not yet asked).

**Quick Editor:**
- ACCEPTED and FROZEN at d234648 for 0.4.0. No redesign.
- Polish candidates, only on request: auto-hide controls on pointer-leave during playback; the copy explanation as a
  tooltip; the expanded panel and waveforms in 0.5.0.

**Legacy reference:**
- `~/.local/share/dev-artifacts/shadowless/legacy-linux-023bb25`.
- Path prefixes in `docs/migration/LEGACY_PARITY.md`: `L/` = Linux 023bb25, `W/` = Windows fda5ccc, `W34/` = 0.3.4 RC 73e23de.

**Test infrastructure:**
- **E2E:** `tools/dev/e2e-capture/` (bwrap, headless sway @60Hz, xdph, `--encoder gpu|cpu`, `--group-rules`). Results
  are in `~/.local/share/dev-artifacts/shadowless/e2e-capture/`; read `RESULTS.md` first.
- **Physical-test harness:** `tools/dev/physical-test/test.sh` (bundle; `library` and `stop`).
- **Quit scenarios:** `tools/dev/quit-e2e/`.
- **Real-input harness:** `tools/dev/vinput/`.
- **Software-renderer checks:** `tools/dev/o5-shots`.
- **Benchmarks:** `docs/migration/BENCHMARKS.md` and `BENCH_GAMES_PLAN.md` (prototypes/bench scripts). Game benchmarks
  have not run.

**Artifacts and diagnostics:**
- **Current physical bundle:** `~/.local/share/dev-artifacts/shadowless/physical-test-db42667` (OWNER-TEST.md, runs/*/verify).
- **Older bundles:** `physical-engine-test-*`, `e2e-bundle-2fa7fc5+0411`.
- **Quick Editor shots:** `quick-editor-layout3/shots/`.
- **Briefs:** `briefs/`.
- **Duo ledger:** `~/Desktop/Projects/Codex/Shadowless/DUO-LEDGER.md`.
- **Scratch:**
  - `~/.cache/agent-scratch/20261210-volbug-live` (live test library, including pattern-*.mp4 synthetic clips);
  - `~/.cache/agent-scratch/wincheck-target`.
  - Both are auto-pruned after 7 days.

**Quota** (`duo quota`, 2026-12-11 06:13): Codex primary 63% left (resets in about 3 h), secondary 39% (about 6 days),
so Duo is in selective mode. Claude usage was not measured.

## Critical-fix wave 2026-12-10 (Claude lead, Codex jobs)
- **>>> RESUME HERE (2026-12-10 ~21:30, Quick Editor + playback volume) <<<** HEAD = this docs commit on 0c2059b. Nothing pushed.
  - **ACCEPTED 2026-12-11 (owner): d234648 is the 0.4.0 Quick Editor. Design and functionality FROZEN; no further
    redesign.** Minor polish candidates (only on request): auto-hide the overlay controls when the pointer leaves the
    player during playback (never while a control is focused or in use); move the "Video is copied…" explanation into a
    tooltip; revisit expanded audio-panel comfort and waveform appearance in the 0.5.0 redesign.
  - **Release readiness:** `docs/migration/RC9_READINESS.md` (blockers, reviews R1-R5, physical, Windows, RC9 gate).
  - **Layout pass 3 (owner review 2, media-player composition):** controls overlaid on the picture (seek + play/time/volume/
    Audio groups/full screen, degrade by width), groups collapsed by default as cards (whole card toggles, partial "2 / 3"),
    "Expand groups" shows header + app lanes (40 px) in a bounded scroll area with a drag divider (dbl-click resets; preview
    >= 210 px), M:SS / H:MM:SS everywhere (display only), 14 px trim handles, whole-second ruler. 720p preview 590x332.
    Shots: `~/.local/share/dev-artifacts/shadowless/quick-editor-layout3/shots/`. Not owner-approved yet.
  - **Layout pass (owner review, after 0c2059b):** near-full-window editor (compact 52/26 chrome), preview takes >=65% of the
    shared height (more when lanes need less; 410x230 at 720p, 888x500 at 1080p), picture/seek/controls share one width,
    explicit group headers even for one-app groups (single-track flattening reverted). Shots:
    `~/.local/share/dev-artifacts/shadowless/quick-editor-layout2/shots/`. Not owner-approved yet.
  - **Merged:**
    - **9d2c6e4 volbug:** two causes of "volume kills the sound".
      - The EOF pause state is now honest: keep-open re-paused while the app cached `paused=false`. Play at EOF rewinds.
      - Playback volume is linear amplitude and capped at 100% (`player.rs` `mpv_volume`). It was cubic up to 130%,
        and up to 200% in the editor.
      - Live-verified in agent-gui; see `verify/volume-bug/after-fix/NOTES.md` in the db42667 library run.
    - **0c2059b qeimpl, the owner's Quick Editor direction:** legacy layout with current components.
      - Layout: transport with an Audio groups selector, VIDEO RANGE, AUDIO TRACKS, Merge checkbox, Save trimmed copy.
      - Removed from Quick Editor only (Core keeps them): sidebar, Audio and Output menus, gains, limiter, fast/precise, Replace.
      - New trim mode `quick-copy`: video packets copied. MP4/MOV get an exact start through an edit list; other
        containers cut at the shown keyframe.
      - Opus review fixes are listed in the commit message.
    - **0ebd11d:** e2e-capture `--group-rules`. "Game/Chat/Music under PC" was missing lab `audio_rules`, not a
      product defect.
  - **Live evidence** (agent-gui; new Core and app; 21 original clips sha256-identical afterwards):
    - Export 1: 2.006-9.926 s with Music off gives 3 Opus tracks, a rewritten group map, 238 video packets
      bit-identical, and a first frame equal to the source at 2.006 s.
    - Export 2 (merge): one AAC "Mix" track with 440/660/880 Hz, peak 0.69.
    - Selector and lanes share state; monitoring drops an unselected group.
    - Strip and lane playheads align to the pixel.
    - Screenshots at 720p and 1080p: `~/.local/share/dev-artifacts/shadowless/quick-editor-qeimpl/shots/`.
  - **Tests:** client, core-proto and media 337 pass; app (`--features mpv`) 102 pass.
  - **Follow-ups (not blockers):**
    - The `probe keyframes` JSON must fit a 4 KB line, so long MKV clips fail safe (Save is blocked). Better:
      `keyframe-at <ms>`.
    - The Notification style and size labels are untranslated lowercase.
    - Physical NVIDIA/PipeWire and Windows playback are unverified.
  - **Worktrees** qeassess, volbug and qeimpl are merged. Their cleanup was not yet authorised.

- **>>> RESUME HERE (checkpoint 2026-12-10 19:00, isolated E2E suite PASS) <<<**
  - **Branch:** `dev/0.4.0-unified` in `~/.local/share/duo-worktrees/windows-a270f9/unified`. HEAD is the commit that
    adds this section, on top of 56e9b83. Nothing pushed. The untracked `tools/dev/audio-lab/` is not ours: leave it.
  - **Merged this wave:**
    - **a29c448:** engine 0410 (initial route setup is not a replay outage) and 0411 (a normal app departure or a
      state-only node update is not an outage; identity kept). Both by Codex, reviewed by Opus.
      - Engine suite: 73 run, 1 skipped.
      - A fresh build is byte-identical to the binary that passed E2E. Build: `~/.cache/agent-scratch/gsr-engine-merge-P8kg`.
    - **90367ad and 56e9b83:** `tools/dev/e2e-capture/`.
      - What it is: a portal E2E harness (bwrap, headless sway @60Hz, xdph, `-w portal` only) with an encoder axis,
        `--encoder gpu|cpu`.
      - Offline tests: 12 OK. `run.sh --self-check` PASS.
  - **E2E result: PASS 6/6 with NVENC and x264, 16 playable clips.**
    - Location: `~/.local/share/dev-artifacts/shadowless/e2e-capture/`. Read `RESULTS.md` there; the final runs are `*-final`.
    - Lab bundle: `~/.local/share/dev-artifacts/shadowless/e2e-bundle-2fa7fc5+0411` (2fa7fc5 with the engine
      swapped; PROVENANCE-0411.txt). The 0410-only copy `e2e-bundle-2fa7fc5+0410` is superseded and can be deleted.
    - Run: `tools/dev/e2e-capture/run.sh --bundle <bundle> --encoder gpu|cpu --out <new dir>`.
  - **Lab pitfalls (keep):**
    - The headless sway output must have an explicit refresh (`@60Hz`). With refresh 0, xdph delivers about 1 frame/s.
    - Replay saves must come after the buffer is full.
    - `duo commit` drops exec bits.
    - `duo codex <slug> --resume` resumes the latest session, which may be a read-only review session.
    - Codex's sandbox cannot run the live lab (no render node, no D-Bus bind). Opus runs it.
  - **Observations, not blockers:**
    - Dynamically attached app stems start 0.13-0.41 s after capture start, attached serially about 140 ms apart. A
      0.4.1 candidate.
    - The 0410/0411 debounce allows up to 0.5 s of unreported loss at an app's start, or at its exit after a real
      link loss.
  - **Physical bundle (current):** `~/.local/share/dev-artifacts/shadowless/physical-test-db42667`.
    - Contents: engine 0001-0411 (byte-identical to the E2E-tested binary); Core/app reused from 2fa7fc5 (no Rust
      change since); see PROVENANCE.txt.
    - Owner guide: OWNER-TEST.md. `./test.sh library` opens the app on isolated copies of the 16 clips (mock Core);
      `./test.sh stop` closes it.
    - Real-app verification PASS: browser, playback/seek, tracks, solo/mute/gain (measured), groups, waveforms, and
      three export layouts. Report: `runs/20261210-192625-GlCqHNlu/verify/REPORT.md`.
    - The superseded bundle physical-engine-test-2fa7fc5 is kept.
  - **Audio lifecycle analysis:** `docs/migration/AUDIO_ROUTE_LIFECYCLE.md`.
    - Initial attach latency and normal join/leave are intentional lifecycle boundaries.
    - The 0411 loss-before-departure race is a residual contract gap (one PipeWire round trip). Plan: document it in
      0.4.0, fix in 0.4.1.
    - The 0.5 s first-route grace is not an end-to-end bound, because discovery backlog is excluded.
  - **Follow-ups:**
    - rewrite verify-library.sh around coordinates and the app trace (no AT-SPI, and agent-gui lists no window);
    - UI nits: the mixer "+" overlapped by the scrollbar; the editor Output dropdowns show "0";
    - E2E clips captured with app→group rules.
  - **Duo debt** (DUO-LEDGER.md, not fixed):
    - `--resume` picks the latest session, which may be a read-only review;
    - `duo commit` drops exec bits;
    - `duo clean <slug>` removes both worktrees.
  - **Remaining physical validation** (needs the owner's desktop):
    - run bundle 2fa7fc5 on real Hyprland/xdph, including the picker UI;
    - a physical microphone (the 0408 fix on hardware);
    - real apps and games;
    - verify the DMS crash on shutdown (NOT passed, not claimed fixed);
    - KMS (not testable without privilege);
    - test-2 replay rejection: likely explained by the 0410 bug (app start inside the window); confirm on hardware.
  - **Outstanding RC9 blockers and reviews (RC9 not built):**
    - re-review of 0408 and 0409 (risks: `recorder_prepare_app` on a partial recorder struct; the eviction summary may
      reject a healthy gap under churn);
    - b206d66 not re-reviewed;
    - the two engine-fix3 lows;
    - the owner's layer-shell overlay requirement;
    - S3 launcher integration and Windows migration;
    - the LEGACY_PARITY O5 software-renderer transform regressions;
    - the physical gates above.
  - **Out of scope until the owner says otherwise:** the 0.4.1 audit, pushing, publishing and RC9.
- **Engine fixes integrated (2026-12-10, 2fa7fc5), not physically verified:**
  - **What merged:** micfix 0408 (managed-microphone buffering) and g3fix 0409 (the five G3 mediums), both by Codex,
    reviewed by Opus.
  - **Combined verification:** a fresh build is patched tree 83611e69. The engine suite passes 63 tests (1 skipped);
    the workspace passes 456 tests.
  - **Reusable engine build:** `~/.cache/agent-scratch/gsr-engine-2fa7fc5/build`.
  - **Still open:**
    - physical verification;
    - an RC9 re-review of 0409: `recorder_prepare_app` now runs on a partial recorder struct, and under heavy churn
      the eviction summary can reject a healthy gap;
    - the DMS crash is not claimed fixed.
  - **Next:** a single physical test bundle from 2fa7fc5 with `tools/dev/physical-test/test.sh`, once the owner says
    to build it.
- **Owner, 2026-12-10, next steps:**
  - **Integrate:** once micfix and g3fix finish, review, verify their combined behaviour and integrate if they meet
    the acceptance criteria.
  - **Next bundle:** the next physical test bundle includes both engine fixes (no intermediate bundles), built from
    the integrated branch and using `tools/dev/physical-test/test.sh`.
  - **Roadmap:** the release sequence is renamed (0.4.1 Code Health & Reliability with a read-only audit, not
    started; 0.4.2 Performance; 0.4.3 Smart Capture & Storage; 0.5.0 Identity, Customization & Modularity).
- **Physical test 2 (2026-12-10, bundle 4662d39), follow-up.**
  - **Findings:**
    - the save was rejected with "Replay audio is incomplete";
    - DMS restarted at `./test.sh stop` (evidence: `runs/20261210-141922/logs/incident-dms-restart/INCIDENT.md` in the
      bundle);
    - 21 PipeWire overruns on the engine's own microphone stream while the microphone was muted.
  - **Done (Opus):**
    - a85ee27: Core now judges replay route outages per save, not as a permanent flag. The trigger of the physical
      failure is still unknown.
    - a85ee27: a bounded, timestamped engine log in `core.log`.
    - 5882569: the app handles SIGTERM gracefully (WAYLAND_DEBUG in a private sway shows the toplevel destroyed
      before disconnect, 0.2 s).
    - 5882569: `tools/dev/physical-test/test.sh` with a polite app close, full degradation in `status`, and state
      snapshots at stop.
    - The DMS crash is NOT claimed fixed until physical verification.
  - **Delegated to Codex (2026-12-10, quota rebalance):**
    - `micfix`: the microphone overrun, engine patch 0408, owns `audio_input.c`/`audio_capture.c`.
    - `g3fix`: the five G3 mediums (engine-fix4), patch 0409, owns `recorder.c`/`pipewire_audio.c`.
    - Opus integrates and accepts both. No new test bundle or RC9 until the owner asks.
  - **Mic overrun analysis so far (Opus, read-only):**
    - Patch 0201's managed microphone reads with a non-blocking single `pa_mainloop_iterate` per loop, sleeps one
      frame when no full chunk is ready, and requests `maxlength = fragsize = chunk`, i.e. a one-chunk server buffer.
    - The journal shows `avail` up to 20 KB against `max` 15360. Each overrun skipped 12-17 KB, which is real server
      discard; the engine's clock pads the gap with silence, so sync holds but samples are lost.
    - The `read` counter grew steadily while the microphone was muted, so muting did not stop delivery.
- **Physical test 1 (2026-12-10):**
  - **Result:** it stopped at `req start` with `Audio spool: Not a directory`, caused by a symlinked clips-folder
    ancestor.
  - **Fix:** fixed in 4662d39.
  - **Rebuilt bundle:** `~/.local/share/dev-artifacts/shadowless/physical-engine-test-4662d39`. The Core is new; the
    engine and app are byte-identical to 933def4.
  - **Status:** awaiting the owner's re-run.
  - **New RC9 requirement:** the full layer-shell overlay experience.
- **Physical engine test build prepared (2026-12-10, owner-authorised; not run).**
  - **Bundle:** `~/.local/share/dev-artifacts/shadowless/physical-engine-test-933def4`, at 933def4, engine patched
    tree 1deca7d2.
  - **Verified hardware-free:**
    - workspace 451 tests, app 104, app selftest, engine 54 unit tests (1 skipped), o5-shots;
    - engine `--info` in a private headless sway: all contract lines, `dynamic_audio|0` with PipeWire unreachable on
      purpose;
    - Core negotiation with the real engine (`DynamicAudioUnavailable` refusal);
    - mock dry run;
    - player and Quick Editor with a synthetic 6-track clip;
    - safe stop with no leftovers; RC8 untouched.
  - **Found:** the repo test suites write waveform thumbnails into `~/.cache/shadowless-dev/thumbs`, a
    test-isolation gap in the dev cache only.
- **After checkpoint 014de3d (2026-12-10 night).** 433 → 451 workspace tests green.
  - **Review fixes:**
    - G1/G2/G3 collected, results in `H1_H7_REVIEW_COVERAGE.md`.
    - e42a979 fixes the G1/G2 findings: both H2 bits, lease mandatory, independent game/music gain.
    - 5502bd0 fixes the 2 mediums from the gfix re-review (pinned inode bytes; lease drop guard); `gfix2` re-review
      running (low effort, collect with `duo review g2rev --collect`).
    - The five G3 engine mediums are NOT fixed (engine-fix4, an RC9 blocker, not a physical-test blocker).
  - **Production paths:**
    - 1340e56: release launcher `shadowless-core launch` behind AppRun, 0.3 CLI/identity/autostart, legacy-instance
      guard, runtime socket `$XDG_RUNTIME_DIR/Shadowless/core.sock`.
    - abd3139: Windows `config.json` migration (not compiled for Windows).
    - 36183fa: `PRODUCTION_PATHS.md`, including the Store findings.
  - **O5** (e1429e6): fixes a/b/c/e, checked with `tools/dev/o5-shots`; d (dashboard fit on software-only Windows)
    is open.
  - **Plan:** `PHYSICAL_ENGINE_TEST_PLAN.md`, not built and not run.
  - **Open:**
    - review the new upgrade paths;
    - engine-fix4;
    - O5 d;
    - Store paths;
    - P4, the updater and input-access reviews, M7 and M10.
    Disk: 93% used, 34 G free (nothing deleted; the `o5-shots/target` folder is 868 M and regenerable).
- **Checkpoint 014de3d (2026-12-10 late):** 5ca2174 fixes verifycp r3 (1 medium: same-inode journal rewrite; stamp compared at removal; mutation-checked) and runs the mismatch test through Core's event loop. 014de3d adds `crates/core/src/paths.rs` (build-time profile: cargo feature `production` = 0.3 identity/locations; every other build = `shadowless-dev`/`ShadowlessDev`), production serve defaults (clips/tokens/legacy file), and routes thumbnails, UI state and Windows settings through it (Windows dev no longer writes into `%LOCALAPPDATA%\Shadowless`). `ENGINE_FIX2_DISPOSITIONS.md`: implementer dispositions for engine H1-H7 + the two engine-fix3 lows classified non-blocking. Owner approved the production-path decisions. Grouped reviews G1/G2 launched (slugs g1rev/g2rev, base 27a413b^, medium); G3 next. In progress (Opus): launcher/AppRun, runtime socket, Windows config.json migration, PRODUCTION_PATHS.md, O5 animations, physical engine test plan.
- **MERGED 2026-12-10:** core-recovery d930aa0 (3 Codex rounds; conflict in spool/mod.rs resolved to branch + diagnostics notice!; integration fixture + output-root journaling hook included), then Claude fixes of the round-3 review: 019f805 (high, unjournaled cross-volume backup), 724ff49 (high, interrupted final cleanup pinned the backup), 3384015 (medium, broken former root hid healthy roots), 8267c12 (medium, recovery-changed after spool recovery; classification test only). engine-fix3 c575f70 (0400-0407; two lows open: outage-allocation-failure bound, final short-outage diagnostic at teardown). build.sh executable 5390654. Verified: workspace 405 passed/0 failed; media 71; engine fresh build from dev + fixtures OK (1 optional skip).
- **Core adoption of the engine contract (Opus, 2026-12-10, 181d8f6):** gsr-adapter parses `shadowless_audio_ready|1` / `_terminal_inventory|1` / `_commit_cleanup|1` into `EngineInfo` (absent = old engine, never claimed). `contract_events.rs`: strict serde parse of ready / recording-result / replay-finalized; reader allows 2 MiB only for the `gsr info: shadowless-engine-contract: ` prefix (4 KiB elsewhere), oversized → `RecorderContractEventTooLong`, malformed/non-UTF-8/incomplete → `InvalidRecorderContractEvent` (both poison saves), unknown contract events ignored. H1: dynamic launch on a ready-capable engine waits `startup_timeout` for a ready ack matching mode and spool (`DynamicAudioReadyTimeout|Mismatch`, conflicting duplicate → `ConflictingRecorderReady`); `audio-effective.dynamic_audio_ready` is null for old engines. H5: recordings/replay saves require exactly one consistent successful inventory for the path (identical duplicates ok, bounded backlog 4); Core cross-checks it with ffprobe (stream count, one stem per audio stream, spool stem ↔ manifest stream index, duration ≤ file+250 ms) before cleanup. Receipts: `verify_publication` accepts a manifest receipt matching `lstat(base)` dev/ino (precedence over journal state) else a durable journal (`committed|published|cleaned`); no evidence → retain (closed a hole: with journal retirement Core previously skipped publication proof). Scan/recover treat receipt-only sessions as cleanup (never remux). Tests: adapter 42, Core 182+, workspace 415/0; mutation-checked rejection cases. Not done: replay inventory vs ffprobe (adapter self-consistency + path only); real-engine run (owner gate).
- **Independent verification (2026-12-10):** verifycp r1 (high, 019f805..181d8f6) found 3 high and 1 medium; all were reproduced and fixed in b38b592 (atomic session creation, nested-quarantine cleanup, flag recheck after the inventory wait, replay inventory vs the layout worker's probe). r2 (medium, the b38b592 fixes) found 2 medium; both reproduced and fixed in b206d66 (a mismatched replay is kept but not announced; cleanup removes only validated handles). **b206d66 not re-reviewed** (quota at reserve level): obligation preserved. Full per-H coverage: `docs/migration/H1_H7_REVIEW_COVERAGE.md`. `duo review --status/--collect` worked this time. Workspace 422/0. P4 idle compression stays deferred until the re-review of b206d66 is clean.
- **Owner checks 2026-12-10:** `dynamic_audio_confirmed` is true only after a ready ack from an engine advertising `shadowless_audio_ready|1`. Older engines are never confirmed (`dynamic_audio_ready` null; activity is reported separately as `dynamic_audio_activity`). Replay saves: Core checks the inventory on the probe the clip-layout worker already runs, so no file is read twice. S3 launcher integration is a release gate in LEGACY_PARITY (blocked on the release-path decision; Windows migration not implemented). The software-renderer transform regressions are tracked as LEGACY_PARITY O5 (release requirement).
- **Status checks 2026-12-10:** S3 migration = Core implemented and synthetic-tested (2e67588, `--legacy-config` only); no launcher passes it yet (production AppRun not built), Windows not done. Disk: 35 GB free (93%, >90% tier) after the earlier authorised cleanup; no further deletion done. Software-renderer `transform-scale` regressions still OPEN (not fixed): overlay toast Glyph 1.35 (overlay.slint:185), LineIcon hover 1.05 (:268), panel `transform-scale: root.k` (:424), dashboard `root.fit` (dashboard.slint:62, Windows software build), timeline marker rotation/scale (editor/timeline.slint:97).
- core-recovery 2dbce89 and engine-fix3 b6d194b (Codex, medium, committed on their duo branches, NOT merged). Sol high-effort review (justified: large data-integrity diffs) found issues: core-recovery 2 high + 2 medium, engine 1 high + 2 medium. Fix round 1 running from `docs/migration/briefs/*-fix1.md` (fresh sessions, medium).
- Integration owner items after merge: wire `journal_spool_output_root()` in ipc/capture.rs on validated root change; update lifecycle fixture `durable_engine_commit_is_retained_when_core_cannot_verify_cleanup` (now expected to clean); Core adoption of the engine manifest publication receipt (published_dev/ino) so a crash after engine cleanup is reclaimed, not just retained; Core consumption of the new ready/inventory events (H1 Core side).
- Pre-existing flake (also on dev, ~1/4 full runs): shadowless-media `recovery::tests::boot_and_session_expiry_require_explicit_policies`.
- Duo V2 live observations: saver `normal` admitted both launches; provider tracking + session ids OK; quota refreshed from live logs (5h 100%→64% after the two medium jobs, weekly 84%→79%); contexts 141k/182k (over ctx thresholds; fixes use fresh sessions); `duo review --status` reported a running review as "finished (uncollected)" and `--collect` found nothing (status bug; results via `duo result <slug>`); reviews took ~1 min each at high.
- Review rounds: fix1 (core 1e2a77f, engine 20f2d1f) re-reviewed on the touched files -> new issues, highs CONFIRMED by Claude in code (engine 0406 publishes the stage even when success=false; Recovery Store pushes the index entry and clears the journal before save -> duplicate id on retry). Fix round 2 briefs `docs/migration/briefs/*-fix2.md` (each fix needs a test that fails before it). Engine tests silently skip all 50 without SHADOWLESS_GSR_SRC; build.sh is mode 100644 and needs the meson venv (`~/.local/share/dev-artifacts/shadowless/build-tools/venv/bin`). Independent check: fresh build OK, 49 passed/1 skipped on 20f2d1f.
- Duo defects/limits for later (no audit now): `duo review --status` reports a running review as "finished (uncollected)" and `--collect` then finds nothing (use `duo result <slug>`); `duo review` has no commit-range option (re-reviews use `--paths` of the touched files, still whole-branch diff for them); router picks gpt-6.2-sol/high for every "risky, size l" review regardless of what changed; reviews finish in ~1-6 min with static-only findings, so high effort is not evidence of depth.
- Codex usage telemetry (session logs): first pair core 4.5M input (97% cached, 123k uncached, 33k out, peak ctx 141k, ~51 cargo test runs), engine 10.2M (98.5% cached, 151k uncached, 38k out, peak 182k, ~53 unittest + ~36 build.sh mentions, test file re-read ~15x). Dominant cost = context re-sent per tool call; fix rounds in fresh sessions stayed at 64-90k. Account 5h window 100%->40% across 2 jobs + 2 fix jobs + 4 reviews.
- H1-H7 final review strategy (owner 2026-12-10): targeted, scenario-driven, reproducible findings with regression tests: crash consistency/interrupted transactions, recovery isolation, fs races/retained handles, missing/replaced files, route interruptions + replay window boundaries, publication receipts/cleanup, video/audio/timestamp coverage, fs compatibility + actionable errors. After fixes, re-review only the affected contracts.
- Cleanup 2026-12-10 (owner-approved): build output of medlife-claude, mfix-claude, markers-codex, m9aud-codex, gamelib-codex, health-claude, recfix-codex, recstore-codex removed; ~10 GB reclaimed (df). Report: `~/.local/share/dev-artifacts/shadowless/cleanup-dryrun-2026-12-10.txt`.

## Status 2026-12-10 (after parity wave 1)
Merged into dev/0.4.0-unified: engine series 0001-0007 + 0100/0101 (stab) + 0200/0201 (gain, mic recovery) (fresh build.sh, tree 43233aad, 29 hardware-free tests); core-audio (probe, activation, events, rules, layout, 4-value levels); core-spool (spool sessions, stem remux, scan/recover); ui-mixer (Media Player mixer, Quick Editor groups). Plan/ownership: `docs/migration/AUDIO_PARITY_PLAN.md`. Reviews: `ENGINE_REVIEW_PHASE_B.md` (hold dynamic audio default-off until its High items are fixed).
**Codex quota exhausted 2026-12-10 ~04:10Z (resets ~08:09Z)**; three jobs failed instantly with the limit error, nothing partial: `engine-fix2` (briefs in scratchpad/prompts; fix ENGINE_REVIEW_PHASE_B H1-H7, M1-M5, M7, M12 as patches 0300+), `core-lifecycle` (wire the spool journal into capture start/stop, startup scan, disk-space warning), `corereview` (adversarial review of core-audio/core-spool). Do not auto-retry (user rule): relaunch with `duo codex <slug> <prompt> --allow-write --critical --effort high` after the reset, or do them in Claude.
**Owner decisions 2026-12-10:** all 7 High findings of CORE_REVIEW_PHASE_B resolved and the 12 Mediums triaged before RC9; no RC build until critical findings are resolved. Dynamic audio default-off is development-only: final 0.4.0 makes dynamic app audio the DEFAULT on supported Linux once engine, negotiation, recovery and physical validation are done. Windows must stay independent of Linux routing settings. Never silently downgrade capture capabilities, acknowledge unapplied gain, or report a successful save with missing stems. Planned stream `core-fix2` (brief: scratchpad/prompts/core-fix2.md) after core-lifecycle merges.
**Duo policy 2026-12-10 (persistent: ~/.claude/skills/parallel-duo/SKILL.md + CLAUDE.md):** max 2 Codex jobs, medium effort default, narrow briefs, `duo ctx`, 5h-window tracking, limit detection fixed (rollout `usage_limit_exceeded`), no auto-retry. Codex 5h window exhausted 05:11Z; resets 09:14Z (04:14 local). `engine-fix3` (patches 0400+: dynamic-ready ack, terminal stem inventory, commit.json cleanup) and `core-recovery` (H6/M8/M9, spool handles) stopped on the limit with partial uncommitted work in their worktrees (kept). Relaunch one at a time after the reset, or Claude does them. Open High: H1 (needs ready ack), H5 (stem inventory/commit.json), H6.
**Input overlay port (H2/H3) 2026-12-10:** branches were already ancestors (nothing to merge); `crates/input` (5 modules, 28 offline tests, MSVC check ok) is the Rust port; remaining wiring list in `docs/migration/INPUT_OVERLAY_PORT.md`. Core input service/settings/verbs merged (3687527); no app UI yet. D2: `crates/diagnostics` + `diagnostics export` verb done, app button pending. U2: `crates/update` policy/installer/curl transport done (not wired into Core/app; network round-trip untested by design). Next: wire verbs `update check|install` + app UI for input/diagnostics/update, Duo resume when quota returns 09:14Z.
**Integration wave 2026-12-10 (Claude, Codex in cooldown until 09:14Z):** a025114 Core `update status/check/install` (off-thread, system curl, distinct phases, install only the offered version from `$APPIMAGE`, dev builds inert); e6bd1e2 diagnostics report + product version and redacted audio/input state; 844f3e8 Settings → Input (opt-in layout, sidecar, consent, grant/revoke/retry) and → About (updates with confirmation, diagnostics export); fe41cfa live input HUD in the overlay process; 32ac4bb Media Player input playback + compact anchored mixer button; ef2e465 helper in the dev bundle. Verified: unit tests (app 97, update 9, Core focused) and private-sway screenshots with synthetic clips, sidecars and key edges (no real devices, no pkexec, no live network). Briefs for the stopped Codex jobs: `docs/migration/briefs/`.
**Parity follow-ups 2026-12-10 (Claude):** e88825d launch at login on Hyprland (legacy-compatible marked block, temp-dir tests only); bab76f7 input sidecar follows its clip to the Trash; 54fae5f About pill → Settings → About; e3c2f97 player mixer column alignment; e7e966c Quick Editor timeline lanes grouped under collapsible group headers; 8436928 Settings → Input layout preview. Deferred (owner 2026-12-10): P4 idle compression only after core-recovery is integrated and verified; it must keep independent audio tracks, metadata, A/V sync and sidecars. S3 (owner 2026-12-10): automatic one-time 0.3 migration in Core (`--legacy-config`, production launcher only; no UI; failure-only notice); deferred prefs preserved in `legacy-0.3-migration.json`; synthetic fixtures only. Open release requirement: production AppImage packaging (U1; `linux/packaging/build_appimage.py` still packages legacy Qt) and the release build's config/clips paths. Durable Codex continuation prompts: `docs/migration/briefs/*.resume.md`; review screenshots: `~/.local/share/dev-artifacts/shadowless/review-2026-12-10-ui/`. Review debt: Opus self-review done 2026-12-10 (858193c updater: O_EXCL private download file, stall-based curl timeout; input grant: busy flag released when the setup thread cannot start; Core grant re-verifies every requested device against sysfs). Still wants an independent (Codex/Sol) review with H1-H7.
**Capability test fix 2026-12-10 (Claude):** `core_serve_gsr_persists_tokens_and_broadcasts_saved_clips` was stale, not a Core bug: a63f11c asserted `caps.dynamic_audio_tracks == None` before d6c39a3 redefined that field as the static `-a` limit (dynamic cap = `EngineInfo`, served by `audio-caps`). Fixed the consumers instead of the contract: client `AudioCapabilities.dynamic_audio_tracks` now parsed; test asserts static Some(6) on `caps` AND dynamic None on `audio-caps`; app About no longer labels the static limit "Dynamic audio tracks" (now "Audio tracks"). Lifecycle 5/5, client 25/25, app 92/92.
Wave 2 after those: input overlay + input access merge (branches duo/inacc-*, duo/vinput-rv-*) for LEGACY_PARITY H2/H3; remaining parity-gate rows; Phase F physical validation (needs the user's hardware).

## 0.4.0 audio parity roadmap (owner decision 2026-12-09): checkpoint after Phase A
**Release rule:** 0.4.0 = functional parity with both legacy apps; dynamic audio, live gain, microphone hotplug (no virtual sink), Media Player mixer and expandable Quick Editor audio groups are IN 0.4.0. Gate: `docs/migration/LEGACY_PARITY.md`. RC8 and the legacy reference (`~/.local/share/dev-artifacts/shadowless/legacy-linux-023bb25`) stay untouched.
**Roadmap (independent, reviewable checkpoints):** A forward-port the GSR fork to upstream 6.2.1 (DONE, below) · B Core integration (engine capability probe, no silent stock fallback, dynamic layout from registered stems, classification into the 5 groups) · C Core-owned persistent spool + journaled finalize + Recovery Store, disk-space accounting, mixed overflow track instead of stopping at 64 apps · D live gain adapted to the 6.2.1 resampler (`engines/gsr/deferred/0900`) + microphone hotplug without a virtual sink (engine-side reopen) · E Media Player mixer + expandable Quick Editor groups · F physical validation (real PipeWire, synthetic apps; the GPU-less sandbox cannot run GSR).
**Phase A (commit 13231a1):** `engines/gsr/` = pinned upstream 6.2.1 (`663efa8`) + 7 ordered patches (titles; dynamic audio; recording-position IPC + collision-free names; parent-death binding; `--info` contract v1 + `SHADOWLESS_AUDIO_SPOOL_DIR`; spool path check). `build.sh` clones, verifies the pin, `git am`, builds; patched tree hash `b79789cd...` reproduced from a fresh clone. Contract: `engines/gsr/ENGINE_CONTRACT.md`; sources/licence: `PROVENANCE.md`.
**Verified (Phase A):** clean build of `gpu-screen-recorder` + `gsr-kms-server` (71/71) from a fresh clone; hardware-free tests 15/15 (11 ported legacy dynamic-audio tests unchanged + contract tests); legacy 6.1.7 reference tests 13/13 (scratch copy); the legacy 6.1.7 fork does NOT build on this system (FFmpeg 9 CUDA header, fixed upstream in 6.2.0). NOT verified: any run of the recorder, PipeWire behaviour, A/V sync, replay buffers, finalize on real recordings (needs GPU+desktop; Phase F).
**Port decisions:** upstream clock-drift compensation and replay-save error reporting kept; fork replay-save error hunks dropped as redundant; late-track offset re-implemented in the new capture loop (`initial_samples`); live gain NOT applied (deferred, rejects against the resampler); KMS helper staging NOT carried (launcher assumption); parent-death binding kept (Core only kills the recorder on graceful drop).
**Open / risks:** (1) encoder.c drops the global `first_pts` normalisation for ALL recordings (fork change, unconditional) - physical A/V + marker test needed; (2) `audio_input.c` amix rule and `init_application_input` rewrite change merged-source tracks even without dynamic mode; (3) activation is by env var - Core must check `--info` first; (4) spool defaults to /tmp until Phase C; no engine-side crash recovery; (5) 64-app cap stops capture; (6) no thread-level offset test (needs a sound device). Codex review (merged as docs/migration/DYNAMIC_AUDIO_REVIEW_PHASE_A.md; High findings to fix in B/C, none block the Phase A checkpoint): H1 stem registered during pause uses get_time not media time; H2 STOP replies success even when finalize failed; H3 optional-audio failures (65th lifetime app, overlong name, late spool open) abort video; H4 no crash identification of spools (Core journal needed). Stock-behaviour changes with the flag unset (parent binding: FIXED in 0007; replay clock/first_pts, RAM retention, app+device mixing, link rebuild, global filename/IPC: open). Independent reviews: `docs/migration/DYNAMIC_AUDIO_REVIEW_PHASE_A.md`, `LEGACY_PARITY.md` (branches `duo/dynreview-codex`, `duo/parity-codex`, not merged until reviewed).
**Scratch (mine, kept for reuse):** `/tmp/claude-1000/s/321875966964/scratchpad/{upstream.4qe5oG (clone+branch shadowless/6.2.1), legacy-ref.*, venv-build (meson), build-6.2.1, engine-rebuild.*, port-tests.*, audio-lab.*}`; `tools/dev/audio-lab/` (uncommitted; bubblewrap PipeWire lab, GSR cannot run in it: segfault without a display/GPU).


## Owner decisions (2026-12-07)
ADR 0008 GPL-3.0-or-later (blocked on distribution checklist) · ADR 0009 Rust Core + supervised engine hosts (keep C# Windows engine, GSR on Linux) · ADR 0010 portal-first, no privileges, KMS broker only after security validation · Slint preferred UI (do not prolong comparison with Qt) · resident independent overlay approved. Constraint now: NO real captures, NO privileged changes, NO interruptions of the owner's live Shadowless session / PipeWire until the owner authorises.

## State (see `docs/migration/STATUS.md` for the validation level of each row)
- Layout: `crates/{core,contracts,gsr-adapter}` (workspace, `cargo test --offline` = 25 pass), `apps/overlay-layer`, `tools/perms-fixtures` (22 pass), `prototypes/{ui-qt,ui-slint,bench}`, `docs/migration/*`, `docs/agent/decisions/0007-0010`. `src/`, `native/`, `linux/` untouched. `docs/platform-linux/` still needs a hand merge.
- Evidence already gathered (don't redo): `BENCHMARKS.md` (matrix, soak, overlay, decode), `UI_DECISION.md`, `research/{LICENSE_AUDIT_REPO,AUDIO_ADAPTER,OBSBRIDGE_AUDIT,PERMISSIONS_REVIEW,PORTAL_RESTORE_TOKENS,GSR_CONTROL,LINUX_PERMISSIONS,LIBOBS_RS}.md`, `THREAT_MODEL.md`.
- Key facts: pkexec per recorder start causes the password prompt; user-executable cap_sys_admin helper rejected (critical); restore tokens are single-use, GSR saves the new one (`portal.c:220`), Shadowless currently passes no restore flags; ObsBridge is 5 exports, the engine is `ObsReplayEngine.cs`; GTX 1650 has no AV1 hw decode; Slint needs GL-state isolation + resolver refresh per notification + context freed on leaving the player (+`malloc_trim`).
- Active jobs: none (all Codex jobs COMPLETED and verified). The agent-gui private desktop was stopped.

## Milestone m2core (2026-12-07, merged locally into dev/0.4.0-unified; `cargo test --offline` = 36 pass)
- **Portal restore tokens, isolated lab 18/18** (`tools/portal-lab/`, results `docs/migration/research/PORTAL_RESTORE_RESULTS.md`): real portal 1.22.1 + xdph 1.5.0 + real GSR on a PRIVATE bus/pipewire/headless sway (not Hyprland: headless Hyprland needs DRM). Token persists across recorder/Core/portal/backend/store/compositor/full-stack restarts, revocation -> one prompt, token NOT single-use here, concurrent sessions on one token race (Core serialises), GSR writes token 0644 non-atomically (Core owns a 0600 atomic store). Not covered: real Hyprland (plan B, needs owner go), frame capture, KDE/GNOME.
- **Core** (Codex, verified by me incl. live sockets): overlay IPC server (0600 sockets, reconnect replay, second instance refused), `contracts`-based backend, gsr-adapter implements `CaptureBackend`, token store (0700/0600, atomic, .bak), UI/overlay disconnect does not stop replay. Never run against real GSR.
- **Slint**: Windows cfg-gating, virtualised library, scroll bench 100-10000 clips holds 60 Hz (`prototypes/ui-slint/WINDOWS_PREP.md`). **Win32 overlay** spec + skeleton, **Windows kit** `tools/windows-kit/run-kit.ps1`: all UNTESTED (no Windows host/target, no pwsh).
- Codex queue (same worktree, one job at a time): winhost-extract-plan (running), then core-gsr-real-fixtures, licence-dist-checklist.
- Tooling note: `export RUSTUP_TOOLCHAIN=stable` (no rustup default configured). Codex needs `duo codex ... --allow-write`; duo scope check refuses Cargo.lock/manifest-external files (use `--allow-out-of-scope` deliberately).
## CI (LIVE on the public sanitized mirror; dev is NOT published)
Only `ci/0.4.0-unified` on Zefth051/Shadowless is pushed (owner-authorised, non-force, no tags). **Always `bash tools/ci/push-ci.sh`** (regenerates the mirror from the allow-list in `make-ci-branch.sh`, runs `audit_publish.py`, pushes only on 0 blockers). Feedback: `tools/ci/ci-feedback.sh runs|summary|failed|wait|download`. What is withheld and when it may be published: `docs/migration/DISCLOSURE_REGISTER.md`. Per-run evidence (what each runner really executed): ledger at the end of `docs/migration/STATUS.md`.
Verified by Actions so far (2026-12-08): Linux shared crates tests; Windows 2022/2025 `cargo test --workspace` (named-pipe IPC + ACL + token store + supervisor unit tests), overlay-win build + selftest (API readback only), ui-slint compile+link (not run), libobs 32.2.2 load L1-L3, C# EngineHost builds and its protocol QA passes (hello/caps/malformed/oversized/reconnect/single-instance/shutdown, DACL = exactly current user), classic Build suite on FFmpeg 9.1 from the lock file. NOT verified anywhere: GPU/GL playback, encoders, game capture, per-app audio, hotkeys, real Win10/11 behaviour. In flight: DUO `core-host-e2e` (real Rust<->real C# host, orphan/kill tests), `core-client-crate`.

## Next
1. DUO queue left: `licence-dist-checklist` (LICENSE_DIST.md; also gates hosting FFmpeg/mpv binaries and updating THIRD_PARTY_NOTICES + licences/ffmpeg component text to 9.1). 2. Windows: extract graph/replay engine behind EngineHost (CI is the only compiler), Core<->host replay commands, WPF->Core switch. 3. App: libmpv behind feature `mpv`, audio/settings pages, overlay wiring. 4. Owner gates: plan B (real Hyprland token test), authorised real GSR run (`core serve --backend gsr`, AUTH_TEST_GSR.md), Windows host/GPU tests (kit), ADR 0007, game benchmarks, touching `linux/` launcher for restore flags, FFmpeg hosting/licence, stable-branch FFmpeg fix. 5. Push only via `tools/ci/push-ci.sh`.
## How to resume
`cd ~/.local/share/duo-worktrees/windows-a270f9/unified && git status && cargo test --offline` ; read NEXT_MILESTONE.md; `duo new m2core` from that worktree; run UI prototypes only with `AGENT_GUI_GPU=1 agent-gui run ...` and `SHADOWLESS_NO_OVERLAY=1`; never run Shadowless itself against the real runtime dir (a second launch toggles the live instance).
## DUO notes
8 Codex jobs, first-try OK after verification, 0 reruns, 0 `duo wait`; research/medium 3.4-5.9 min, feature/m 9.8, arch/high 6.9. `duo stats` shows claude-busy 0s (transcript attribution gap). Fixes live in `~/.claude/scripts` (tests: `node --test ~/.claude/scripts/duo-test.mjs`).

## Session close 2026-12-08 (stopped to save usage; nothing running)
**Commits:** dev/0.4.0-unified local HEAD = see `git log -1` (docs close after merge of licence-dist-checklist); last PUBLIC = `ci/0.4.0-unified` @ 054a9a0 (Unified CI 47958752484 + Build 47958752517 both green). Nothing else published; no tags/releases/main changes. DUO slug `m2core` (18 tasks, all Codex jobs done and merged; no job running); worktrees `m2core-claude`/`m2core-codex` are merged up to dev (re-merge dev into them before new tasks); `ci-mirror` worktree = the public mirror (never edit by hand).
**Resume:** `cd ~/.local/share/duo-worktrees/windows-a270f9/unified && git status && RUSTUP_TOOLCHAIN=stable cargo test --offline` then read this file + `docs/migration/STATUS.md` (CI ledger) + `LICENSE_DIST.md`. Push only with `bash tools/ci/push-ci.sh`; watch with `tools/ci/ci-feedback.sh`. No local dotnet: C# is compiled only by CI. Do not run Shadowless itself; headless UI tests only via `AGENT_GUI_GPU=1 agent-gui` (stopped).
**Pending (dependency -> acceptance):**
1. Update FFmpeg notices to 9.1 (needs LICENSE_DIST.md rows; edits THIRD_PARTY_NOTICES.md, `licenses/third-party/ffmpeg/`, docs/platform-linux copies) -> notices name n9.1-12-g79619c55e3 + linked-library sources collected; blocks hosting binaries.
2. Extract graph/replay engine behind EngineHost (WINHOST_EXTRACTION steps 2-4; deps: current host + CI) -> CI QA: replay start/save/stop on a software adapter or explicit NOT RUN for GPU-only parts; no WPF refs.
3. Core<->host replay/audio commands + WPF client switch (dep 2) -> Core drives replay through the host; kit confirms on real Windows.
4. App: libmpv behind feature `mpv`, audio/settings pages, overlay wiring (deps: ui-slint prototype, apps/overlay-*) -> headless selftest + Windows CI compile; GL playback only on real GPU (kit).
5. Owner-gated: real GSR run via `core serve --backend gsr` (AUTH_TEST_GSR.md), plan B Hyprland token test, Windows kit on real Win10/11 (hardware encoders, cross-user pipe test, game capture), ADR 0007, game benchmarks, `linux/` launcher restore flags, FFmpeg hosting/licence, stable-branch FFmpeg 404 fix (`windows` line, unmodified), disclosure of withheld security docs after fixes (`DISCLOSURE_REGISTER.md`).
**Known caveats:** wine prefix and test clips lived only in the scratchpad (disposable); the one push with audit false-positives (1971256) contains no personal data.

## Session 2026-12-08 (m3e2e, merged into dev; owner granted standing DUO-merge authorisation, see CLAUDE.md)
Done: `Shadowless.Engine` + EngineHost replay protocol (CI-green, fake engine only); FFmpeg 9.1 notices (obligations still open: corresponding source, Store static build); app: libmpv player (`--features mpv`, real playback verified headless on Linux), Settings page + paged library served by Core (`settings`/`set`/`library` commands, durable `~/.config/shadowless/settings`), Linux dev bundle `tools/dev/build-dev-linux.sh` (mock backend; run-dev.sh). Last mirror: ci/0.4.0-unified @ 7ac429f, green.
Next: Core<->host replay commands on Windows (host_real test, WPF client switch); mpv on Windows (import lib exists in CI); live replay length for GSR (needs backend support, now applies at Core restart); overlay wiring in the bundle; owner gates unchanged (real GSR run, Hyprland plan B, Windows kit, `linux/` launcher flags, FFmpeg hosting).

## Session 2026-12-08 part 2 (m4win + m5par merged; mirror f163c00 green)
- **Linux end-to-end flow works** with `tools/dev/build-dev-linux.sh` -> bundle `~/.local/share/shadowless-dev-bundle-0.4.0-dev` (rebuild after changes): `shadowless-dev.sh up [--gsr] | ui | status | down`; Core + overlay outlive the UI; dev-only names (`shadowless-dev` runtime/config, data `~/.local/share/shadowless-dev*`), never the stable app's dirs. **Real GSR/Hyprland test PASSED with the owner present** (`docs/migration/research/REAL_TEST_RESULTS.md`; rerun with `tools/real-test/real-run.sh <bundle> <log>` ONLY with the owner at the screen, it opens the portal picker). Focus-steal check inconclusive; audio never tested (`--audio none`).
- Windows: Core drives EngineHost replay (CI-only, fake engine); `WPF_CORE_CLIENT.md` is the plan for the fallback client. Needs real-OBS run via the Windows kit.
- Trash delete, settings, library, libmpv player, i18n scaffold in the app. `shadowless-media` exists but is NOT wired (next: Core `trim`/`probe` commands with a worker thread so ffmpeg never blocks the Core loop, then an editor page).
- Known gaps: replay length for GSR applies on Core restart; overlay shows no length; Rust-composed UI strings not translated; Trash only on Linux same-filesystem; duo review `--collect` is flaky (use `.duo/<slug>/review/result-N.md`).
- Owner gates unchanged: main, tags, releases, sudo, FFmpeg hosting/licence (obligations tracked in LICENSE_DIST.md; they do not block local tests).
- CI check pending at turn end: mirror 784746b (fixes the missing `apps/shadowless-app/i18n` in the mirror that broke the Windows app build on 01302d1). Run `tools/ci/ci-feedback.sh poll` (one-shot) then `summary`/`failed`. Use `poll`, never `wait`, in agent turns. No Codex job is running (m4win/m5par done and merged).

## Turn end 2026-12-08 (later)
- CI: mirror 784746b runs 47976286277 (Unified) / 47976286320 (Build) still in progress at turn end; check with `tools/ci/ci-feedback.sh poll 47976286277` then `summary`/`failed`. Previous failure (01302d1) was the missing `apps/shadowless-app/i18n` in the mirror: fixed in 784746b.
- DUO slug `m6edit`: Codex `core-media` RUNNING (Core `probe`/`trim`/`cancel-trim` over shadowless-media on a worker thread + client API + events; collect with `duo result m6edit --short`, review, `duo commit m6edit codex ...`, then merge both branches). Claude part committed on `duo/m6edit-claude`: Core settings `codec`/`fps` (applied at recorder launch, like replay length) + Settings UI combos; NOT yet merged into dev (merge after Codex finishes; needs a `duo review`; remember `duo review --collect` is flaky: read `.duo/m6edit/review/result-N.md`).
- Next after merge: Editor page in the app using the new client API, then push-ci (mirror needs the app/crates files already allow-listed), poll once.
- DUO usage (2026-12-08): Codex 5h quota ~94% used -> `duo saver` auto = off (Claude alone). New: `duo usage`, `duo saver`, `--fresh` default, context-economy brief rule; see ~/.claude/scripts/duo-usage-audit.md. m6edit core-media still running: collect when done (`duo result m6edit --short`), I review it myself (no Sol review under saver), then merge with duo/m6edit-claude.
- m6edit merged (core-media + codec/fps + trim page). Trim in the app: library row -> Trim -> sliders -> Export (stream copy, keyframe-aligned) -> library refreshes via library-changed. Not done: merge/concat, timeline thumbnails, Windows run. Next solo candidates (FEATURE_MATRIX): hotkeys, autostart, recording/pause commands, per-app audio selection UI, game folders.
- 2026-12-08 solo: Precise/Fast trim + merge (media crate, Core `merge`, UI merge selection + precise toggle), Core `autostart` setting (Linux), Rust-string i18n (`i18n.rs` + `Tr.message`), es translations; matrix rows 11/19/20 updated. Next: recording/pause/resume (Core+GSR SIGUSR2?), per-app audio selection, game detection, Discord presence, hotkeys (portal), timeline thumbnails, import 11 Windows languages. Rebuild the dev bundle after changes (`tools/dev/build-dev-linux.sh`).
- Recording/pause (row 2): trait `CaptureBackend::{set_recording,set_paused}`, supervisor Control, GSR session jobs, Core commands, client API, UI. Needs ONE real GSR run (owner present) for `start recording`, pause/resume and `start both` + `record on/off`; add to tools/real-test. File names: Recording_<local time>.mp4 in the clips dir.
- Presence/game detection (rows 9/16): `crates/core/src/presence.rs`, setting `presence on|off` (default off), catalog = `game-catalog.json` next to the Core binary (bundle copies src/Shadowless/Assets/GameCatalog.json) or $SHADOWLESS_GAME_CATALOG. Needs a live Discord + real game test by the owner. Per-game clip folders not started.

## 2026-12-08 solo: audio selection (rows 5/6)
Core `audio-devices` (via `gpu-screen-recorder --list-audio-devices/--list-application-audio`), settings `output_device`/`input_device` (launch) and `app_audio` (live plan, 4 apps, `-` clears), client `audio_devices()`, three pickers in Settings (es translated). Not done: real recording with chosen devices, device-disconnect recovery, hotkeys (portal), per-game folders, thumbnails, editor track picker, 11 languages. Mirror 802ab9b: Unified CI green, Build was in progress (not rechecked).

## 2026-12-08 solo: shortcuts + audio + editor (rows 5/6/11/15/20)
- Shortcuts: `crates/core/src/shortcuts.rs` (model, shared), `shortcuts_linux.rs` (zbus portal + Hyprland binds), `shortcuts_windows.rs` (RegisterHotKey, CI compile only). Core flag `--shortcuts-app <app-id>` is OPT-IN (tests never touch the desktop); dev launcher passes `io.github.zefth051.ShadowlessDev` and creates a hidden user `.desktop` for it (portal requirement). Windows: env `SHADOWLESS_GLOBAL_SHORTCUTS=1`. Fallback: `shadowless-dev.sh cmd-core save|start|stop|pause on` bound in the compositor. New dependency: zbus (Linux only, Cargo.lock grew ~700 lines).
- Audio: groups/`isolate_apps`/device validation, see matrix. `device:<id>` syntax follows the installed GSR man page; unverified with a real recording.
- Editor: audio-track checkboxes (indices are absolute ffmpeg stream indexes), thumbnails (Core `thumb`). i18n importer in `tools/i18n/`.
- NOT done: per-game folders (protocol change), physical key test, Windows persistence of shortcuts/settings in Core, GUI key-capture widget (text entry today), real recording with chosen devices/apps, full translations beyond es.

## 2026-12-07 late — after manual test round 1 (solo)
- Branch dev/0.4.0-unified, commits 5b79d06, bb6879b, 548ce1e (local; not pushed this round).
- Done: multi-track simultaneous playback + volume/mute + overlap guard in `apps/shadowless-app/src/player.rs`; explicit Core failure text; shortcut received/executed counters; sampler fix. Bundle installed to `~/.local/share/shadowless-dev-bundle-0.4.0-dev` (SHA ok); the running dev Core/UI predate the track-name change until restarted (`shadowless-dev.sh down` + `up --gsr`, env SHADOWLESS_DEV_DATA=~/.local/share/shadowless-dev-test XDG_CONFIG_HOME=…/cfg SHADOWLESS_DEV_AUDIO=mixed).
- Open P0: physical shortcut presses (owner to test; read `received/executed` in Settings and `core.log`).
- Approved design direction in docs/design/proposal-0.4.0.html: original charcoal #141719 + lavender #B69AF7, 320×56 toasts (+ optional large), thumbnail grid (+ optional dense list), HUD top-right customizable per monitor, keep indicators/animations. Full layout awaits owner feedback; also audit old visual options not yet migrated.
- Queued: per-game folders, Windows multitrack/shortcut persistence/game detection, key-capture widget.

## 2026-12-08 — V2 design proposal
- Dev Core/UI/overlay restarted on the latest bundle (core 8eb9d93d…, app 446a9c19…, overlay 668300a4…); old overlay pid killed; token/clips/settings/logs kept; sampler run2.csv still running.
- docs/design/proposal-0.4.0-v2.html: interactive fullscreen overlay (Alt+Z), submenus (audio/gallery/captures/settings), notification variants A–D, indicator comparison, resolutions up to 21:9. Open `#open`, `#open-audio-now`… for static states. Awaiting owner approval; NOT implemented.
- Original overlay (WPF SettingsWindow) audited: ring 46px 5 s spin, dot 1→0.42/1.2 s sine, view enter 8px 220/180 ms cubic-out, panel swap 4px/150 ms, unsaved shake 360 ms, notice 180/140 ms; settings: buffer 15 s–15 min, size limit, source, codec h264/hevc/av1, bitrate, resolution, fps 30–240, audio mixed/separate/advanced, aac/opus, hotkey capture, 5 accent colours.

## 2026-12-08 — after V2 feedback
- Core restarted with `SHADOWLESS_DEV_AUDIO="tracks:1=system,2=mic,3=app:Zen"`, replay started via `req start`; UI launched. Owner to press Alt+F10/F9/Ctrl+Shift+F10 and save a clip; then analyse `core.log`, `shortcuts` counters, clip tracks (`ffprobe` tag `name`/handler, track labels `(all audio)`/`(app)`), sampler run3.
- V3 proposal docs/design/proposal-0.4.0-v3.html (+assets/ real logo variants). Implement only after approval.
- New: apps/shadowless-app/src/keys.rs + `KeyCapture` (commit 39ff4f1). Bundle reinstalled (running UI predates it).
- Next: recover original options (save sound, size limit, icon variants), per-game folders, Windows items.

## 2026-12-08 DUO round `winpar` + overlay V3 implementation (owner approved V3; DUO re-enabled)
- Claude (branch dev/0.4.0-unified, local only): Core overlay protocol v2 (`toast`, `config`, `gallery`, `saving` frames; overlay→Core `hello`, `gallery-request`, actions replay/record/pause toggle, `buffer-N`, sound/indicator toggle, `open-*`), look settings (`indicator`, `indicator_pos`, `notify_style|size|pos|ms`, `sound`, `icon`, `size_limit_mb`), `replay_secs` up to 900, `game_folders` setting; `apps/overlay-layer` rewritten (IndicatorView exact Qt port, ToastView A/B/C/D, MenuView fullscreen only while open, keyboard+pointer, ReplaySaved.wav, 16 ms frame throttle); app Settings section for the look options; `docs/design/legacy-indicators-comparison.html` (no 0.3.9 exists; Qt 0.3.2-0.3.8 and WPF 0.3.1-0.3.3 variants located by blob/commit).
- Codex (`duo/winpar-codex`, merged 634637c): Windows shortcut persistence test, `game_windows.rs` (foreground exe → catalog), multitrack plan gate. Claude added Windows settings file in Core (`ipc/windows.rs`). Job `gamefold` (per-game folders, library side) was running at the time of writing: collect with `duo result winpar --short`, review, `duo commit winpar codex ...`, merge into dev, then wire the save hook in `ipc/core.rs` (setting `game_folders`, detector from presence catalog).
- Verified: overlay in a private sway desktop with fake Core and with the real Core (mock backend): surfaces, keyboard, toasts, sound (audio sink), destruction of the fullscreen surface, reconnect, CPU/RSS. NOT verified: real Hyprland, fullscreen games, HiDPI/fractional scale, multi-monitor, real GSR recording/pause, Windows runtime.
- Pending physical tests (not validated): Alt+F10, Alt+F9, Ctrl+Shift+F10, custom key capture, real multitrack clip, saved toast on screen, restore token, overlay during a game.
- Next: finish gamefold + hook, rebuild bundle (`tools/dev/build-dev-linux.sh`), install, restart ONLY the dev UI, push-ci one-shot.
- Update (late): gamefold merged + hook in ipc/core.rs (`game_folders`, default off; Hyprland detector only, tested with a fake detector). Dev bundle rebuilt, hashes verified, installed to ~/.local/share/shadowless-dev-bundle-0.4.0-dev. NOT started: stable AppImage Shadowless is running (pid 1280) and `shadowless-dev.sh up` refuses to coexist, so the user must run `tools/real-test/physical-round.sh prepare` after closing stable (then `analyse`). Overlay menu now scales to fit small/HiDPI screens; buffers render at scale 1 (blurry on HiDPI, no sharp HiDPI).

## 2026-12-08 m7win (merged into dev; mirror ci/0.4.0-unified @ 842345d pushed via push-ci.sh, 0 blockers; CI run 48106109053 queued, check with `tools/ci/ci-feedback.sh poll` then `summary`)
- Done: Windows Core wiring for per-game folders (foreground-exe detector + catalog next to the Core binary or `SHADOWLESS_GAME_CATALOG`), HKCU Run autostart, Discord presence over named pipe (Codex job `win-autostart-presence`, reviewed + tested by Claude; `cargo test --offline` 51+9 pass; `cargo check --target x86_64-pc-windows-msvc -p shadowless-core-proto` passes locally). Overlay now sharp on integer HiDPI outputs (verified headless sway scale 2; fractional scale not negotiated).
- NOT verified: all Windows runtime (registry, Discord, game detection), real Hyprland/fullscreen/multi-monitor overlay, physical shortcuts. Dev bundle NOT rebuilt since 5e13be5 (rebuild: `tools/dev/build-dev-linux.sh`). Stable AppImage must be closed before `tools/real-test/physical-round.sh prepare` (owner action).
- Backup note: Zefth051/shadowless-dev-private holds a FILTERED copy (SHAs differ; never pull/merge/rebase from it, not a remote of this repo). Maintenance: `duo gc` / `agent-env` exist; clean builds only after `agent-env inuse`.
- Next: check CI result; ship Windows catalog file in the installer/bundle; Windows settings UI for presence/autostart; remaining parity rows (13 input overlay on Windows, 18 idle compression, 21 camera); owner gates unchanged.

## 2026-12-08 STRATEGY CHANGE: port first, redesign later (owner). Read `docs/migration/UI_PARITY.md` FIRST.
- Goal now: Shadowless 0.4.0 = original UX (WPF 0.3.4 RC + Qt dev/linux-0.3.8) on the new stack (Rust Core, Slint, EngineHost, GSR, overlay V3, notifications, libmpv, IPC). NO rewrite, NO new HTML proposals for the main UI, NO arbitrary visual changes. Overlay V3/notifications stay. Indicator variants: `docs/design/legacy-indicators-comparison.html` for the owner's later pick (never blocks).
- Inventories (Codex, cited file:line verified): `docs/migration/UI_INVENTORY_WPF.md` (W-ids), `UI_INVENTORY_QT.md` (Q-ids), each ends with prioritised Core gaps + reusable assets. Reference trees (READ ONLY): `duo-worktrees/windows-a270f9/win034/src/Shadowless` (WPF), `.../dev-linux-038/linux` (Qt).
- Done this round (merged into dev, mirror NOT yet re-pushed after these): Windows Core wiring (game folders, autostart, presence), overlay HiDPI integer scale, Windows test fix (toast frames), CI dev package ships Core exe + game-catalog.json, bundle rebuilt + hashes OK (`~/.local/share/shadowless-dev-bundle-0.4.0-dev`), `main.slint` split into `ui/{theme,tr,types,widgets}.slint` + `ui/pages/{dashboard,library,player,editor,settings}.slint` (page contract = its properties/callbacks; root forwards them), Theme = original `Theme.xaml` palette (NOTE WPF #AARRGGBB vs Slint #RRGGBBAA), Core capture-config API by Codex (`docs/migration/CORE_CAPTURE_CONFIG.md`: sources/monitors/GPU/encoders, container, bitrate, resolution, fps ranges, output root + disk telemetry, atomic multi-apply with rollback, effective-state event). Flaky settings test fixed (unique temp dir).
- CI 48106109053 failed only on a Windows test (toast frames) -> fixed in dev; verify after the next `bash tools/ci/push-ci.sh` (`tools/ci/ci-feedback.sh poll` then `summary`/`failed`).
- FINDING: original window is NOT a sidebar app: 1000x608 frame, 80 px header (ring+brand, Capture overlays button, language popup, gear, Done/Cancel, Esc), page area, 52 px footer (`SettingsWindow.xaml:150-420`). Dashboard = 2 columns: status card (ring rotates 5 s linear, dot pulse 1->0.42 / 1.2 s), capture-overlays card+toggle, Instant Clip / Recording tiles (radius 12, padding 16, ring dash 32,6, context menus), audio chips with volume menus. The current Slint sidebar is the prototype.
- NEXT (owners): Claude: port the original shell + dashboard (needs Core audio live APIs for chips; build status card/tiles/header first), then library/player/editor/settings pages against the inventories; Slint capture-settings page against CORE_CAPTURE_CONFIG.md (shared widgets: toggle, segment strip, combo, slider). Codex: Core audio routing (U6: catalog, routes, live gain/mute/devices, bitrate/codec, meters), then Windows EngineHost recording/pause (U21), input overlay (U14), idle compression, cameras, i18n completion, packaging. One Codex job per worktree; docs say which Core API each Slint page is built against.
- Owner gates unchanged: physical tests (stable AppImage closed first, then `tools/real-test/physical-round.sh prepare`), real GSR runs, Windows kit, main/tags/releases. Backup repo `Zefth051/shadowless-dev-private` is FILTERED (SHAs differ): never pull/merge/rebase from it.

## 2026-12-08 PRE-REBOOT (owner goes to play Fortnite) -> GAMING MODE until the owner says he is done
- CI: mirror b8527b2: Unified CI 48114155114 + Build 48114155232 both GREEN (the Windows toast-frame test fix works). Nothing to fix.
- Codex `m9aud` (audio-routing, Core API U6) was RUNNING (~8 of 25 min, task-mxeyas6h-5bfgvd) when the PC rebooted: WIP is on disk in `duo-worktrees/windows-a270f9/m9aud-codex` (uncommitted: contracts/src/audio.rs, core/src/ipc/audio.rs, core/src/settings/, edits in contracts, ipc/core.rs, ipc/capture.rs, ipc/tests.rs, settings.rs) + snapshot `~/.local/share/dev-artifacts/shadowless/m9aud-wip/{tracked.patch,untracked.tgz,base.txt}` (base b5f5d95). Not validated (no tests had run).
- RESUME m9aud: `cd .../unified && duo poll m9aud`; if the job is STALE/FAILED run `duo codex m9aud --task audio-routing --allow-write --retry` (the worktree still holds the WIP; tell Codex in the brief to CONTINUE from the uncommitted files, not restart). Then `duo result m9aud --short`, review diff, run `cargo test --offline -p shadowless-core-proto` (ONE package, `-j2`) and `cargo check --offline --target x86_64-pc-windows-msvc -p shadowless-core-proto`, `duo commit m9aud codex ...`, merge both branches into dev, record in UI_PARITY U6.
- GAMING MODE rules: max 1 Codex job; `nice -n 19 ionice -c3` for helpers/builds; cargo `-j2` and per-package light checks only (`cargo check -p ...`, no `--workspace`, no FFmpeg/libobs/mpv builds); NO graphical clients, NO agent-gui/headless desktops, NO GPU tests, NO GSR/PipeWire dev sessions, NO bundle rebuild, no heavy disk work; do not touch Fortnite/EAC/game processes; no privileged changes. Heavy verification -> push-ci (remote) or log it as PENDING below. Never mark unrun things as validated.
- Claude in Gaming mode: port original shell (header 80 px, footer 52 px, page area; `SettingsWindow.xaml:150-420`) + dashboard (status card, overlays card, mode tiles) as Slint source only (compile-check with `cargo check -p shadowless-app -j2` if light enough, else leave for CI), assets/animations/i18n, modular UI. Codex: m9aud, then light unit-test APIs and parity review.
- PENDING HEAVY VALIDATION (not done, do after gaming): visual check of the ported shell in headless sway, bundle rebuild, physical round (`physical-round.sh prepare`, owner present), real GSR, Windows kit, full workspace tests, m9aud full tests.
- 2026-12-08 (gaming, post-reboot): m9aud resumed via `duo codex m9aud --retry` (task-mxeyqpq5-qbgb1d, WIP kept; brief tells it to CONTINUE, light -j2 tests). Claude: shell+dashboard Slint port committed on m8core-claude b7c06ee (not merged; lint-only via slint-build, NOT run/visual-checked; new @tr strings lack .po entries; player.rs mpv margins changed for the new shell: unverified). PENDING after gaming: visual check, merge m8core-claude + m9aud into dev, cargo check -p shadowless-app.
- 2026-12-08 (gaming, session 2): m9aud Codex job FAILED at 11m46s (attempt 2, WIP intact in m9aud-codex, uncommitted, 25 files, CORE_AUDIO_ROUTING.md exists). Claude ran `cargo test -p shadowless-core-proto -j2`: lib 59 ok, 10 ok, ONE failure `tests/lifecycle.rs core_serve_gsr_persists_tokens_and_broadcasts_saved_clips` (fake GSR gets no `-a`: new audio-catalog probing via the fake `--info` drops `app:Firefox`; `-ac/-ab` flags are now emitted, I added them to the fake's ignore list in lifecycle.rs but the root cause is the fixture catalog). NOT committed, NOT merged. Next: small bounded Codex task (fixture lists Firefox in its audio catalog) or fix by hand, then `duo commit m9aud`, then wire dashboard audio chips to the API.
- UI port: m8core-claude ffda4e6 + follow-up (see docs/migration/UI_PARITY.md "Port state by component": Written/Lint/Connected/Validated kept apart). Rust (staging.rs, language.rs, main.rs) NOT compiled. After gaming: `cargo check -p shadowless-app`, `cargo test -p shadowless-app`, headless visual pass, then merge.
- m9aud lifecycle failure detail: with the fake recorder, `gsr_command` is built with `-ac opus -ab 0` but NO `-a` (per-app track dropped) and the new audio probes (`--list-audio-devices`, `--list-application-audio`) are never called, so the Tracks plan is resolved against capabilities that say no per-app audio. Edited in m9aud-codex (uncommitted): fake script now ignores `-ac/-ab` and answers the two list probes; still failing. Hand to Codex as ONE bounded task (`crates/core/src/serve_unix.rs` `with_audio_discovery` + `gsr-adapter/src/backend.rs resolve_audio`: static `Capabilities.per_app_audio` vs the probe). Codex quota ~15%: do not loop.

## 2026-12-08 GAMING session 3: m9aud root cause + INTEGRATION ROUND (run only after the owner says gaming is over)
- m9aud lifecycle failure = NOT a Core regression. Evidence: `core/src/audio_devices.rs supports_app_audio` now reads `--info` for the line `supports_app_audio|yes`; real gpu-screen-recorder 6.2.1 prints exactly that line (checked with `gpu-screen-recorder --info` on this PC, info query only), and `linux/third_party/gpu-screen-recorder/src/cli/commands.c:41` is the source. Before, Core assumed `per_app_audio: true` statically; now `GsrBackend::resolve_audio` downgrades Application tracks when the recorder says no (PipeWire absent), which is the intended `PipeWireApplicationAudioUnavailable` fallback. The test's fake recorder exited 1 on `--info`, so the app track was (correctly) dropped and the fake then failed on its own `: "${audio:?}"`. `-ac opus -ab 0` are the recorder's own defaults (args_parser.c), harmless. Fix (test fixture only, assertions untouched: still requires `-a "name:Track 1|app:Firefox"`): `crates/core/tests/lifecycle.rs` fake answers `--info` with `supports_app_audio|yes` and ignores `-ac/-ab`. Result: `cargo test --offline -j2 -p shadowless-core-proto` all ok (59+10+5+1) and `cargo check --target x86_64-pc-windows-msvc -p shadowless-core-proto` ok. Open design note: a recorder older than `--info`/`supports_app_audio` now loses app tracks silently apart from the fallback event: decide if that is acceptable. m9aud still UNCOMMITTED in `m9aud-codex` (26 files; snapshots `dev-artifacts/shadowless/m9aud-wip/*20261208b*`); no Codex relaunch (quota ~15%).
- Superseded by the line above: the earlier "hand to Codex" note about the fake `--list-*` probes.
- UI port branch `m8core-claude` aadf875 + 935878a (docs). State per component in `docs/migration/UI_PARITY.md`; editor contracts in `docs/migration/UI_EDITOR_INVENTORY.md`.
- INTEGRATION ROUND (in this order):
  1. m9aud: review diff (`duo result m9aud`), `duo commit m9aud codex`, run the 3 commands above again, record in UI_PARITY U6.
  2. `cargo check -p shadowless-app` then `cargo test -p shadowless-app` (m8core-claude): first Rust compile of `staging.rs`, `language.rs`, `main.rs` edits, `player.rs` margins; expect small type errors, fix them.
  3. Fix integration errors; run `slint` selftest (`--selftest`).
  4. Merge validated worktrees into dev/0.4.0-unified (m9aud-codex, m8core-claude); keep merge commits per DUO rules.
  5. Visual validation in headless sway (agent-gui): shell 80/52, dashboard, settings (Cancel/Done incl. a rejected value), language switch + each language's strings, About/popups, overlays page empty state.
  6. mpv/player: video margins (124 top, 242 bottom), transport, prev/next/speed are NOT wired; audio multitrack playback; then wire dashboard audio chips to the m9aud API.
  7. Rebuild the bundle (`mpv` feature) only after 2-6 pass.
  8. Physical tests (`physical-round.sh prepare`, owner present), real GSR with app tracks, Windows kit.
  9. `push-ci.sh` (ci/0.4.0-unified only), watch CI, sanitised mirror.
- Known gaps to fix in that round: `check-updates`, `open-overlays` scene API, staged queue stall if `send_command` fails, custom HEX accent, `Esc` key in shell, translation of 6 non-WPF strings, original shake/enter animations, editor (see inventory) .

## SOLO mode (Codex quota exhausted, 2026-12-08)
Owner authorised local merges into dev/0.4.0-unified after my own review + tests, no Codex cross-review, until quota recharges. No new Codex jobs, no usage polling. Worktrees kept.
Cross-review owed (run `duo review` when Codex is back):
- m9aud-codex 80b25e9 (merged): multitrack audio + tri-state per-app support (Codex WIP, tri-state/toast/tests by Claude).
- m8core-claude b7c06ee..b086cfb (merged, SOLO): Slint UI port, staging, player prev/next/speed. Not visually compared with WPF/Qt side by side; video output unobserved.

## Dev bundle + physical round prepared (2026-12-08, SOLO)
- Bundle rebuilt from dev/0.4.0-unified 2016ee9 (mpv feature, overlay) and installed at `~/.local/share/shadowless-dev-bundle-0.4.0-dev`; `sha256sum -c SHA256SUMS` OK (app 8b8effe0…, core b6bb6fb7…, overlay 78091ab2…). Dev data/clips/cfg/logs untouched (`~/.local/share/shadowless-dev-test`). Stable not touched, no dev process was running.
- Checklist: `docs/migration/PHYSICAL_TEST_ROUND.md` (`physical-round.sh prepare`, `measure.sh` for RSS/CPU/VRAM). NOT run: needs the owner.
- New: Settings → Application audio shows effective status (Recording / Trying to record / Not recorded), from Core's effective audio, never from saved settings. Cross-review owed: commits after c12e44c on dev/0.4.0-unified.
- Real Slint captures: `~/.local/share/dev-artifacts/shadowless/slint-captures-20261208/` (first-frame only; no video, no interaction). Legacy indicator comparison: `docs/design/legacy-indicators-comparison.html`.
- Next: editor (Core contracts independent of the player first: video info in probe, overwrite, export+merge-audio, waveform), after the owner's results.

## Editor backend (SOLO, 2026-12-08, commits 4 after 2016ee9; cross-review owed)
Done + tested: media `export` (settings, mixdown, safe overwrite), `ClipInfo::video()`, `waveform`; Core `trim ... [merge] [overwrite] [vcodec= acodec= height= kbps=]`, `waveform`; client `export`/`waveform`. See `docs/migration/CORE_EDITOR_API.md`. Installed bundle and UI untouched during the physical round (bundle predates these commits).
Todo: clip metadata columns (game/mode), page-reported video margins, Timeline component, output-settings popup + overwrite dialog wiring, waveform rows, sidebar.
`duo gc --days 0 --yes` removed target/ of merged, clean, idle worktrees (m6edit-claude, m7win-*, m8core-*); m9aud-codex target kept (not listed by gc).

## 2026-12-08 DUO resumed (Codex back): indicator + markers/chapters + editor port
- Branch `duo/indi-claude` (from dev f1c5f86, NOT merged): c638595 overlay indicator = WPF 0.3.1 port (ring = Instant Replay, centre = Recording, paused bars, saved/error bare glyph, marker diamond; handles overlay event `marker-added`); design `docs/design/recording-markers-design.html`; d42dcc8+ editor `ui/editor/timeline.slint`, `marker-list.slint`, `src/editor_markers.rs` (working copy, keyboard map Space/←→/M/[ ]/Esc). State: WRITTEN + COMPILED (+14 app unit tests pass); NOT visually validated, NOT connected to Core/player (toggle-play, seek, marker persistence), no waveform rows / export popup / overwrite dialog wiring yet.
- Codex job `markers` (worktree markers-codex, task-mxf4svd5-zaqenh): backend markers (journal, events, `clip_while_recording` policy, marker shortcut Ctrl+Shift+F9, docs CORE_RECORDING_REPLAY.md). OWNER CLARIFICATION: markers must be embedded as container CHAPTERS (MKV/MP4/MOV; DaVinci Resolve reads MKV chapters as media markers since 18.5), sidecar demoted to crash journal. Follow-up brief `~/.cache/agent-scratch/briefs/chapters.md` (embed_chapters stream-copy, atomic, free-space check, crash recovery, trim/merge rebasing, ffprobe tests, demo MKV/MP4 for the owner) is NOT yet launched: run `duo codex markers ~/.cache/agent-scratch/briefs/chapters.md --allow-write` ONLY after the first job finishes (duo does not block concurrent launches in one worktree: I cancelled an accidental double launch).
- Compatibility claims: none validated. Resolve import must be checked by the owner with the demo files.

## 2026-12-08 owner clarifications (markers = Recording only; safe replace + recovery store)
- Markers belong ONLY to full Recordings: Instant Replay clips never get markers/chapters; marker hotkey refused when no recording, replay-only, or recording paused; clip+marker saves the clip normally and puts the marker in the recording. Editor shows existing chapters (also imported) for recordings and re-bases them on export. Embedded chapters (MKV/MP4/MOV) = external compatibility, DaVinci Resolve first (owner will test demo files).
- Replace original: temp -> verify -> original moved to a Shadowless recovery store -> atomic replace; retention session|boot|24h(default)|3d|7d|manual; restore/save copy/delete/usage/empty(confirm); never deletes non-expired versions for space; InsufficientSpace pre-flight.
- DUO state: worktree `markers-codex` merged into my branch up to 995ae79 (markers backend, tests: core-proto 65+ pass, discord test skipped by sandbox). RUNNING: `markers` job 2 (chapters embed + pause/replay-only refusal rules, brief `~/.cache/agent-scratch/briefs/chapters.md`, task-mxf5cme9-qlsusr) and `recstore` job (worktree recstore-codex, new modules, task-mxf5co80-y8uffq). Two jobs run in SEPARATE worktrees on purpose.
- DUO guard fixed (~/.claude/scripts/duo): `--queue` no longer bypasses the one-job-per-worktree check; flock launch lock (kernel-released, no abandoned locks); STALE jobs do not block; selftest 27/27; also `duo codex <file>` no longer exits 1 after a successful launch.
- CI: mirror 1054765 Unified CI + Build both GREEN (runs 48148740266 / 48148740218).
- Cross-review owed (Codex): SOLO-mode merges, priority audio multitrack, export/overwrite, Rust/Slint integration, state/persistence. Not launched yet (two Codex jobs running; keep the quota). Branch `duo/indi-claude` (in worktree unified!) must be merged into dev/0.4.0-unified after review; the unified worktree currently sits on duo/indi-claude.
- Bundle ~/.local/share/shadowless-dev-bundle-0.4.0-dev untouched; no privileged changes.

## 2026-12-08 later: editor connected (Claude), Codex jobs still running
- Editor against REAL Core (current build) + synthetic 3-audio-track clip in an isolated dir, headless sway: probe -> video info, 8 thumbs, 3 real waveform rows, markers read through Core `markers` (sidecar), timeline + marker diamonds, playhead follows real mpv playback (time-pos), Save dialog (new/replace/space warning) and Recovery panel as FIXTURE layouts (synthetic data, not Core), output settings -> `Client::export`; export through the real UI callback verified with ffprobe (H.264, 3 audio -> 1 merged, 7.04 s for 2-9 s). NOT observed: video pixels in the preview strip (headless compositor), mouse/keyboard input into Slint (agent-gui limitation), replace/recovery against Core, Windows. Captures: `~/.local/share/dev-artifacts/shadowless/captures-20261208-duo/` (editor-real*.png real; *-fixture.png synthetic data; indicator-real-overlay-sequence.png = real overlay in sway, dark bg only).
- Found+fixed by capture: dialog scrims were transparent (`#99000000` is ARGB, Slint wants `#00000099`).
- Debug aids in app: `SHADOWLESS_DEBUG_PAGE=editor|editor-save|editor-space|editor-recovery|editor-export:<clip>` (fixtures/auto-export; development only).
- Pending Codex: task-mxf5cme9 (chapters + marker pause/replay rules, worktree markers-codex) and task-mxf5co80 (recstore). NOT reviewed/merged yet. After they finish: review diffs (marker rules, chapters stream-copy, recovery crash points, symlinks), integration tests chapters x export x recovery, merge into duo/indi-claude, then merge to dev/0.4.0-unified and put the `unified` worktree back on dev/0.4.0-unified (it currently sits on duo/indi-claude, HEAD ahead of dev), full workspace tests, push-ci.sh + poll CI. Demo MKV/MP4 for Resolve come from the chapters job (`~/.local/share/dev-artifacts/shadowless/chapters-demo/`).
- Design file for review: `~/.local/share/duo-worktrees/windows-a270f9/unified/docs/design/recording-markers-design.html`.

## 2026-12-08 DUO round: integration + review feedback
- Merged duo/markers-codex and duo/recstore-codex into duo/indi-claude (conflicts resolved, both semantics kept). New integration tests: `crates/media/tests/chapters_recovery.rs` (replace keeps original chapters/3 audio tracks in store, edited gets rebased chapters, restore recovers, two replacements, failed replace loses nothing, Instant Replay clip gets no chapters). Workspace tests green.
- Owner feedback applied: ring now ONE Path with real WPF 7:3 dash pattern (verified in real overlay under headless sway, dark bg only); themed controls (accent checkbox/switch/combo/buttons) in editor + marker list; markers panel hidden for plain Replay clips without chapters; "Save as new" disabled when even a new file does not fit (space-warning capture is a synthetic fixture).
- (input investigation superseded: real input injection now works, see below)
- (superseded by the 'DUO round 2' section below)
- Future redesign ideas (NOT implemented, owner list): side gallery, larger central preview, collapsible side marker panel, bottom timeline with multitrack waveform, main controls without vertical scroll, thumbnails+duration in recovery history, resizable panels.

## 2026-12-08 DUO round 2 (branch duo/indi-claude, unified worktree)
### Implemented
- Core: `Restore` refuses while a live `<file>.markers.json` journal exists (embedded chapters = source of truth; journal = only an active/unfinalized recording; Overwrite already refused it). Codex recfix (925f7f8): fd-relative locked store I/O, pending transactions with missing parent don't block the store, cross-device copy verified before indexing.
- UI wired to Core: Replace original (`client.replace`), recovery panel list/restore/save copy/delete/empty/refresh with real size, expiry (rounded up) and usage; `recovery-changed` event refresh; InsufficientSpace event opens the dialog (needed/free; "Save as new" disabled when about needed/2 does not fit - this is an ESTIMATE, Core has no separate new-file pre-flight).
- Editor: timeline zoom (x1-64, ctrl+wheel, +/-/Fit, follows playhead, wheel pans), start/end/duration/playhead readout, play/speed(0.25-2x)/volume/mute controls, keys Up/Down speed, +/- volume, seek coalescing (<=1 per 40 ms). Themed controls (accent). Markers panel only for Recording_* or files with chapters. Fixed: dialogs' invisible full-window TouchArea swallowed ALL clicks (scrim.opacity bug in ConfirmDialog/SaveDialog).
- Indicator: ring is one Path with WPF 7:3 dashes (rotating) / six dashes while saving.
- Tool `tools/dev/vinput` (+ `ui-session.sh`): virtual pointer (zwlr_virtual_pointer) + wtype keyboard in a PRIVATE headless sway; never the real session. Keyboard needs a sacrificial first key (virtual keyboard only lives during the wtype call).
### Verified by automated tests
- Workspace tests green; app 14 tests; `crates/media/tests/chapters_recovery.rs` (replace keeps original chapters+3 audio tracks in store, rebased chapters on result, restore, repeated replace, failed replace loses nothing, Replay clip gets no chapters); core `journal_tests` (restore refused over journal). Windows: `cargo check --tests` for media/client/core-proto on x86_64-pc-windows-msvc (type-check only; no Windows runtime run).
### Verified with REAL UI interactions (private sway, real Core, synthetic clips in scratch dirs)
- Click-to-seek, Add at playhead (marker 4 appeared), start-handle drag (trim start), zoom +, volume slider click, Space (pause), Up Up (1.5x), Left (-5 s), scroll, settings gear; Save changes -> Replace original (original kept in store byte-identical, edited file replaced), recovery panel (1 version, 1.5 MB, expires), Save a copy (byte-identical copy `X (recovered).mp4`), Restore (original byte-identical back, edited version kept in store). Captures in `~/.local/share/dev-artifacts/shadowless/captures-20261208-duo/real-input/`.
- Indicator in the real overlay (headless sway) over black, white, yellow and busy plasma backgrounds: legible, rotation/saving/states per sheet `indicator-real-overlay-white-yellow-busy-backgrounds.png`. NOT compared pixel-wise with WPF (no Windows runtime); geometry follows WPF 0.3.1 source.
- 1 h light fixture (160x90, 2 audio tracks): probe 0.07 s, 8 thumbs 0.47 s, waveform 0.85 s (ffmpeg, same commands as Core); app RSS ~456 MB idle vs ~450 MB with a 12 s clip, flat after 8 full-width drags and x4.8 zoom (debug build with libmpv - only a trend, not a release benchmark; no before/after of the coalescing).
### Needs physical / external testing (NOT done)
- DaVinci Resolve import of `~/.local/share/dev-artifacts/shadowless/chapters-demo/` (README lists expected titles/times). ffprobe verified names/times/streams only. Public reports conflict for MP4 and show nothing for MKV (Resolve Cut tab may not show embedded chapters) -> real test mandatory; fallback = marker export formats.
- Video pixels in the preview/transport with a real GPU/Hyprland, real GSR recording with markers, Windows runtime, insufficient-space dialog with a really full disk (only fixture + event parsing), interrupted-operation/app-restart of the UI (media-level tests exist), installed dev bundle update (NOT done: bundle untouched), fullscreen and prev/next clip inside the editor (not implemented), zoomed-thumbnail detail (thumbs stay 8 stretched), sidebar filters/game+mode columns (not implemented), export progress/cancel only verified at Core level.
### Review ledger (merged before cross-review)
- Codex reviewed: recovery store (findings fixed). Merged WITHOUT Codex review: markers/chapters Rust merge resolution, editor UI wiring, harness tool, seek coalescing. Candidates when quota allows: `crates/core/src/ipc/markers.rs`, `crates/media/src/chapters.rs`, `apps/shadowless-app/src/{main,worker,recovery_ui}.rs`.
### Deferred redesign (not started): side gallery, larger centre preview, collapsible side markers panel, bottom timeline + multitrack waveform, controls without vertical scroll, recovery thumbnails+duration, resizable panels.

## 2026-12-08 DUO round 3 (dev/0.4.0-unified)
- **History rewrite (owner-approved, unpublished only):** 191 MB `tools/dev/vinput/target` removed from local commits; backup ref `backup/pre-vinput-clean-20261208` (old tip fe76c89 → new tip e982e87, tree 838bfd7 identical; keep until the round is accepted, ~186 MB). Mirror/published branches untouched.
- **Core space pre-flight:** `space <name>` → `new=/replace=/free=` (bound = source+5 %; Replace also keeps the original); non-overwrite Trim refuses with `insufficient-space`; Save dialog shows it. Real-UI proof in a private tmpfs namespace (`unshare -rm`, 24 MB/14 MB): `captures-20261208-duo/real-input/space-preflight-*`.
- **Interruption:** Core killed / app killed mid-Replace through the real UI, then restart on the same bounded store: original is always either in place or in the recovery store, orphan `.tmp` removed, index consistent.
- **Journals:** live → refused; stale → finalized; unreadable/empty → renamed `.markers.json.abandoned-<unix>` (never blocks Replace/Restore).
- **Review ledger (Codex read-only, e982e87):** rvchap fixed: filing collision (journal never beside a foreign clip), empty/torn journal, v1 journal append migrates, CSV formula labels, stream-copy chapter origin (measured, input `-t`; test `fast_trim_from_a_non_keyframe…`). rvui fixed: busy state on request-connection failure, recovery history on connect + all pages, timeline clamp. Not applicable (already superseded by the pre-flight): space halving / save-new disabled. Open: waveform generation blocks the worker loop (perf item), audio on editor exit (mpv `stop` already on leave). rvvinput: running.
- Commits after e982e87: d409b46 (pre-flight), ff41901 (chapter/journal fixes), ffee50e (app fixes).

### Round 3 later: editor features, perf, harness review
- **Editor (real-input verified in private sway):** previous/next clip (‹ ›, PageUp/PageDown), fullscreen (button, `F`, Esc exits; title bar disappears), library name filter + mode filter/column (game column NOT done: Core library is flat, game folders are not listed), zoom-aware detail thumbnails (≈11 distinct tiles at ×2.4 instead of 8 stretched; debounced 180 ms, latest request wins, 100 ms-quantised for Core cache reuse; Core cache is capped by `prune_cache(…, 400)`), wheel scroll reliable (vinput sends source+discrete notches).
- **Memory (debug build, llvmpipe, headless sway; NOT comparable to a release/GPU run):** library page 205 MB RSS (154 MB file-backed libs, 43 MB anon); editor with one clip 443 MB (264 file-backed, 100 MB shmem, 79 MB anon) → the ~450 MB is mostly shared mapped libraries + video surface, private heap ≈ 80 MB. Core 10–11 MB. Clip switching: 446 → 455 MB after the first switches, then flat (3 samples). Not measured: release build, real GPU, seek latency, long multi-track fixture (1h fixture exists, see scratch), thumbnails/waveform CPU.
- **vinput review (Codex, ffee50e):** fixed inherited WAYLAND_SOCKET/DISPLAY, per-dir flock, cleanup trap, blank lines, exit codes, scroll bound, XDG cache/config/data isolation (before this, thumbnails of harness runs landed in the real `~/.cache/shadowless-dev/thumbs`: ≤400 files, harmless, not user data). Not done: resident pointer client between `vin` calls.
- **CI:** 62b7634 green (Linux+Win2022+Win2025+secrets); 3348261 (final round-3 state) pending at time of writing.
### Physical validation checklist (owner)
1. Real GPU video: open a real clip in the editor, play/seek/zoom; note latency and tearing. 2. GSR recording with markers: press the marker key, stop, open the Recording clip, markers present, chapters embedded. 3. Indicator: bright/dark/busy backgrounds, rotation/saving animation. 4. Replace/Restore with a real recording: Replace, check "Previous versions", Restore, verify bytes/playback. 5. DaVinci Resolve: import `dev-artifacts/shadowless/chapters-demo` — chapters visible? (never tested here). 6. Editor responsiveness on a long (30+ min) multi-track recording. 7. Low-space behaviour only on a small test partition, never the real disk.

## 2026-12-08 round 4 (stabilization gate)
- **CI/bundle:** CI 3348261 green (Linux, Win2022, Win2025, secrets). Mirror sources (crates/, apps/shadowless-app/{src,ui}, Cargo.lock) diff-identical to local 968cc5d; bundle built from 48c3035 (docs-only delta). Installed to `~/.local/share/shadowless-dev-bundle-0.4.0-dev` (SHA256SUMS verified, `BUILT_FROM.txt`); previous bundle kept at `…-0.4.0-dev-rollback`. User data lives outside the bundle (untouched). Backup ref for the history rewrite deleted after file-list/tree check; no gc run. **This round's changes are NOT in the installed bundle yet.**
- **Waveform/pictures off the worker loop:** before: opening the 1 h 2-audio-track fixture blocked the worker 2641/2741 ms (debug build, `SHADOWLESS_TRACE_WORKER=1`); after: 61/81 ms/62 ms. Jobs run in spawned threads (process-wide 2 slots), results tagged with one request id per editor open (Probed/pictures/waveforms/markers/detail all rejected when stale), probe retried through the current session sender, teardown obsoletes jobs. Codex review (2 rounds) findings fixed. NOT covered by automated tests (UI-thread logic; verified by real-UI runs + review) — gap.
- **Audio after leaving the editor: CONFIRMED and fixed.** Reproduced with `SHADOWLESS_TRACE_PLAYER=1`: after Back from the editor during playback mpv kept playing (`page=library paused=false time-pos` advancing to EOF; app CPU 1 tick/s vs 0.2 idle). Cause: only the player page called `leave-player`; editor Back/Esc/header close never did. Fix: the player tick stops and releases mpv whenever the page is neither editor nor player. After fix: `file="" `, CPU idle. Scenarios run: Back during playback (before+after), header close ~0.2 s after open (after), clip switch via ›. NOT exercised: pending seek at exit, rapid open/close loops (UI geometry shifted under scripted clicks).
- **Game-aware library (Codex gamelib, merged 39266b3 + fixes):** `library-games` (compact row `bytes:mtime:path:mode`; game = first path component; legacy `library` unchanged, client falls back), clips opened by relative name (`Game/clip.mp4`) for probe/thumb/trim/Replace/Restore/markers; filing keeps journals, never files over paths reserved by recovery history (case-insensitive); UI: game column, game filter (All / each / Unknown), mode filter. Game detection unchanged (no new heuristics); mode from the `Recording_`/`Replay_` prefixes. Real-UI verified with synthetic `Game_A/`, `Game_B/` folders (list, filter, open+play folder clip). Review: Codex found 2 mediums (frame size of a doubled row, case-insensitive reservations) — fixed.
- **Release baseline (release build, headless sway, SOFTWARE rendering/llvmpipe — NOT real GPU):** library page 189 MB RSS (135 file-backed, 41 anon; debug was 205); editor with one clip 414 MB (237 file-backed, 100 shmem, 77 anon; debug 443); Core 5–6 MB (debug 10–11). Clip-switch clicks: 420 → 440 MB, anon 83 → 106 MB over the first switches, then flat at 8 and 12 (so a one-off ~22 MB step, not a per-switch leak; switch count that actually landed is unverified). Open of the 1 h/2-track clip: worker blocked 60 ms (release; debug 62–81 ms; before the change 2.6–2.7 s). Thumbnail cache after repeated runs stays bounded by Core's 400-file prune. NOT measured: seek latency, waveform/thumbnail CPU cost in isolation, CPU/GPU load while playing on a real GPU, memory over a long session.
- **Pending:** CI for f346924 (final round-4 code); then rebuild the bundle from the matching commit, keep `…-rollback`, install, verify checksums. Physical/external testing (checklist above) stays pending; Windows runtime and Resolve import untested.

## 2026-12-08 round 5 (Claude only, Codex quota exhausted) — BASELINE FREEZE
### Commits / CI / bundle
- Local `dev/0.4.0-unified` code revision **e8c2ab7** (441a22e media_jobs + tests, e8c2ab7 player/filing fixes; HANDOFF commit follows, docs only). Sanitized mirror `ci/0.4.0-unified` **c537a8e**; crates/, apps/shadowless-app/{src,ui}, Cargo.toml/Cargo.lock diff-identical to local (mirror hash differs by design). Earlier: f346924 green.
- **CI c537a8e: all green** (runs 48204935071 + 48204935095): Linux shared crates, Windows 2022, Windows 2025, Windows x64 build, C# engine host, secrets scan. Windows jobs are build/test only — no Windows runtime UI run.
- **Installed bundle** `~/.local/share/shadowless-dev-bundle-0.4.0-dev` built from e8c2ab7 (`BUILT_FROM.txt`, SHA256SUMS verified, installed after CI passed). **Rollback** `~/.local/share/shadowless-dev-bundle-0.4.0-dev-rollback` = previous install (48c3035, known working). User data (clips, `~/.config/shadowless-dev`, recovery store) lives outside the bundles, untouched. Installed binaries launched in the private headless sway (library page with game/mode columns rendered, core+app clean exit). Hyprland session never touched.
### Automated results
- `cargo test --workspace` green (core-proto 75+10, media 5+10+9+..., client, etc.); app `--features mpv` 24 tests incl. **10 deterministic `media_jobs` tests** (fake source, no sleeps): stale results after clip switch, results after leaving editor, request-id page/acceptance, reopening same clip, rapid switching costs ≤1 item per obsolete job, obsolete job makes zero Core calls, mid-job switch stops the expensive work (not just the results), 2-slot bound incl. waiting jobs giving up and panic releasing the slot, per-kind failure degradation, teardown obsoletes jobs, detail-thumbnail jobs.
- `cargo clippy --workspace --all-targets`: 0 errors, only style warnings (pre-existing style; not fixed to keep the diff small). `cargo fmt --check` NOT enforced by the project (no rustfmt.toml, not in CI; code is dense-formatted) — not applied. `cargo check --target x86_64-pc-windows-msvc` for core-proto/client/media OK.
### Real-UI lifecycle validation (private sway, real Core, debug build, `SHADOWLESS_TRACE_PLAYER=1`)
- 3 runs × 8 rapid editor open/close cycles: `bad 0` (no sample with a non-editor/player page and a loaded file). Seek+immediate leave, 4 cycles: `bad 0`. Earlier: Back during playback, header close ~0.2 s after open, clip switch via ›.
- Bug found by the loop and fixed (e8c2ab7): a load queued before leaving was applied by the render notifier on a non-player page (clip loaded and playing on the dashboard). Fix: pending load cleared by the tick guard and never consumed off the player/editor pages.
- Not exercised: Esc from the editor via wtype (keyboard focus did not reach the editor in the harness; Back and header X were), pending-load-leave with a slow/huge file (timing-dependent), real GPU/Hyprland.
### Own review (Claude self-review, NOT independent/external)
- Core: removed the `filing_blockers` counter (could drift on rejected/queued commands; underflow risk) → `Workers::editing()` derived from live trim/recovery jobs. Filing path checked for orphan journals, recovery-reserved names (case-insensitive), symlinks, Windows reserved device names.
- App: single request id per editor open, retry via current sender, teardown obsoletes jobs, shared 2-slot bound, stale results rejected on page+id.
- **Uncertainties:** `Session::drop` teardown has no automated test; a waveform/thumbnail ffmpeg item already running cannot be killed mid-item (bounded by slots, not interrupted); player/pending logic lives in UI-thread code covered by harness runs only, not unit tests; game column derives from the first folder component only; Windows runtime and DaVinci import unverified; `duo/winfolders-codex` (unmerged Windows game-folder proposal) needs a product decision.
### Release baseline (software rendering/llvmpipe, NOT real GPU) — see round 4 numbers: library 189 MB, editor 414 MB, Core 5–6 MB, one-off ~22 MB step on first clip switches then flat, 1 h/2-track open blocks worker 60 ms (was 2.6–2.7 s).
### Physical test session (owner)
- Launch: `~/.local/share/shadowless-dev-bundle-0.4.0-dev/shadowless-dev.sh ui` (or the desktop launcher). Real recorder: `…/shadowless-dev.sh up --gsr` first (owner-authorised; refuses next to stable recorder), then `ui`. Stop: `…/shadowless-dev.sh down`.
- Checklist: (1) real GPU video in editor: play/seek/zoom/fullscreen/‹ ›, note latency/tearing; (2) GSR recording with marker key → open Recording clip → markers + chapters; (3) multi-track playback + waveform on a long (30+ min) recording, editor responsiveness; (4) Replace → "Previous versions" → Restore, byte/playback check; (5) recording indicator on bright/dark/busy backgrounds; (6) leave the editor while playing (Back, X, Esc) → audio must stop; (7) game/mode filters with real game folders; (8) DaVinci Resolve import of `~/.local/share/dev-artifacts/shadowless/chapters-demo` (README lists expected titles); (9) low space only on a small test partition.
- Logs/diagnostics: app/Core stderr when launched from a terminal; `SHADOWLESS_TRACE_WORKER=1` (per-command worker timings) and `SHADOWLESS_TRACE_PLAYER=1` (1 Hz player state) env vars on the launch command; data `~/.local/share/shadowless-dev`, config `~/.config/shadowless-dev`, runtime `$XDG_RUNTIME_DIR/shadowless-dev`.
- Rollback: `cd ~/.local/share && shadowless-dev-bundle-0.4.0-dev/shadowless-dev.sh down; mv shadowless-dev-bundle-0.4.0-dev shadowless-dev-bundle-bad && mv shadowless-dev-bundle-0.4.0-dev-rollback shadowless-dev-bundle-0.4.0-dev` (the launcher path stays valid). User data is not in the bundle.
### Redesign ideas preserved above (side gallery, larger preview, collapsible markers panel, bottom multitrack timeline, resizable panels). Not started.

## 2026-12-08 post-freeze: Codex review (Sol/high, read-only, 48c3035..7602c6b) + redesign plan
- Full text: `~/.local/share/dev-artifacts/shadowless/reviews/codex-review-48c3035..7602c6b.md`. Verdict: no critical/high. Claude verified each item against the source (see below). Scope 4 (derived `editing()` vs filing) and ffmpeg lifecycle (`process::run` with cancel token + 20 s/60 s timeouts) clean.
- **Confirmed, medium (backlog; none blocks the baseline):** (M1) Core has ONE global slot per media kind (`Workers` lives in the Core state, shared by all connections) while the app runs 2 job slots: an obsolete job's in-flight thumbnail, or a zoom detail job during overview generation, makes the next thumbnail RPC fail "already being generated" and `run_clip_job` stops its strip (blank tiles; waveform/markers errors are skipped without retry). Fix: bounded retry-on-busy while the job is current (+ deterministic tests with a busy-returning Fake). Matters for the future gallery thumbnails. (M2) worker clip generation is not invalidated when leaving the editor/new selection before probe: a started job keeps generating (bounded by slots/ffmpeg timeouts) and the UI drops the result. (M3) detail-thumbnail debounce uses the viewport of the old clip with the new clip's name/generation if clips change inside the 180 ms window. (M4) `Session::drop` only flips counters: a detached job holds its connection/slot until its current RPC returns. (M5) Windows legacy `library` frame can exceed Core's frame limit for ~224-CJK-char folder + file names (needs a path far beyond MAX_PATH; practically unreachable without long-path mode).
- **Confirmed, low:** trailing 40 ms editor seek timer can fire after leaving/switching (no-op without a loaded file; harmless unless a new clip is already loaded); game filter index selects a different game when a new game sorts ahead after refresh (select by identity).
- **Theoretical/optional:** Windows short-name aliases vs recovery reservations; drive-qualified forward-slash name at the playback boundary (Core listing already rejects it); extra deterministic tests (live request during Session drop, stale waiter whose slot opens, overview/detail contention).
- Redesign plan: `docs/design/EDITOR_REDESIGN_PLAN.md` (planning only, phases/ownership/criteria). Not implemented. No CI push for these docs.

## 2026-12-08 editor redesign: checkpoint 1 (local only, NOT pushed, NOT in the installed bundle)
- Commits on dev/0.4.0-unified: 346df0f (phase 0), f636194 (merge of Codex M1), b8e8854 (layout skeleton). Plan + contracts: `docs/design/EDITOR_REDESIGN_PLAN.md` (section 10). Installed bundle remains e8c2ab7; rollback 48c3035.
- Phase 0: page-reported video rectangle (`video_geometry.rs`, 5 unit tests; libmpv margins from the LOGICAL window size), M3 (debounced detail request keeps clip identity+generation, rechecked at fire time), game filter selected by identity (2 tests), `VIN_SIZE` for the harness (output size must equal sway.conf), player trace now prints mpv `osd-dimensions` margins (geometry check without video pixels).
- M1 by Codex (`duo/mediafix-codex` 88324de, merged, Claude-reviewed): `is_busy`, bounded retry-on-busy (5 attempts, 40/80/160/320 ms, injected wait), process-wide `ThumbGate` with Editor/Gallery priorities (gallery pending <= 12, newest wins), 8 new deterministic tests. Note: `is_busy` matches Core's exact error texts (coupling; a Core text change silently disables retry).
- Skeleton: new `ui/editor/{gallery,lanes,transport}.slint`; editor page = toolbar / video hole / transport / right markers panel / bottom dock (strip + lanes on ONE time axis held by the page: `view-zoom`, `view-start`); gallery and markers panel collapsible (G / P keys instant, buttons animate 180 ms ease-out); Precise cut moved into the Output settings overlay; lanes show whole rows with internal scroll (rows = max(2, floor(0.16 x page height / 28))); marker panel opens by default only from 1100 px; fixed pre-existing bug: Recordings inside game folders had no markers panel. Timeline slimmed 92 -> 78 px.
- Measured (private sway, debug build; mpv `osd-dimensions`; software GL shows NO video pixels in headless, so sizes are mpv-reported, not seen): video hole height share of the page area at 1000x608 / 1100x700 / 1920x1080 / 2560x1080 = 51 % / 54 % / 73 % / 73 %; width share (panels default) 100 % / 73 % / 73 % / 80 % (1000 px has the markers panel closed by default; opened by the user it is 70 %). Both targets (50 % height, 60 % width) met at all four sizes with 3 audio tracks; at 1000x608 the third lane needs internal scroll. Lifecycle loops (open/close, header X, Back, gallery switch + leave): bad 0. App tests 40, media_jobs 18.
- Captures: `~/.local/share/dev-artifacts/shadowless/captures-20261208-editor-checkpoint1/`.
- Gated: Codex `recprev` (recovery previews) blocked by the usage saver (36 %, selective); worktree + manifest ready (`duo codex recprev --task rp --allow-write` after owner OK for `--critical` or quota > 50 %). Gallery thumbnails/durations (gallery_thumbs.rs) not started.
- Known limits at this checkpoint: gallery rows have no thumbnails yet; waveform lanes stretch the whole-clip image at zoom; no resize handles; fullscreen = window fullscreen only (no auto-hide bar); header (80 px) unchanged; real keyboard shortcuts untested in the harness (focus), mouse paths tested.

## 2026-12-08 editor redesign: checkpoint 2 (local only, NOT pushed, NOT in the installed bundle)
Commits on dev/0.4.0-unified: 791cd2d gallery thumbnails+durations · 0a0bfc8 recovery preview (Core+client+app) · 089fa5c UI (resizable panels, fullscreen bar, compact chrome, transport, markers, timeline). Captures: ~/.local/share/dev-artifacts/shadowless/captures-20261208-editor-checkpoint2/.
- Gallery: `media_jobs::run_gallery_job` (duration + picture at 10 %), ONE app slot, `Priority::Gallery` through the shared gate (Editor wins), ≤12 names/request, newest request wins (`gallery_generation`), debounce 120 ms, cancelled when the page leaves the editor; cache by name+size+mtime identity. 4 new deterministic tests (order/tagging, obsolete, unreadable→empty item, bounded busy).
- KNOWN LIMIT: `media_jobs::is_busy` matches Core's exact busy TEXTS (string-based). Should become a structured error code in the protocol; if Core's wording changes, retries silently stop (items degrade, nothing loops). Documented in the function comment.
- Recovery preview: Core `recovery preview <id>` (read-only; id validated; data file resolved by the store, symlink/pending/unknown refused; no store mutation), `Client::recovery_preview`, worker runs it on its own thread/connection (restore/delete stay responsive; bounded backoff on "recovery command is already running"). 3 Core tests (valid, malformed/unknown/vanished, symlink, store byte-identical). Panel rows show picture+duration+name+when+size+expiry; the editor side panel lists the 3 newest versions at a glance.
- UI: draggable splitters (gallery 170–380, panel 250–480, centre keeps ≥440; double-click resets; widths are per-session, not persisted), fullscreen = video only + top bar that hides after 2.4 s (pointer move shows it; cursor hidden with it) + thin progress line; editor chrome compact (52 px header, 26 px subtle About footer; other pages keep 80/52), grouped transport (only Play filled), markers: one primary action, per-row ✎/✕ only on hover/selection; timeline: aspect-correct tiles (no stretch on ultrawide), adaptive ruler (~90 px label spacing), ONE playhead line across strip+lanes. Precise cut verified inside Output settings for Replay and Recording.
- Not done / next: overview strip still has 8 pictures (repeats on ultrawide until the zoom-detail request refines); libmpv picture cannot be seen in the headless harness (software GL), geometry verified via osd-dimensions; waveform-per-window still later; Codex review of the new concurrency (gallery/recovery preview threads) pending, within saver policy.

## 2026-12-08 PRODUCT DIRECTION (owner): Quick Editor, not a full video editor
Shadowless is a recording + instant-replay app. The editor inside the overlay stays a lightweight **Quick Editor**: open a clip, small adjustments, save, back to the game with minimal friction.
- Kept (all implemented): start/end trim + fine boundary adjustment, markers (add/move/rename/delete), audio track selection, timeline zoom/scroll, speed + volume, fullscreen preview, collapsible gallery, recovery history, output settings, Save as new / Replace original / Restore.
- NOT to be added: multi-clip projects, independently movable audio/video tracks, complex toolbars, effects/transitions, multi-segment editing, NLE-style workflows, controls that cost quick-edit speed.
- **Future architecture:** if Shadowless ever gets an advanced editor it ships as a SEPARATE application window, independent of the overlay. The unified Core (media/recovery/markers protocol) and the reusable media crates (`shadowless-media`, `shadowless-client`) are already suitable; no speculative abstraction was added and the advanced editor is NOT started.

## 2026-12-08 Quick Editor final polish + validation (dev/0.4.0-unified)
Commits after checkpoint 2: 4731027 structured busy errors + overview density · 8d58b7d polish · fa5518c Codex review fixes. Captures: `~/.local/share/dev-artifacts/shadowless/captures-20261208-editor-final/` (1000x608, 1100x700, 1920x1080, 2560x1080, trim, zoom, recovery; `mkclip.sh` = realistic multi-track fixture generator).
- **Polish:** icon transport (prev/play-pause/next, mute, full screen) with tooltips (450 ms delay, instant hide) + accessible labels + focus rings, Play the only filled control; zoom readout always shown; trim handles lavender, markers amber, playhead white (one line through strip+lanes); gallery shows basenames (game · mode kept); marker rows keyboard-reachable (Tab, Enter/Space jump, F2/R rename, Del remove) + empty state; recovery modal sized to content, Delete/Empty in red; gallery/panel open-closed choice and dragged widths persisted (`~/.config/shadowless-dev/editor-layout`, auto by width until the user chooses); fullscreen bar is an overlay (video rect never changes). No vertical dock resizing added (compact by default, lanes capped with internal scroll).
- **Tech:** busy is now structured: Core `err busy <text>` -> client `ErrorKind::WouldBlock` (no wording match in the app; text kept for display). Overview thumbnails scale with window width (8..24, ~1 per 85 px, cached by Core). Foreground Core calls (probe, recovery list/restore/delete/empty) retry busy a bounded ~1.3 s. Trim+save flow = 5 interactions (open, drag start, drag end, Save changes, Save as new).
- **Codex review (Sol/high, read-only, `.duo/rvq/review/result-1.md`):** 0 critical/high; fixed: busy WouldBlock treated as dead session (my regression), editor probe vs gallery probe slot, gallery identity echo (stale thumbnail after Replace), cancellation independent of the command queue (+ when gallery hides), previews vs foreground recovery commands, late/transient preview results, unique layout temp file. Accepted/documented: preview reopens the store file by path (TOCTOU by a local writer; limit noted in code), store open runs the normal journal recovery like `list`, an in-flight gallery thumbnail holds the gate until its RPC returns (≤ one ffmpeg item), one thread per preview batch (bounded by Core's single recovery slot; superseded batches stop before the next item).
- **Automated:** workspace tests green; app+media_jobs 49 tests (gallery, density, retry); Core recovery preview 3 tests; client busy mapping test; clippy 0 errors (style warnings only, as baseline); `cargo check --target x86_64-pc-windows-msvc` core/client/media OK; real-UI lifecycle loops (private sway) `bad 0` ×3 (8 rapid open/close cycles ×2 + seek-and-leave) with the new compact header.
- **NOT verified (explicit):** real GPU rendering of the libmpv video (headless harness = software GL, geometry via osd-dimensions only), GSR recording, DaVinci Resolve chapter import, any Windows runtime/UI, physical input overlay. Physical checklist: see the round-5 section above plus: (a) trim a real clip in ≤5 interactions and compare the saved duration; (b) Tab through marker rows, F2/Del; (c) drag both panels, restart the UI, widths/collapse restored; (d) fullscreen: bar hides after 2.4 s, video does not jump; (e) Replace → side panel shows the previous version with picture+duration → Restore.

### Delivery (2026-12-08, after CI)
- Mirror `ci/0.4.0-unified` **0ebbdca** pushed with `tools/ci/push-ci.sh` (audit 0 blockers). CI green: Unified CI 48221784175 + Build 48221783860 (Linux shared crates, Windows 2022/2025, Windows x64 build, C# engine host, secrets scan). Code under crates/ and apps/shadowless-app/{src,ui} is diff-identical to local 4b8ae67.
- **Installed bundle** `~/.local/share/shadowless-dev-bundle-0.4.0-dev` built from 4b8ae67 (`BUILT_FROM.txt`, SHA256SUMS verified before and after the move). Previous installed bundle kept as `…-0.4.0-dev-prev-e8c2ab7`; older known-good rollback `…-0.4.0-dev-rollback` (48c3035) untouched. User data (clips, `~/.config/shadowless-dev`, recovery store) lives outside the bundles, untouched. No processes were running during the swap; Core/overlay stopped.
- Rollback: `cd ~/.local/share && mv shadowless-dev-bundle-0.4.0-dev shadowless-dev-bundle-bad && mv shadowless-dev-bundle-0.4.0-dev-prev-e8c2ab7 shadowless-dev-bundle-0.4.0-dev`.
- Duo housekeeping: slugs rvq/mediafix/recprev cleaned (merged/empty); review report kept at `~/.local/share/duo-worktrees/windows-a270f9/.duo/rvq/review/result-1.md`.

## 2026-12-09 Legacy parity audit + audio groups (branch dev/0.4.0-unified, local, NOT pushed, bundle unchanged = 4b8ae67)
- Reference legacy Linux revision: `023bb25` (= `dev/linux-0.3.8`, includes linux-v0.3.7), read-only worktree `~/.local/share/dev-artifacts/shadowless/legacy-linux-023bb25`.
- Docs: `docs/design/LEGACY_LINUX_PARITY_AUDIT.md` (matrix, regressions, priorities), `docs/design/AUDIO_GROUPS_DESIGN.md` (capabilities, model, approved decisions, status table).
- Done+tested: group model/migration, `audio_groups` setting, GSR track titles/PC exclusion (command line), export gain in media + protocol. Codex reviews launched via `duo review par` only saw a scratch diff (useless, not retried); no Codex job running.
- Open: audio UI + capability exposure, Quick Editor audio panel (playback 200%), adapter hotplug, Windows names, **real layer-shell overlay restoration (still pending, biggest regression)**, disabled-but-supported Settings controls, visual checkpoints. Unverified: real GSR recording of groups, late-starting apps, mp4 track titles, Windows.
- Flaky tests (pre-existing, ~1/6 under load): `restore_over_a_live_marker_journal_is_refused_then_works_once_finalized`, `ffmpeg_failure_after_staging_preserves_original` (RecoveryStore busy after failed export).


## Overlay + audio UI slice (2026-12-09, Claude, local commits fd8f156..HEAD on dev/0.4.0-unified, nothing pushed)
- Layer-shell dashboard host: `apps/shadowless-app/src/layer_host.rs` (feature `layer`, `--layer [--resident]`), design + measurements + Windows inspection in `docs/design/OVERLAY_PRESENTATION_HOSTS.md`. Verified in a private sway (headless): role/anchor/exclusive keyboard, hotkey fallback through the compositor, Esc, focus returns to the previous client, no duplicate surfaces after 5 rapid toggles, 2 outputs + unplug, scale 2, 15 open/editor/close cycles (RSS plateau ~273 MB debug), hidden idle ~56 wakeups/s.
- NOT verified: the GlobalShortcuts portal / Hyprland bind path (no portal in the private session), Hyprland cursor IPC against a real Hyprland (unit-tested pure selection only), fractional scale, Windows host (not built), release-build numbers.
- Bundle: `tools/dev/build-dev-linux.sh` now builds the app with `--features layer`; `shadowless-dev.sh up` starts the overlay with `--no-menu` plus the resident dashboard, `ui` shows it, `toggle` is the compositor-bind fallback. Installed bundle (4b8ae67) NOT replaced.
- Audio: group settings page, `audio-groups` request, editor export-gain panel, hotplug watcher (Codex `r7c`), recovery lock fix (Codex `r6a`, commit 1285c4e). See AUDIO_GROUPS_DESIGN.md sections 8-9.
- Flaky (pre-existing, intermittent under parallel load): `token_store::unix::tests::directory_and_token_files_are_private` (`store.begin(Duration::ZERO)`), seen 1 of ~6 runs; recovery `busy` flake fixed by 1285c4e (12 loops clean).
- Pending: grouped export + mapping metadata, hierarchy in the editor, settings parity (Desktop/Game source, resolution, bitrate, container, start replay, replay folder, mic boost, "Start with Windows" label on Linux), D/E research docs, performance baseline, CI push (`push-ci.sh` only), bundle after green CI.

## Deferred scope (2026-12-09, owner decision: spend usage on audio + settings first)
- Game detection research (docs/research/GAME_DETECTION.md): full external-repo investigation (OBS/GSR/Gamescope/Steam/Lutris/Heroic, process+fullscreen heuristics, Wayland limits), false-positive policy. Not started.
- Storage/compression research (docs/research/STORAGE_COMPRESSION.md): legacy compression behaviour, Smart Compression -> 0.4.1. Not started.
- Performance: docs/perf/PERFORMANCE_BASELINE.md has overlay numbers; the 1/5/8/15 synthetic-track baseline and all 0.4.2 items are pending.
- Basic automatic filing, release-build measurements, Windows presentation host implementation (spec only), fractional scale.
- Settings parity done in 8074e2e (source, bitrate, resolution, container, start replay, replay folder, mic boost, audio codec/bitrate). Not verified: GSR honours every value; `game` source only after backend advertises it; Windows autostart label unchanged on Windows.

## Codex job r8b (grouped export), base 3fb20a5
Worktree ~/.local/share/duo-worktrees/windows-a270f9/r8b-codex (branch duo/r8b-codex). Contract: docs/design/AUDIO_EXPORT_CONTRACT.md (frozen). Brief: scratchpad r6/b.md. On completion: `duo result r8b --short`, review diff, `duo commit r8b codex`, cherry-pick into unified. Then Claude: Quick Editor hierarchy (collapsed groups, per-source gain/mute, export profile selector, output track count, clipping warning, Replace confirmation) in apps/shadowless-app/ui/pages/editor.slint + main.rs export_command. Preview of gain stays pending (player change).


## End-of-night checkpoint (2026-12-09)
Commits on dev/0.4.0-unified (local only): 66f622e display selector + read-only GPU line; 0725144 Codex grouped export (cherry-pick of r8b-codex cf30dbb: layout tag, grouped/individual/single-mix, Replace guard; Codex ran its media/client suites green); 53e8a92 Quick Editor hierarchy (+ test-index fix after it). r8b-codex worktree is clean and can be `duo clean`ed after merge confirmation.
Verified: media/core-proto/client suites in r8b (all green), app 57 tests, msvc check of app, private-sway visual + real export (grouped export of synthetic 3-stream clip gave 2 tracks Game/Chat + new layout tag). NOT verified: real GSR writing the layout tag (Core finalize hook is only tested with mocks), MKV in the UI path, real GPU/Windows.
Not done tonight (exact scope in docs/design/CAPTURE_GPU_COMPATIBILITY.md): Windows GPU/capture-method selection and hybrid-laptop investigation, capture health diagnostics, Browse folder button (no portal/dialog dependency added), gain preview in the player, release-build and full clippy runs. Per-track sub-clip "Reset" also clears the hierarchy rows.
Next: physical tests (AUTH_TEST_GSR.md), then Windows hybrid-GPU work, then push-ci.sh + CI before any bundle replacement (4b8ae67 untouched).

## 2026-12-09 session: Quick Editor persistence + Windows GPU backend (HEAD 97e0cc1 on dev/0.4.0-unified, local only, NOT pushed to CI)
- Merged: `duo/wingpu-claude` (f0c94b6, e125e06) and `duo/wingpu-codex` (2a6cf07) via 77a80f8, 97e0cc1. Worktrees `wingpu-claude`/`wingpu-codex` kept (clean, merged); `r8b-codex` clean, commits already in as 0725144, still not deleted. Installed bundle 4b8ae67 and rollback untouched. Codex job task-mxgbfc44 finished; none active. Codex quota ~29% (selective).
- **Quick Editor persistence (Claude):** Alt+Z hide parks an open editor session (`editor_session.rs`, `park_session`/`resume_session` in main.rs); editor page stays alive hidden (trim, zoom, audio rows, gains, export profile, panels); mpv GL resources are released and the clip reloads paused at the playhead on show; clip identity (size|modified) decides Keep / Reload (clears Replace ack) / Drop. Core owns exports, so they keep running; Core now toasts "Export failed" (generic text, no paths). Modal SavingOverlay got its own Cancel (header Cancel was unreachable: pre-existing bug). Cancelled export shows "Export cancelled".
- **Verified (private sway, real Alt+Z key through a sway bind -> core shortcut, synthetic clips; scenarios in tools/dev/vinput/scenarios, shots in dev-artifacts/shadowless/captures-20261209-qe-hide):** trim 3.5-13.8 s, zoom, audio checkbox and playhead identical after hide/show; hidden RSS ~268 MB vs ~450 MB shown, threads 27->17->27; 240 s 1080p60 H.264 re-encode ran on while hidden, reopen mid-export shows 29 %, after-export shows "Saved as long_trimmed.mp4", exactly one output, ffprobe 240.0 s h264+aac, decodes clean; cancel after hide/show leaves no ffmpeg, no temp, no output, original intact.
- **Known issues found:** (1) Killing Core during an export (harness teardown) leaves its ffmpeg orphaned and the temp file behind: Core shutdown should cancel media jobs. (2) RSS over 12 hide/show cycles drifted 269->317 MB hidden, 507->542 MB shown, flattening at the end; not proven bounded, needs a longer run. (3) Editor video pane is blank in this headless sway (pre-existing GL limitation), so the player reload is confirmed only through unchanged paused playhead, not visually. (4) Not tested: failed-export Recovery path from the UI, import/legacy clips, Hyprland.
- **Windows GPU backend (Codex, reviewed by Claude only; Codex cross-review owed):** docs/design/WINDOWS_GPU_CAPTURE.md. Stable id `pci:vendor:device:subsystem:sha256(name)`, `gpu`/`desktopCaptureMethod` = auto|id / auto|dxgi|wgc, typed errors gpu-unavailable/gpu-ambiguous/gpu-changed/capture-method-unavailable, restart required for both, `CaptureCapabilities.windows` additive. Caveat: the name hash is part of the id, a driver renaming the adapter makes the saved id "unavailable" (clear error, user picks Automatic). Evidence: static inspection of OBS 32.2.2; C# EngineHost Release build + `--qa-protocol` mocked resolver (Codex sandbox); MSVC cargo check (re-run by Claude: workspace + app OK); NO Windows runtime, NO hybrid-laptop test. Black-recording issue NOT solved.
- **Tests on the integrated HEAD 97e0cc1 (Claude):** `cargo test --offline --workspace` 232 passed 0 failed; app `--features layer` 62 passed; `cargo check --target x86_64-pc-windows-msvc` workspace + app OK. Not run: release build, Clippy, token_store flake did not reappear.
- **Open / next:** Task D: Core IPC `crates/core/src/ipc/capture.rs` must expose `windows` caps and persist `gpu`/`desktopCaptureMethod` (Codex could not, outside its files), then Slint controls (Windows only, Automatic default, restart-required note). Task B capture health diagnostics (Codex, after D contract). Task C/Claude B grouped-audio review (not started). Linux capture validation per AUTH_TEST_GSR.md (needs owner authorisation for real capture). Core: cancel media jobs on shutdown. Browse button deferred. 0.4.1 research not started. Push to CI only via tools/ci/push-ci.sh after these.
- SOLO ledger additions (owed Codex cross-review): f0c94b6, e125e06 (Claude), 2a6cf07 (Codex, Claude-reviewed).

## Phase 2 / 3 (2026-12-09, local only, nothing pushed to CI)
Integrated on dev/0.4.0-unified: Windows capture integration, media-process lifecycle (Codex), capture health, Quick Editor export validation + Replace ack bound to clip revision/plan + shared-stream wording + conservative clipping advisory, playhead fix 6c6cd7d (root cause: hidden player reports time-pos 0 with no file; guard `follow_player` + explicit restore), Codex media correctness (8e1b2cf), Windows review fixes, physical-test findings.
Local gates at the integrated HEAD: workspace 250+ tests pass, app 67 pass (`--features layer`), Clippy 0 errors (style warnings only), `cargo check --release` workspace+app, `--target x86_64-pc-windows-msvc` workspace+app. NOT verified: any C# (CI only), Windows runtime/hybrid GPU, real GSR layout/encoder.

### Grouped-audio review findings (Codex full-source review, base e717007)
1 High fast-export A/V desync + dropped chapter: FIXED (shared packet-cut timeline; first-event mismatch 3.605 s -> 0.063 ms in `media/tests/export_sync.rs`, MP4/MKV, offset start, second GOP, independent/grouped/mix/gain+limiter; chapters within one frame). Before-figure is Codex's measurement on 14aec28.
2 Hidden As-recorded gain/merge/tracks sent in other layouts: FIXED in UI (staged, not sent; layouts send only their own fields) + media still rejects invalid mixes.
3 Disabled member dropped the layout tag / group-order fallback: FIXED (layout from active tracks; invalid or unsealed tags -> plain tracks).
4 Replace ack authorised other profiles / original absent between renames: FIXED (ack bound to clip revision+plan, cleared on hide; Replace commits with one same-directory rename after durable backup, journalled, interruption tests at each boundary). Windows MoveFileExW path compile-checked only; power-loss/filesystem guarantees unverified.
5 `smute` of part of a shared stream silently dropped it: FIXED (explicit error; UI mutes whole shared streams only; truncated tags rejected).
6 Mixed rate/layout, MP4 vs MKV metadata: FIXED (highest rate, max channel layout, explicit upmix, same titles/default flags; tests on 44.1k mono + 48k stereo).
7 Clip warning ignored sums: MITIGATED (advisory covers sums; no peak analysis, states so).

### Windows backend review (Codex, base 14aec28; read-only)
High (UNRESOLVED, not claimed solved): capture can report success and save BLACK video: the OBS source handle is accepted before DXGI/WGC open on a later graphics tick, so a failed session can bypass Automatic fallback / explicit-method errors while compositor frames still advance (ObsReplayEngine.cs ~1369, health check). Needs a Windows machine and real hybrid-GPU testing; fix is C# in the engine host (do not change blind).
Medium FIXED: GPU identity refresh after start could drop the host (moved to the `capture-caps` request; migration also validates the identity shape). Medium FIXED: Windows media `Drop` waited INFINITE (now 10 s bound; job already kills the process). Low FIXED: malformed identity from host never persisted; QA fixture note (the `with` case keeps a cached identity) still open in Program.GpuQa.cs.
Unverified: managed compilation, native loading, restricted parent jobs, RDP, physical Windows 10/11 hybrid capture.

### Physical GSR test 2026-12-09: FAILED isolation (see docs/migration/PHYSICAL_TEST_FINDINGS_20261209.md)
Portal shared the whole output (`Selection output: [SELECTION]r/screen:DP-1`); clips are 1920x1080 and may contain desktop content: NOT inspected further, kept privately in /tmp/shadowless-physical-20261209/clips/ until the owner decides. Tones were audible (SDL ignored PULSE_SINK; routing check silently printed nothing), ran until killed, no window monitor, no watchdog. v2 harness (explicit pulse device, verified routing, watchdog, window monitor, selection check) written, NOT run, needs new authorisation. Metadata: no layout tag/stream names on the clips; the Core hook runs for replay save and recording stop, but writes only if a layout compiled at start and the backend confirmed the plan; cause for the real clip unconfirmed; Core now logs the reason; unit test documents the compile rule. DTS warning reproduced on a valid synthetic VFR clip (null-muxer artefact), not evidence of corruption. Hardware encoder use NOT demonstrated.
Remaining hardware verification: real GSR window-only capture with groups configured in Settings (layout tag, titles, order, sync, Quick Editor video playback, export while hidden), hardware encoder evidence, MKV, Windows hybrid GPU.

Review debt: Windows backend review done (above). Codex quota 19% (reserve): no more Codex jobs without need. Claude reviewed Codex media diff by tests and doc, not line by line.
Disk 92%, nothing deleted. Installed bundle 4b8ae67 and rollback untouched.

## Phase 4 (2026-12-09): CI published, private rc1 bundle
Source dev/0.4.0-unified at af5c73a (+ docs commits). CI mirror ci/0.4.0-unified pushed at 4737973 via tools/ci/push-ci.sh (audit 0 blockers, 5 known warnings: missing licence metadata x3, pull_request triggers x2). First push c3bab73 FAILED CI for two real reasons, both fixed: (1) the mirror allow-list omitted src/Shadowless/{GpuPreference,EncoderCapabilities,ObsReplayEngine}.cs, and the app project then failed with `GpuPreference.cs(254): CS0103 'Path'` (missing `using System.IO;`); (2) `Settings::set("capture_gpu")` used library::unescape, which rejects ':' on Windows (file-name rules) -> use decode_token. Both were invisible to Linux tests and Rust cross-checks.
CI on 4737973: Unified CI + Build SUCCESS (runs 48366952112 / 48366952204). The "Windows - C# engine host" job builds src/Shadowless.Engine and src/Shadowless.EngineHost (Release), runs `--qa-protocol` and tools/EngineHostQa: so the adapter-identity C# compiled and the mocked QA passed on a real Windows runner. That is protocol/mocked evidence only: no real OBS capture, no hybrid GPU.
Physical-test recordings from the failed isolation test were deleted at the owner's request (two exact files, not opened); run dir /tmp/shadowless-physical-20261209 otherwise untouched.
Windows capture readiness: UNRESOLVED; analysis, proposed stage model and a Windows test plan in docs/design/WINDOWS_CAPTURE_READINESS.md; no backend change (needs Windows runtime). Hybrid-GPU black recording NOT solved.
Private bundle: ~/.local/share/shadowless-dev-bundle-0.4.0-rc1 (release build of af5c73a; REVISION, SHA256SUMS, TESTING.md; checklist also in docs/migration/MANUAL_TEST_CHECKLIST_0.4.0_RC1.md). Installed bundle 4b8ae67 and rollback untouched; the rc1 launcher shares runtime dir/config/clips with them, run one at a time.
Next: owner's manual testing with the checklist; investigate logs/clips only if provided. Frozen: no 0.4.1 work. Codex quota 19% (reserve): no jobs started.

## Phase 5 (2026-12-09): RC2 round (owner feedback on RC1) — ledger: docs/migration/RC1_ISSUE_LEDGER.md
Commits on dev/0.4.0-unified: 7bfab30 overlay translucent + cursor, 739ed59 portal picker lifecycle, 5cbbd32 mic popup, c1f1662 thumbnails/format, f604db8 + b9c072e Quick Edit entry + player keys, 4492d88 Windows gate. Tests: workspace + app (layer) green; Windows check clean; clippy errors in contracts (is_multiple_of) are pre-existing.
Open for owner on real hardware: overlay look/dim, cursor over a fullscreen game, portal picker flow, real-clip poster. Not done: end-of-playback/fullscreen player review, es/other translations for "Quick Edit". 0.4.1 audio auto-routing recorded in the roadmap (not started). Codex ~18%: unused.

## Phase 6 (2026-12-09): RC3 (owner feedback on RC2) — ledger docs/migration/RC3_ISSUE_LEDGER.md, checklist docs/migration/MANUAL_TEST_CHECKLIST_0.4.0_RC3.md
Source dev/0.4.0-unified; see `git log 506d8ff..HEAD`. Done: editor video visible (P0), compact player/editor panels, dashboard recents + state menus (Save clip button removed), Library All/Games/Date + search/sort/type filter, volume popups, replay-folder picker (Linux: zenity/kdialog/yad; staged until Done), categorised opaque Settings panel, semantic tokens (backdrop 80 % dashboard / 90 % others), Show/Hide audio tracks, Escape policy incl. dashboard popups and editor popovers, Alt+Z session restore (editor paused at playhead).
Tests: workspace `cargo test` green; app `--features layer` 73 passed; Windows target `cargo check` passes (picker unavailable on Windows: typed path); clippy: warnings only.
Limitations: waveform generation still runs once per clip open; no per-stream preview mixer (mpv); recording/paused/replay-on menu states and the dim over a real game are NOT verified (private harness backdrop is black); GTK dialogs do not map in the headless harness (lifecycle verified with SHADOWLESS_PICKER_CMD stand-in); Windows runtime untested. Game folders: behaviour unchanged (compositor/foreground detection), text corrected, crate tests cover sanitisation/conflicts/failure/Recovery Store.
Review debt: none sent to Codex (quota 18 %, reserve mode); Claude-only changes since 506d8ff are unreviewed by a second model.
0.4.1 dependencies unchanged (automatic audio groups, capture-interval classifier). 0.5.0: theme direction recorded in docs/design/RELEASE_ROADMAP_0.4_0.5.md.

## Phase 7 (2026-12-09): RC3 UI/UX refinement, STAGE A (layout/composition) — checkpoint, Stage B/C pending
Done (uncommitted -> see git log): compact Settings (<=1060x740, sidebar 196, real version label "v0.4.0-rc3 · <git>" from build.rs), dashboard tiles 180 px high with fixed round icon containers + status sub-label, dashboard info block from COMMITTED Core values (codec, fps, resolution only when explicitly configured, applied folder `~/…` + tooltip + Open folder; the fake "H.264 · 60 FPS"/"—" defaults are gone), Recent replays: Quick Edit action added, player panel hugs the media aspect with controls overlaid on the picture (gradient), Quick Editor "Timeline" section header (selection + Show/Hide audio tracks). Screenshots: ~/.local/share/dev-artifacts/shadowless/rc3-stageA/.
Navigation contract CHANGE requested (NOT yet implemented, Stage B): Escape = popup -> fullscreen -> dirty editor confirm -> staged settings confirm -> Dashboard -> hide overlay (only on Dashboard); Alt+Z/close button = visibility only, never navigates or discards. This SUPERSEDES the RC3 policy (popup -> fullscreen -> hide) in Phase 6.

## Phase 8 (2026-12-09): Stage A.1 + Stage B + tray + safe quit (branch dev/0.4.0-unified, see git log d6b87ec..HEAD)
Done: A.1 polish (effective clips dir from Core `clips-dir`, build label, accent sliders, player fullscreen/auto-hide, icon editor toolbar, markers collapsed), navigation contract in `escape_action`/`leave_guarded` (main.rs) with baseline dirty detection (`editor_signature`; markers are Core-persisted so never dirty), tray (apps/shadowless-app/src/tray.rs), coordinated quit (`request_quit`/`quit_jobs`/`perform_quit` + worker `Command::Quit` -> Core `quit`, which stops capture, cancels/joins its own jobs). Supersedes the RC3 Escape contract (docs updated).
Verified: app tests 73 pass; Windows `cargo check` clean; private sway: dirty dialog, hide/restore with trim+playhead, tray registration with a late-appearing mock SNI host (props, menu, Open/Settings/Quit events), idle quit (no processes left), recording quit dialog (Keep, Stop and quit; mock backend), pending-quit banner (UI-state mock via SHADOWLESS_DEBUG_PAGE=editor-busy:<clip>), player auto-hide + F fullscreen + Escape.
NOT verified: real export in flight vs quit (race in harness; dialog logic covered by the mock state), "Quit when finished" completing, Replace transaction path, Windows tray runtime, real SNI hosts (DMS/KDE), real GSR recording finalisation on quit, tray labels follow the UI language only if a translation exists, shadowless-overlay process after Core exit (harness showed none left).
Review debt: Codex NOT used (quota 18%, reserve mode permits one risky-diff review; not launched). Highest-value review: quit state machine vs races (quit_jobs/quit_progress), dirty-state baseline, Core `quit` cancelling exports, Recovery Store transaction boundaries, Linux/Windows lifecycle.
Nothing pushed to CI, no release, installed bundle untouched.

## Phase 9/10 (2026-12-09): lifecycle review, stabilization pass (branch dev/0.4.0-unified)
Codex (Sol, read-only, one review) found 14 issues in d6b87ec..162be33: original text `docs/migration/CODEX_LIFECYCLE_REVIEW_0.4.0.md`,
final per-finding status/evidence `docs/migration/RC3_ISSUE_LEDGER.md` (R1-R14: all fixed at source level; R3/R4/R12 need physical runs).
Commits: cf3e22e (quit-if-idle, ack after cleanup, output settings in dirty), 4874b16 (R3 stop_finalized, R4 save drain, R13 clips-dir),
5002490 (R5 job correlation, R6, R7, R9, R10), then the tray (R11/R12), tests and docs commit(s) after it (`git log --oneline cf3e22e..`).
Tests: `cargo test --offline --workspace` 261 pass / 1 ignored (3 consecutive runs; one earlier full run showed 1 unidentified failure that did
not reproduce in 13 reruns), app `--features layer` 85 pass, Windows `cargo check --target x86_64-pc-windows-msvc` clean.
Real scenarios: `tools/dev/quit-e2e/run.sh A|B|C|E|F|G|H1-H4|S|T` (README there). Core real-FFmpeg tests: `cargo test -p shadowless-core-proto quit_`.
Review debt: the corrections are NOT independently re-reviewed (one Codex review used; reserve mode). Highest value if budget allows:
`core.rs` begin_quit/settle_quit, `main.rs` quit state machine + submit_export/Outcome, Windows tray module (cannot be run here).
Cleanup: duo slug `lifecycle-rev2` codex worktree + base0 removed; `lifecycle-rev2-claude` worktree (+ branch, slug) KEPT because the Codex
plugin's app-server (pid 974155, started for the review) still has it as its cwd; remove with `duo clean lifecycle-rev2` once it exits.
Next: owner review of the report, then RC4 bundle + `docs/migration/RC4_PHYSICAL_VALIDATION_PROPOSAL.md`. 0.4.0 scope is frozen.
Nothing pushed, no release, installed bundle untouched.

## Phase 11 (2026-12-09): RC4 candidate, 0.4.0 feature freeze
Bundle `~/.local/share/shadowless-dev-bundle-0.4.0-rc4` (REVISION 6b8327b, MANIFEST.txt, SHA256SUMS, TESTING.md = physical checklist). Build: `tools/dev/build-rc-bundle.sh <dir>` (clean tree required).
Docs/script-only commits after 6b8327b do not change the binaries. Logs: `~/.local/share/dev-artifacts/shadowless/rc4-validation-logs/`.
Launcher now refuses to start next to another bundle's Core (shared runtime/data/config with RC1-RC3, see TESTING.md). Nothing installed/pushed/started on the user's session.
Next: owner physical run (`docs/migration/RC4_PHYSICAL_VALIDATION.md`); only fixes for failures found there. Open: lifecycle-rev2-claude worktree held by Codex app-server (pid 974155), `duo clean lifecycle-rev2` later. Review debt unchanged (corrections not re-reviewed; unidentified 1/183 workspace failure, see ledger).

## Phase 12 (2026-12-09): RC4 physical-test corrections (source only, RC4 bundle unchanged)
Details `docs/migration/RC4_PHYSICAL_FIXES.md`. Tests: workspace 263/1 ignored, app 86, `tools/dev/quit-e2e` scenarios N1,N3-N7 new, A-T regression; e2e helpers now match processes by exe path (safe next to a running bundle).
Next: owner review, then RC5 bundle (`tools/dev/build-rc-bundle.sh`; bump label in apps/shadowless-app/build.rs). Re-review debt: private_fs.rs user-folder rule, refuse_hide/PORTAL_OPEN in main.rs, core.rs portal-select ordering.

## RC5 packaging checkpoint (2026-12-09, solo, no Codex)
- Bundle `~/.local/share/shadowless-dev-bundle-0.4.0-rc5`, built from **70e1327** (= 21ec6cd + 31b1c64 label/script/checklist + 70e1327 script grep fix; no product code changed). Label `v0.4.0-rc5 · 70e1327`, SHA256SUMS OK, ldd 0 missing, isolated Core smoke (scratch socket, mock) answered IPC. Checklist: `docs/migration/RC5_PHYSICAL_VALIDATION.md` (Part D first). RC4 bundle + running RC4 session untouched; nothing installed/pushed.
- Tests NOT re-run (no source change since 21ec6cd: workspace 263 pass/1 ignored, app 86, Windows check clean, quit-e2e N1,N3-N7 + A-T; evidence in dev-artifacts). Unverified: real GSR, real portal picker w/ dirty Settings, Windows; 21ec6cd corrections not independently reviewed.
- Next: owner physical run of RC5; fix only failures found. Feature freeze stays.

## RC5 physical test -> source fixes (2026-12-09/10, solo, no Codex; RC6 NOT built)
Details `docs/migration/RC5_PHYSICAL_FIXES.md`, pictures `~/.local/share/dev-artifacts/shadowless/rc6-prep-evidence/`.
- BLOCKER fixed: UI thread <-> libmpv deadlock on clip switch (sync mpv calls vs core thread waiting for the render thread during hwdec fallback); now async setters + observed-property cache, opaque preview cover (never the desktop), render-context self-heal. Regression test forbids blocking mpv calls in `player.rs`.
- Editor audio: group tree in all layouts, four named layouts, legacy clips get a labelled display-only guess, legacy custom groups kept.
- Player spacing. Tests: workspace 263/1 ignored (one earlier run failed `media_lifecycle::exports_stop_with_core` while I ran another test concurrently: timing flake, passes alone), app 90, Windows check clean, quit-e2e P1-P6, A1-A3, H1-H4, N1/N3/N4/N5 re-run OK.
- Next: owner review, then RC6 (`tools/dev/build-rc-bundle.sh`, bump label rc5->rc6 in build.rs + script, RC6 checklist). Unverified: real GSR clips, GPU under game load, Windows, es translations of new strings; changes not independently reviewed.

## RC6 packaging checkpoint (2026-12-10, solo, no Codex)
- Bundle `~/.local/share/shadowless-dev-bundle-0.4.0-rc6` from **508c913** (contains 61b1ba0 preview fix + 151bef5 audio groups + RC6 polish: "one shared stream" wording in every layout, "guessed from track names" prefix on inferred groups, 16 Spanish strings for the editor audio popover/preview cover). Label `v0.4.0-rc6 · 508c913`, SHA256SUMS OK, ldd 0 missing, isolated Core smoke OK. Checklist `docs/migration/RC6_PHYSICAL_VALIDATION.md` (Part D first). Known issues + 0.4.2 GPU-under-load requirement + flaky-test note: `docs/migration/KNOWN_ISSUES_0.4.0.md`.
- Tests not repeated (source validation of the checkpoint stands: workspace 263/1, app 90, Windows check, quit-e2e P/A/H/N); after the polish only app tests (90) + two screenshots re-run. RC5 session untouched; nothing installed/pushed.

## RC6 playback regression ("preview could not be loaded", 0:00/0:00) - investigation checkpoint (2026-12-10, solo)
- Owner's failure logs (`~/shadowless-rc6-failure/`): app.log EMPTY (RC6 printed nothing), core.log has no playback info. The recorded clip is fine (HEVC 1080p, 6.1 s, 2 AAC; mpv decodes it in software; plays in private sway through Dashboard click, direct player page, hide/reopen). NOT reproduced; the physical (Hyprland) root cause is UNCONFIRMED.
- Hypotheses left by code review (RC6 vs RC5, 61b1ba0): (a) `awaiting_start` stuck if START_FILE never arrives -> every property event ignored -> duration 0 and no video (matches 0:00/0:00); (b) `video-params/w` as the only "ready" signal; (c) END_FILE error = sticky failure with no retry; (d) errors of async commands were ignored.
- Hardening + diagnostics (player.rs only): START_FILE wait expires after 1.5 s; Ready also when PLAYBACK_RESTART with a video track; refused `loadfile` (COMMAND_REPLY) and END_FILE errors are logged with mpv's reason; one automatic retry with hwdec=no per clip (restored on the next load); mpv warnings and every state transition go to stderr (app.log). Scenarios R1 (Dashboard click on a real clip copy), R2 (undecodable clip). No new bundle built.
- Next: owner runs RC7 or gets a diagnostic build; read `app.log` lines starting `player:` / `mpv[`.

## RC7 packaging checkpoint (2026-12-10, solo) - DIAGNOSTIC CANDIDATE, playback regression NOT fixed
- Bundle `~/.local/share/shadowless-dev-bundle-0.4.0-rc7`, revision 8faf17f (= ccd4600 hardening + privacy-safe logging + rc7 label). Root cause of the RC6 Hyprland failure (preview "could not be loaded", 0:00/0:00) still UNIDENTIFIED.
- Logging: launcher writes the resident app's stderr to `~/.local/share/shadowless-dev/app.log`; lines `player:` and `mpv[`; event-driven (about 10 lines per clip), clip base names only, $HOME masked. Isolated smoke (scenario S7, bundle launcher in private sway): lines captured, 0 home paths.
- TESTING.md rewritten intro (RC7 = diagnostic). Real Core warning "no audio layout written ..." recorded verbatim in KNOWN_ISSUES_0.4.0.md (unresolved, not investigated).
- Next: owner reproduces on Hyprland and returns `grep -aE '^(player:|mpv\[)' ~/.local/share/shadowless-dev/app.log | tail -80`.

## RC8 packaging checkpoint (2026-12-10, solo)
- Root cause of the RC6/RC7 playback failure: player used the launch `--clips-dir`, library used Core's effective folder; fixed in ad41fb8 (`resolve_clip`, explicit missing-file state, no decoder retry for missing files). Evidence: scenarios W1/W2, 91 app tests, legacy-library read-only probe 59/59 and 63/63.
- RC8 = ad41fb8 + Spanish missing-file message (+ ui-session honours SHADOWLESS_LANG). Diagnostic logging and async-mpv/cover kept. Checklist `docs/migration/RC8_PHYSICAL_VALIDATION.md` (Part 0 = library-directory regression). Open and separate: GSR "no audio layout written" warning; 0.4.1: one-level library enumeration limit (KNOWN_ISSUES_0.4.0.md).
- RC8 built: `~/.local/share/shadowless-dev-bundle-0.4.0-rc8`, revision 3c342bc (contains ad41fb8; SHA256SUMS OK, ldd 0 missing, label `v0.4.0-rc8 · 3c342bc`, Spanish message present, isolated bundle-launcher smoke OK with `player:` logging). Note: 11fe9d0 briefly truncated build.rs (my edit slip, fixed in 3c342bc before any bundle was kept).
