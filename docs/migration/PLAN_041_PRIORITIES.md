# 0.4.1 priorities: audio groups, mixer, tooltip, input overlay, Claude-only workflow (2026-12-11)

Prepared from RC9 daily use (installed 6fec74b, unchanged). Investigation only: no product code changed, nothing
pushed. Complements `MAINTENANCE_PLAN_041.md` (code-health waves), which stays valid and is scheduled after A0–A2.

## 1. Audio investigation: evidence

Probed (read-only, `ffprobe`) the owner's real clips in `~/Videos/Shadowless`:

| clip | recorder | audio streams | layout tag |
|---|---|---|---|
| `Replay_2026-12-11_22-37-12.mp4` (RC9) | 0.4 Core, Auto routing | 1 `Microphone`, 2 `PC` | `v1;G:mic,Microphone,i;G:pc,PC,i;S:0,mic,mic;S:1,pc,system;E:54` |
| `Replay_2026-12-11_21-56-53.mp4` (RC9) | same | same | same |
| `Replay_2026-12-05_16-52-33.mp4` (0.3.7) | legacy dynamic | 15: `PC (other)`, `Microphone`, `App: discord`, `App: WEBRTC VoiceEngine`, `Game: FortniteClient…`, `App: Zen`, `App (off): Shadowless player`, … | none |

Where identity is lost (traced in code):

1. **Never captured, not lost after capture.** `~/.config/Shadowless/core-settings` has no `audio_routing` or
   `audio_groups`, so routing is `Auto`. `GsrBackend::resolve_audio` (`crates/gsr-adapter/src/backend.rs:479`) turns
   Auto into **Static** because `DYNAMIC_AUDIO_DEFAULT = false` (`crates/core/src/serve_unix.rs:49`). The owner also
   has a selected output device, which would force Static even with dynamic on (`SelectedOutputRequiresStaticAudio`).
   `set_group_tracks` then makes exactly Mic + `PC`. GSR records the whole output monitor into `PC`: game, Discord,
   browser and music are one mixed stream. The layout tag is **correct** (it says `system`), so there is no
   corrupted metadata.
2. **Migration drops the 0.3 per-app setup.** `Shadowless.conf` has `dynamicApplicationMode=true` plus included/game
   lists. `legacy_migration.rs:267` deliberately skips it ("off until physically validated"), and `applicationMode`
   and `applicationTracks` are also skipped. Result: 0.3.7 → 0.4 silently goes from per-app tracks to one mixed PC
   track. **Potential 0.4.0 bug (capability regression, not data corruption)**, see §5.
3. **Discord voice identity.** PipeWire exposes Discord's call audio as `WEBRTC VoiceEngine`, a different
   `application.name` from `discord` (both appear as separate streams in the 0.3.7 clip). `df06cfe` fixed the
   recording-time classifier (`contracts::builtin_group`). Not yet verified: **Settings → Audio groups** in Static
   mode routes by `app:<name>`. Assigning the detected "Discord" source to Chat probably captures notifications only,
   and the call voice would stay in PC. Lab check in A1.
4. **Static groups + selected output = duplicated audio.** With an output device selected, isolation is off
   (`serve_unix.rs:517`). PC is then the full monitor ("(all audio)") while app tracks duplicate parts of it. The
   player mutes app tracks by default to avoid doubling, but the user sees duplicates.
5. **Two competing classifiers (Ponytail: one must go).**
   - `contracts::AppAudioPreferences::classify` (recording time, user rules, `webrtc voiceengine`).
   - `apps/shadowless-app/src/editor_audio.rs::infer_group` (display time for untagged/legacy clips). It uses
     substring tests that mis-group: `App: EpicGamesLauncher` → Game ("game"), any title containing "mic" →
     Microphone. It ignores user rules and maps "player" → Music.
6. **Player vs editor disagree on legacy clips.** The editor infers groups for untagged clips (`Selection::new` →
   `infer_layout`). The player only uses the tag (`player.rs:84` → `Mixer::new(…, info.audio_layout, …)`), so the
   same 0.3 clip is grouped in the editor and flat in the player.
7. **Label/hierarchy.** For tagged clips the player lists all 5 fixed groups even when empty (disabled rows). A track
   row is `ordinal · label` (`pages/player.slint:259`), hence "2 · PC". Static PC (everything mixed) and dynamic
   `PC (other)` (remainder) both render as "PC": the mixed nature is not shown.

## 2. Confirmed defects vs proposed UX

**Confirmed defects (0.4.1, A-track):**
- D1 **Fixed for 0.4.0 (branch `fix/040-app-audio-parity`, §5):** migrated 0.3 users lost per-app capture.
- D2 Duplicate group classifier with wrong results (`infer_group`).
- D3 Player/editor grouping inconsistency for legacy clips.
- D4 Mixed PC track not identified as mixed (static) vs remainder (dynamic).
- D5 **Fixed for 0.4.0 (ad55d36):** tooltip stuck / hover dead (Recent Replays "Quick Edit"), see §3.
- To verify: V1 Static group "Discord" misses `WEBRTC VoiceEngine`. V2 Static groups + selected output duplicate
  audio (documented behaviour, but the UI does not explain it).

**Proposed UX (0.4.1, B-track):** the mixer redesign (§4), the overlay items (§6).

## 3. Tooltip bug: fixed in ad55d36 (0.4.0 reliability correction)

**Result.** `HoverTip` (in `controls.slint`) is the one tooltip for `IconButton` and `ToolButton`. It is drawn in the
tree with no popup and no TouchArea, appears after 450 ms and hides instantly. Anchor size comes in as properties,
because a Slint component cannot read its parent. The header is raised (`z: 1`) so the Settings tip draws over the page.
Player transport tips sit above the bar, which clips. Real-pointer checks (vinput) in
`dev-artifacts/shadowless/audio-parity-20261211/ui`:
- The tip hides on leave, and the neighbour's hover works on the first motion.
- The first click on the next row's "Open" opens the player.
- Escape dismisses the tip, and navigating leaves no orphan tip.
- Gear and player tips are placed correctly.

A popup variant with `no-auto-close` was tried and rejected: it still swallowed the one motion event that closed it.

Original analysis:

- **Root cause.** The shared `IconButton` (`ui/controls.slint:82–106`) shows its tooltip with
  `PopupWindow.show()` after 500 ms of hover. The popup uses the default `close-policy` (close-on-click), and nothing
  closes it on hover-exit (only on click or `enabled` change). An open Slint popup takes the pointer: the parent's
  hover tracking stops and the next click goes to closing the popup. That is exactly "stays visible, hover actions
  dead until I click".
- **Scope.** 23 `IconButton` uses: dashboard 4 (Quick Edit, folder, trash, …), player 10, overlays 4, library 2,
  editor 1, lanes 1, shell 1. One shared fix covers all of them.
- **Working references in the same codebase.** `editor/tool-button.slint` has an in-tree tooltip: an opacity fade
  with no popup and no TouchArea, instant hide. `HelpIconButton` (`settings-controls.slint:25–32`) uses a popup with
  `no-auto-close` and closes on hover change. `AccentCheck` has an in-tree tooltip.
- **Fix (A0).** Extract one `HoverTip` used by `IconButton` and `ToolButton`: in-tree, `z`-raised, opacity 0→1 after
  a 400–500 ms delay, 0 ms hide (Emil: delayed in, instant out; no animation on the first appearance in a burst),
  without a TouchArea, so it can never intercept input. Dismiss it on hover loss, on click, on `enabled` change and
  on `Popups.close-gen` (Esc, page navigation, overlay hide/reopen). Risk: clipping by the clip list/Flickable for
  the last row. If clipping shows up in the repro, keep the PopupWindow with `close-policy: no-auto-close`, close on
  `!ta.has-hover`, and verify hover still updates while it is open.
- **Acceptance.** Reproduce first under `agent-gui` (hover Quick Edit 1 s, move to Trash: Trash highlights and the
  first click works). After the fix: the tooltip disappears ≤ 1 frame after leave, a press on a neighbour works
  first time, Esc/navigation/overlay hide closes it, and there is no stale tooltip after reopening the overlay. Same
  check on one player and one overlay IconButton.

## 4. Mixer UX target (owner concept 2026-12-11, image in chat)

One model, one source of truth (Ponytail):
- **Model = `AudioLayout` (the clip tag) + one classifier.** Drop `infer_group`; untagged clips go through
  `contracts` classification (moved or duplicated into `media` behind one function, because media has no contracts
  dependency; decide in A2). Player, Quick Editor and export all build rows from the same `Mixer` model
  (`playback_mix.rs`), and the editor's `Selection` reuses its grouping instead of re-deriving it.
- Groups Game, Chat, Music, Microphone, PC as cards: icon, name, "N tracks", chevron, mute / solo / ±gain. Children
  are indented with the app name + app icon (when the name matches a known app; otherwise the group icon) and an
  optional activity bar (decoded peak during playback, cheap; off when not playing).
- **Hide empty groups** in player/editor. Keep them in Settings (that is where you assign sources).
- **Honest labels.** Static whole-output track: "PC · all audio (mixed)" with an info hint ("this track contains
  every app; it cannot be split"). Dynamic remainder: "Other PC audio". Legacy untagged guess: a small "guessed from
  track names" note on the group. Never synthesize an app row that has no stream of its own (so "System sounds" in
  the concept exists only when the recorder wrote such a stream).
- Group gain/mute/solo compose with track levels as today (`Mixer::audible_tracks`). Export uses the same audible set.
- Capture configuration (Settings → Audio groups) uses the same group ids/icons/names (`FIXED`) and states per group
  whether it is "separate per app" or "combined".
- Design skills when building B1: ui-ux-pro-max (hierarchy/tokens), emil-design-eng (expand/collapse 150–200 ms
  ease-out, instant hover, no layout shift), and frontend-design for the Slint layout. ui-design targets
  React/Tailwind, so only its audit checklist applies.

## 5. Per-application audio parity (0.4.0 stable requirement, owner 2026-12-11): verified cause and correction

**Verified cause.** The RC9 owner profile reproduced it in the isolated lab (`e2e-capture` scenario 8):
1. The migration deferred `dynamicApplicationMode`, so `audio_routing` was unset (Auto).
2. Core's `DYNAMIC_AUDIO_DEFAULT` was `false`, so Auto resolved to Static.
3. A selected output device (migrated from 0.3 `output=`) independently forced Static as well.

The result was Mic + one "PC" track taken from the selected device's monitor only. Any app on another output
(default changed, headset, stream moved) was **silently missing**. 0.3's dynamic mode ignored the selected output and
captured every output per app. A second loss: the 0.3 app list held both "Discord" and "discord", which 0.4's
case-insensitive parser rejects, so **every** app choice (game flags for osu!, Fortnite, Rocket League…) was dropped.

**Correction** (branch `fix/040-app-audio-parity`: f8041b1, 1a0d946, 429e475, 2627a57; lab d0787b2, 648ebbb):
- Automatic routing = dynamic per-app capture, as in 0.3. A selected output no longer downgrades it; the note
  `DynamicAudioUsesAllOutputs` explains that per-app capture covers every output.
- Fallback to static happens only when the recorder lacks the dynamic contract or the spool is unusable. It is
  announced with a toast and a Settings line ("Per-app audio unavailable … one mixed PC track"). There is never a
  silent downgrade, and an explicit `dynamic` still refuses to start.
- Migration:
  - Case-duplicate app names merge instead of dropping the list.
  - An app with no inclusion entry is included, as 0.3 defaulted.
  - 0.3 `dynamicApplicationMode=false` (with the other modes off) becomes `audio_routing=static`.
- Editing groups lifts that static routing; the app has no routing control and static ignores groups.
- Profiles already migrated by RC builds (record v1) adopt the restored choices once (record v2), never overriding
  what RC applied or what the user has set since. Dry run on a copy of the owner profile: 31 app choices adopted
  (games flagged, "Shadowless player" excluded), routing stays automatic.

**Verification.** The workspace tests are green (core 262, adapter 50, app 111 with `layer`). Lab on the fix bundle
(fixed Core + app, RC9 engine): scenarios 1–9 all PASS. The owner-profile scenarios (7, 8, 9) use the real app
names osu!, WEBRTC VoiceEngine, discord, spotify and Zen, plus the mic, and cover:
- a second output, a default-output switch and a stream moved between devices;
- the browser joining and leaving, and the selected output unplugged and replugged (0 s dropout);
- the mic device removed and restored, and the voice stream restarting into its own track.

Every app is on its own track, "PC (other)" stays silent, no source is recorded on two tracks, and A/V sync and
continuity hold. Evidence: `dev-artifacts/shadowless/audio-parity-20261211/`.

**Remaining release risks.**
1. Physical validation on the owner's machine (Hyprland portal, real Discord call, real games, MCHOSE + YU7 devices).
   The lab uses null sinks and synthetic streams. It needs an isolated dev install (not RC9) and one real session.
2. ~~Static explicit groups with a selected output record grouped apps twice~~ **fixed in cabc02d**. The cause was
   wider than duplication. Any user who edits audio groups gets explicit routes, which never use dynamic mode. A
   selected output then turned isolation off, so PC became that device's whole monitor. Grouped apps were recorded
   twice, and ungrouped apps on another output were lost. Now per-app separation wins: PC is the `app-inverse:`
   remainder of every output, noted `DynamicAudioUsesAllOutputs`, as dynamic and 0.3 do.
3. `ipc::core::input` revocation test flaked once under full-suite load (passes 3/3 alone; untouched code). Watch
   it in CI.
4. Codex review #2 (2026-12-12, medium, read-only, 3.5 min), 8 findings, all verified against the code. 7 are
   fixed in ddfbf77:
   - (2) Recorder-side spool path over PATH_MAX: Core now refuses it, so Auto falls back to static.
   - (3) The supplement wrote static over 0.4 groups: it never does now.
   - (4) A group edit erased explicit dynamic: only static is lifted now.
   - (5) The supplement overrode 0.4 exclusions: they are kept now.
   - (6) A transient read failure completed the supplement: it retries now.
   - (7) Record v2 broke rollback: it stays version 1, marked by a `supplement` field.
   - (8) The notice promised absent tracks: the wording now follows the tracks that exist.

   (1) is kept by design: `node.virtual` playback streams are excluded from stems and from PC (other). This dates
   from the original dynamic patch (0002, the 0.3-era engine) and prevents loopback and effects chains (e.g.
   EasyEffects output) from being recorded twice. The cost: audio that reaches an output **only** through a virtual
   stream is not in the clip. Watch for it in the physical test.
6. Lab on the physical bundle (ddfbf77): 173 of 174 checks passed. The one failure was scenario 4 "recovered":
   0.6 s of silence on all stems at once. PipeWire logs show the lab's own source players missing 29 wakeups and
   underflowing at that moment (≈ 0.62 s, a host stall coinciding with a 24 GB `target/` deletion). The recorder
   faithfully recorded the silence its sources produced. Three reruns passed. Evidence:
   `audio-parity-20261211/physical-bundle-ddfbf77-lab/`.
5. Physical test bundle: `dev-artifacts/shadowless/physical-audio-ddfbf77/` (README = operator sheet). The new
   `./test.sh owner` runs on a read-only copy of the owner profile. Dry-run validated: the supplement adopted 31
   choices, routing is automatic, the selected MCHOSE is kept, there is no `output_root`, and the real
   `~/.config/Shadowless` checksums are unchanged.

## 6. Input overlay (keep approved design d3922ff)

Existing infrastructure to reuse, not rebuild: `crates/input` (evdev hotplug, access, recorder, sidecar schema 1,
timeline, layouts), already merged `duo/inacc-claude` (polkit access) and `vinput` harness. Mouse side buttons are
already mapped (`keymap.rs:86–87` BTN_SIDE/BTN_EXTRA → `mouse.back/forward`); the HUD needs to draw them per d3922ff.
Gap to verify: the Quick Editor export/trim copies the marker sidecar (`media/src/lib.rs:618`) but nothing handles
`<clip>.inputs.json`, so trimmed exports probably lose or misalign input → item C4.

## 7. Implementation sequence and acceptance

| # | item | type | acceptance | worker |
|---|---|---|---|---|
| A0 | Shared tooltip fix (§3) | defect | **done ad55d36** (vinput before/after; app tests) | Claude |
| A1 | Audio lab: owner's setup, Static+groups and Dynamic, Discord call + game + browser; ffprobe tags | verify V1/V2/D1 | table of streams per mode; WEBRTC routing confirmed | Claude (+1 Codex verify) |
| A2 | One classifier; player infers like the editor; remove `infer_group` | defect D2/D3 | same groups for a legacy clip in player, editor, export; EpicGamesLauncher ≠ Game; "Dynamic" ≠ Mic | Claude |
| A3 | Honest mixed/remainder labels; hide empty groups | defect D4 | static clip shows "all audio (mixed)"; no empty groups in player/editor | Claude |
| A4 | Per-app parity (§5), replaces the rejected "notice only" | defect D1 | **done on fix/040-app-audio-parity**; lab 1–9 PASS; physical check pending | Claude |
| B1 | Mixer redesign per §4 (player + editor share rows) | UX | concept parity; keyboard/AT labels; no new audio model | Claude; Codex review if quota |
| B2 | Settings Audio groups: same ids/icons/labels; explain selected-output duplication | UX | wording + one test | Claude |
| C1 | Overlay: automatic device discovery (no device lists) | roadmap | hotplug keyboard/mouse/gamepad picked up ≤ 2 s | Claude |
| C2 | One authorise/revoke flow | roadmap | 1 dialog, revoke removes the rule; no /dev/input fds when off | Claude |
| C3 | Independent toggles: record sidecar / live HUD / playback HUD; presets | roadmap | each toggle independent; preset round-trip | Claude |
| C4 | Sidecar trim/export sync | likely defect | trimmed export keeps input aligned ±1 frame | Claude |
| C5 | Side buttons in HUD (d3922ff geometry) | roadmap | vinput BTN_SIDE/EXTRA light up | Claude |
| M | `MAINTENANCE_PLAN_041.md` waves 1–5 | health | as written there | mixed |

Order: A0 → A1 → A2 → A3 → A4 → B1 → B2 → C1–C5 → M. A0 is independent and the smallest visible win; A1 comes
before A2–B1 because its results decide the model and the labels.

## 8. Workflow: Codex reserved, Claude-only by default (owner 2026-12-11)

**Codex budget (≈9 % weekly, may not renew).** Use it only for:
1. Independent verification of audio routing: one medium, read-only job on `1c3f653..fix/040-app-audio-parity`
   (adapter `resolve_audio`, supervisor spool fallback, migration supplement).
2. Critical verification before a release candidate.

Nothing else. Briefs are narrow, and results are written into repo docs. On failure or an empty result:
`/codex:status`, no retry, continue in Claude.

**Claude-only loop (existing mechanisms, no Duo rewrite):**

| step | how |
|---|---|
| Lead | Opus interactive: root cause (`systematic-debugging`), smallest fix (`ponytail`), TDD (`test-driven-development`) |
| Isolation | one branch per item off `dev/0.4.0-unified` in the `unified` worktree; `duo new <slug>` only when two writers truly run in parallel |
| Subagents | `Explore` for wide searches only; a Sonnet subagent for mechanical, file-owned edits only when it clearly saves time; never re-run analysis Opus did |
| Independent review | `/code-review` (medium) on each branch before merge, plus `security-review` for input access/permissions; the reviewer gets the diff, not the conversation; findings are verified before acting (`receiving-code-review`) |
| Regression | `cargo +stable test --workspace`, app tests with `--features layer`, `e2e-capture` scenarios relevant to the diff (audio: 1–9), `vinput` real-input UI checks |
| Integration | local `--no-ff` merge into `dev/0.4.0-unified` under the standing-merge conditions; no push except via `push-ci.sh` (CI mirror) when the owner approves |
| Cleanup | `duo clean --merged` (dry-run manifest) → owner/agent runs `--yes`; `duo gc`; drop own `target/*/incremental` when disk ≥ 80 % (after `agent-env inuse`) |

**Duo storage, implemented 2026-12-11 (P1 + P2; `~/.claude/scripts/duo`, backups `*.bak-20261211`):**
- `duo clean <slug>|--merged [--into REF] [--yes] [--delete-branches]`. A slug is removed only when both sides are
  clean: no running Codex job, not in use, not dirty, branch merged into the integration branch.
- It keeps branches by default, prints a dry-run manifest with size and reasons, and reports `df` before and after.
  It never forces and touches nothing outside `BASE_DIR`.
- The in-use check now **fails closed** when `agent-env` is missing. This was a latent fail-open, also present in
  `duo gc`, and is fixed there too.
- Hermetic suite: `duo-test-all` ALL PASSED (selftest 35, profiles 72, metrics 45, node suites).

Today's manifest:
- 1 removable slug (rc9fixrev, ~225 MiB); 8 kept (4 with one dirty file, 4 unmerged Codex branches).
- Duo slugs are no longer the space problem. 37 of the 43 GiB are the active `unified` worktree's own `target/`
  (app 25 GiB, workspace 12 GiB).
- Its incremental caches were dropped (6.6 GiB freed per `df`, disk 82 %).

**Why the active worktree grows (Sonnet subagent, measured 2026-12-12; first real delegation in this workflow).**
- **Cause.** Nothing was ever pruned. Cargo keeps every superseded hash: up to 17 variants per crate. Six app test
  binaries of 430–608 MB each carry full debuginfo, and incremental sessions reached 11 GB. The Slint compiler is
  linked into the app build script at 237 MB per variant.
- **Scale.** A clean app build is 4.7 GB. The 21 GB seen was accumulation.
- **Fix (51eb60f).**
  - Dev profile: `debug = "line-tables-only"` for our crates and no debuginfo for dependencies. Measured −47 %
    size and −13 % cold build time, and backtraces keep file:line.
  - `--profile debugging` restores full debuginfo for a debugger session.
  - The old trees were removed once: 6.8 GB freed, plus 6.6 GB of incremental caches the day before.
  - Steady state after a full test build: workspace `target/debug` 1.3 GB (was 11 GB), app 2.3 GB (was 21 GB).

**Remaining storage items (recorded, not implemented):**
- P3: print the clean hint after a merge.
- P4: disk admission at 85/90 %.
- P5: `gc --debug-only`.
- P6: engine build reuse.
- P7: `duo gc` prunes `target/*/incremental` on idle worktrees of any branch, and offers a deep reset of
  `target/debug/{deps,build,.fingerprint}` when deps exceeds 5 GB (dry-run first, `agent-env inuse` checked).
- P8: cap `target/x86_64-pc-windows-msvc` (1.6 GB) separately.
- `cargo clean gc` / `-Zgc` are nightly only, so they are not relied on.

**Subagent delegation pattern (validated 2026-12-12).**
- The Opus lead writes a self-contained brief: goal, exact paths, what not to touch, a measurement budget, a
  scratch dir, and a report format of at most 50 lines that marks measured vs estimated.
- A Sonnet `general-purpose` subagent runs in the background while Opus continues other work. Codex is never used
  for this kind of task.
- Opus verifies the claims that matter before acting. Here that was the profile shape (context7) and the effect,
  which the rebuild re-measures.
- Use it for measurement or research that is independent of the current edit. Do not use it for edits to files
  Opus is changing, or for repeating analysis.
