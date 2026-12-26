# Shadowless 0.4.0 code-health assessment

Reviewed unified commit `f334884` in `duo/health040-codex`. This is a read-only source review for Opus. Paths and line numbers refer
to that commit unless marked historical. Hotspot rankings are Opus’s snapshot at `2276fd9`. The Clippy logs and binary measurements
describe earlier builds. PowerShell was unavailable, so Git supplied the live revision and worktree status.

## Summary

| Area | Evidence | Disposition |
| --- | --- | --- |
| Core, app and worker | Core IPC leads the fix count (14). App main and Slint lead churn (89 and 85 commits). App main and worker mix distinct workflows. | Extract by ownership in 0.4.1. Preserve IPC ordering and the frozen editor. |
| Capture, settings and visibility | Capture has legitimate process-local projections. Visibility has a stale acknowledgement path. Settings already distinguish saved, draft and effective values. | Exercise visibility and reconnect at the protocol boundary in 0.4.1. |
| Recovery and filesystem | Recovery journals, leases and receipts justify most of the size. Simpler writers have inconsistent crash durability. | Preserve transactions. Specify durability by file class in 0.4.1. |
| Dead code and dependencies | 49 workspace, 31 app mpv and 31 app mpv+layer diagnostics. Two lexical dependency misses, one removal candidate. | Four small maintenance items below. |
| Wakeups and concurrency | App worker wakes every 30 ms, player every 100 ms and Core every 50 ms with a shutdown flag. Media dispatch spawns threads before app-side admission. | Fix ownership and backpressure in 0.4.1. Measure wakeups and I/O in 0.4.2. |
| Legacy and packaging | Three Linux bundle lockfiles. Unified Windows CI still consumes C# and legacy assets. Legacy Qt still has packaging workflows. | Keep working paths until replacement coverage exists. |
| GSR | Current series runs through 0413 (28 patches). Opus measured 12,313 patch-file lines through 0412. | Consolidate dependent fixups after the 0.4.0 engine freeze. |

## Evidence and counts

- [Hotspots](code-health/hotspots-raw.txt) and [binary footprint](code-health/footprint-raw.txt) are Opus’s supplied output, with
  local path prefixes elided in the footprint. The sizes of the six requested hotspots at the snapshot were 2,377 / 2,097 / 1,038 /
  1,699 / 1,470 / 700 lines for Core IPC, app main, worker, media recovery, Core spool and Slint, respectively.
- Reused Opus’s [workspace](code-health/clippy-workspace.txt), [mpv app](code-health/clippy-app.txt) and [shipped Linux mpv+layer
  app](code-health/clippy-app-shipped.txt) outputs. The workspace command was `cargo +stable clippy --workspace --all-targets -- -W
  clippy::all -W dead_code`. The app commands used `cargo +stable clippy --features mpv --all-targets` and `--features "mpv layer"
  --all-targets` from the app directory. Each row below counts diagnostic lines within its own run. The logs contain no command exit
  status or final build summary.
- [Dependency scan script](code-health/dependency-scan.py.txt) and [raw hits](code-health/dependency-scan.txt) cover 15 tracked
  manifests (14 packages and one virtual root) and 69 dependency declarations across regular, target, build and dev tables. 67
  declarations have Rust references and two have zero. The scan includes tests and comments, counts declarations independently and
  does not resolve feature activation or public consumers. Manual review below covers both misses. The source scan and document
  checks were run here. Build, Clippy, runtime and fault-injection evidence are inherited or proposed.

| Diagnostic kind | Workspace | App mpv | App mpv+layer |
| --- | ---: | ---: | ---: |
| Total | 49 | 31 | 31 |
| Dead-code diagnostics | 3 | 6 | 4 |
| Transmute missing type annotations | 0 | 13 | 13 |
| Large enum variants / complex type | 3 | 2 | 2 |
| Too many arguments / constant chunks | 10 | 0 | 0 |
| Unnecessary unsafe blocks | 0 | 2 | 2 |
| Identical branches / no-op replacement | 2 | 0 | 0 |
| Other simplification and test lints | 31 | 8 | 10 |

[Counts by exact diagnostic kind](code-health/clippy-counts.txt). The mpv-only `refuse_hide` and never-constructed variant warnings
are feature-specific, as confirmed by the shipped run and `apps/shadowless-app/src/main.rs:300,1843`. The four shipped app
diagnostics cover three unused layout functions and the unused gallery generation field. Opus’s ~85-line dead-code estimate includes
test-only layout helpers and manifest fields, so it is an upper bound on removable code. A workspace lint cannot establish that
unused exported methods have no external clients. Verify feature and consumer contracts before deleting public items.

## (a) 0.4.0 maintenance

1. **Merge the identical evdev rescan branches.** Accidental duplication at `crates/input/src/evdev.rs:269`. OR the two due
   predicates, then clear the debounce deadline and call `scan()` once. Preserve the retry calculation and simultaneous-deadline
   behavior. Risk is suppressed hotplug/retry recovery if either predicate changes. Exercise the existing fake backend with
   debounce-only, retry-only and both-due cases. The existing deadline logic is justified.
2. **Move library fields already owned by the app worker.** Accidental clones at `apps/shadowless-app/src/worker.rs:379–389`. Keep
   the path construction borrow, then move `c.game` and `c.name` into the same row. Risk is limited to initialization order and row
   mapping. Verify a paginated library with a game-tagged clip and a nested Unicode path produces the same app rows. Keep the cap and
   Core library behavior.
3. **Remove the unreferenced virtual-keyboard protocol declaration from the pointer-only QA tool.**
   `tools/dev/vinput/Cargo.toml:7–11` declares `wayland-protocols-misc`, while `tools/dev/vinput/src/main.rs:1,6,23` uses the wlr
   virtual pointer. Delete only that declaration and regenerate its own lockfile without upgrading unrelated dependencies. Risk is a
   protocol feature supplied only through that crate. Build and check the resulting lockfile, then run the existing isolated pointer
   smoke. The test helper and its isolation are justified.
4. **Drop the unused private presence helper.** Remove `Presence::is_empty` at `crates/core/src/presence.rs:88` after the existing
   call-site search. The module is internal to Core. Risk is an omitted target-specific caller. Check Core on Linux and MSVC and run
   the existing presence tests. Leave the operational presence state intact.

**Closed maintenance findings.** `dd3d872` removed the ignored non-root Core release profile and added Linux bundle stripping with
sibling symbol files and GNU debuglinks (historical `crates/core/Cargo.toml:45–49`, `tools/dev/build-dev-linux.sh:17–22`). Historical
bytes were 9,441,288 → 6,943,568 (Core) and 54,186,096 → 37,185,936 (app) when stripped. The fix commit reports separate same-build
symbolization and startup checks. Keep the current Cargo defaults at both the workspace root and the app root. Moving `panic =
"abort"` to either root would let a worker panic kill its process and bypass unwind cleanup. Core joins workers during shutdown
(`crates/core/src/ipc/core.rs:613–630`) and recovery tests exercise unwind boundaries
(`crates/media/src/recovery/spool/tests.rs:59,187`). No production Core `catch_unwind` was found. Keep `opt-level = 3` as the release
default and keep LTO changes behind a measured build/runtime comparison. Package-time stripping retains symbol files, while Cargo
stripping would discard the information before this split. Production AppImage routing remains B1. The standalone overlay already has
its own `opt-level = 3` and ThinLTO (`apps/overlay-layer/Cargo.toml:14–16`).

**Closed privacy and test findings.** `302f700` fixed the space-containing path leak and `0867785` added structured redaction.
`9281445` put fake Core recording before its reply. `6b06c55` drains the quit acknowledgement writer with a 2 s bound. `b7c641d`
repaired the Windows test compile. All six commits are ancestors of the reviewed HEAD. The historical CPU-load flakes occurred before
these fixes. The quit fix commit reports 317 stress runs with zero failures and adds a slow-writer regression. The remaining
same-directory `flock` test race was avoided by separate temporary folders (`crates/core/src/serve_unix_tests.rs:470–481`).
Production takes a lifetime lease.

## (b) 0.4.1 structural

1. **Separate Core dispatch from capture transition effects.** `crates/core/src/ipc/core.rs:152,512,576,664,886,1351,1740` combines
   transport, settings, lifecycle, command routing, fan-out and large in-file suites. The single Core event loop is justified.
   Dispatch and transition-side effects are the accidental coupling. Move IPC transport and lifecycle test modules first. Extract one
   self-contained dispatch or publication group at a time. `crates/contracts/src/supervisor.rs:263,658` owns session and restart
   policy, `crates/gsr-adapter/src/backend.rs:702–755` owns engine I/O, Core projects replay/recording and simultaneous-recording
   events, and `crates/client/src/event.rs:74–94` decodes/deduplicates legacy frames.
   `apps/shadowless-app/src/worker.rs:328–344,542–551` seeds and updates the view from the overlay feed.
   `apps/shadowless-app/src/model.rs:38–64` is display state. The fragile part is positional seeding from two overlay frames and two
   feeds with separate delivery order. Consider a versioned capture snapshot and one event source after mixed-version compatibility
   is specified. Cover replay+record, pause, crash/restart and reconnect with lost frames.
2. **Give the overlay worker an acknowledged intent and observed Core state.** Core can toggle interaction and ask the UI to follow
   (`crates/core/src/ipc/core.rs:853–862,1569–1575`). The layer UI can refuse a hide to preserve draft settings and request `true`
   again (`apps/shadowless-app/src/main.rs:300–304,1833–1847`). The worker compares that wish to its previous successful outbound
   value, even after receiving a different Core event. `OverlayOpen` and `OverlayClosed` only wake the loop
   (`apps/shadowless-app/src/worker.rs:161–173,588–592,624–627,831`). Source trace: a prior acknowledged show, then Core off, then
   dirty-settings refusal can leave the surface shown and Core off. This sequence is a source finding pending runtime confirmation.
   Distinguish the latest UI intent from observed visibility and reconcile a fresh refusal even for a repeated value. Preserve native
   picker/portal hides, reconnect and coalescing. Test dirty settings + hotkey + full command queue, then clean hide, then portal
   cancellation and feed loss.
3. **Split app composition by workflow while retaining the existing Slint pages.**
   `apps/shadowless-app/src/main.rs:286,500,857,1404,1912` mixes rendering projections, settings, callback dispatch, library and
   quit. `apps/shadowless-app/src/worker.rs:364,467,517,627–899` mixes session transport, compatibility, settings, recovery, capture
   dispatch and editor jobs. Extract settings and library/recovery command groups around their existing modules first.
   `apps/shadowless-app/ui/main.slint:19,240,397–445` has a cohesive shell, shared state, and substantial per-page property/callback
   forwarding. Reduce repeated plumbing only where a page can own the values. Core owns saved settings
   (`crates/core/src/ipc/core.rs:512–559`), the app owns draft/committed projections (`apps/shadowless-app/src/main.rs:500–511`), and
   effective engine settings can legitimately differ. A presence change is applied before persistence at Core IPC lines 523–549.
   Exercise save failures and reconnect before changing write order, including the platform-specific autostart transaction.
4. **Make compatibility and rejections explicit at the protocol seam.** The app’s startup/offline scan is useful. The connected
   fallback can also silently scan the local launch path on any rejected library command, and `clips_dir().ok().flatten()` discards
   transport errors (`apps/shadowless-app/src/worker.rs:362–388,985`). Gate the connected fallback on an explicit missing capability
   once the support window is agreed. Core serializes some backend errors as Rust Debug, Client tags busy as `WouldBlock`, and the
   app unescapes Debug strings and repeats busy predicates (`crates/core/src/ipc/core.rs:1074–1077`,
   `crates/client/src/lib.rs:853–869`, `apps/shadowless-app/src/worker.rs:208–216,768–782,903–956`). Add stable rejection codes
   through existing client parsing while retaining legacy text. Preserve the differing cancellation/backoff semantics and errors that
   trigger reconnection. Test transport loss, busy, permanent validation failures and old Core. Keep migration aliases and
   stock-engine capability degradation where supported.
5. **Keep one recovery owner per artifact, tighten separation inside each.** `crates/media/src/recovery.rs:244,406,572,873,1302` is
   largely cohesive replacement/history/restore state, with reconciliation and platform operations already split in part. Core spool
   mixes discovery/lease, engine proof, finalization and deletion
   (`crates/core/src/spool/mod.rs:108,160,362,739,955,1107,1315,1362`). Segment engine proof plus receipt handling from discovery
   first. Core spool decides whether engine inputs may be discarded, the media store tracks recoverable user versions, and the app
   fetches pages plus usage into a view (`apps/shadowless-app/src/worker.rs:471–489`). Store locks are deliberately held over staged
   I/O and publish checks (`crates/media/src/recovery.rs:502,572–613,1302`), as are spool leases over file verification. Maintain
   those guards. Spool-page snapshots already copy the Arc under a short lock for lookup, then serialize under a second lock
   (`crates/core/src/ipc/recovery.rs:224–277`). Move serialization outside the cache lock if profiling or contention warrants it.
   Keep snapshot stability, cleanup proofs, no-clobber and the user’s delete confirmation.
6. **Name publication guarantees by artifact.** Spool does file flush, rename and parent flush under a directory handle
   (`crates/core/src/spool/disk.rs:128–143`). Recovery index does the same on Unix and uses write-through moves on Windows
   (`crates/media/src/recovery.rs:866–879`, `crates/media/src/recovery/platform.rs:105,243–269`). Settings, migration records and
   input sidecars flush file then rename without an explicit parent barrier (`crates/core/src/settings.rs:473–491,542–552`,
   `crates/core/src/legacy_migration.rs:635–649`, `crates/input/src/recorder.rs:152–178`). Ordinary named clip exports have the same
   namespace durability gap (`crates/media/src/lib.rs:1310–1335`, `crates/media/src/stems.rs:68–72`). Marker append illustrates file
   and directory sync on creation (`crates/media/src/markers.rs:94–110`). The distinct replace/no-clobber/append operations and
   ACL/identity checks are justified. Fix the missing barriers in order of impact, starting with preferences and migration state.
   Define how callers report a directory sync failure after rename already committed. Test injected failures before rename, after
   rename, and on retry. Avoid a universal writer that conflates these contracts.
7. **Bound queued media work before spawning.** Core uses one active slot per media kind and rejects overload before starting a
   thread (`crates/core/src/ipc/media.rs:366–427`). App workers start per request, with 50 ms slot sleeps after spawning and no
   equivalent admission on keyframes or recovery previews (`apps/shadowless-app/src/worker.rs:666–730,757–782`). The outbox mutex
   protects ownership transfer, then publication occurs after guard release (line 554). Core IPC uses two threads per connection,
   bounded output, and slow-client eviction rather than blocking the dispatcher (`crates/core/src/ipc/core.rs:152–189,1578–1595`).
   Keep those isolation properties. Coalesce replaceable app work before starting it and keep export/restore completion delivery
   reliable. Foreground commands currently serialize behind synchronous refreshes and busy retries. Test rapid selection, stalled
   FFmpeg, control feed loss, reconnect and quit with active exports. Consider connection limits only with observed fan-out or
   resource pressure.
8. **Reduce timing assumptions where deterministic observability exists.** Core marker IPC tests use 150/20 ms sleeps and a 140 ms
   upper bound on active time, and a chapter integration test waits 170/30 ms (`crates/core/src/ipc/tests.rs:1007–1022,1173–1188`).
   Inject backend position for the pause contract, keep the real remux/chapter test with explicit readiness and output assertions.
   App `--selftest` operates real IPC and Slint bindings over a mock backend (`apps/shadowless-app/src/selftest.rs:33–55`). It cannot
   validate OBS/GSR finalization or Wayland presentation. GSR source-string tests (`engines/gsr/tests/test_engine_contract.py:11–29`)
   are useful tripwires but cannot show a working contract. Favor the binary `--info` check (line 30), compiled fixture behavior
   (`engines/gsr/tests/test_dynamic_audio.py:15,369,515`), and external playback/packet checks. Keep recovery power-loss boundary
   assertions (`crates/media/src/recovery/tests.rs:60–110`). Opus’s x264 167 ms freeze predates 0410 and lacks recorder vs
   compositor/player attribution. Preserve a source-side frame-time trace in the next lab run before assigning a fix.
9. **Retire legacy deployment paths only after cutover.** Opus counted 38,047 lines under `src/` and 60,256 under `linux/`.
   `src/Shadowless.Engine` and `src/Shadowless.EngineHost` are still built and exercised by unified Windows CI
   (`.github/workflows/unified-ci.yml:190–224`). The old WPF app still feeds legacy CI/release/Store restore and QA references
   (`.github/workflows/ci.yml:61–68`, `.github/workflows/release.yml:156`, `.github/workflows/store-release.yml:80`,
   `tools/ExportMatrixQa/ExportMatrixQa.csproj:10`). Its game catalog is used by both bundles (`tools/dev/build-dev-linux.sh:24`,
   `.github/workflows/unified-ci.yml:247`). Qt’s tree is built/packaged by current legacy workflows
   (`.github/workflows/linux-{appimage-ci,release}.yml:58,69`, respectively). Track each entry point through the cutover and archive
   obsolete release/QA material only when newer coverage is operational. Migration reads installed formats, so source retirement and
   compatibility support are separate decisions.
10. **Consolidate narrowly scoped GSR follow-ups, with identical tree as the gate.** `engines/gsr/build.sh:12–23` verifies the
   upstream tag/commit and applies patches in order. Main rebase risk is overlapping edits in recorder and PipeWire paths, especially
   0002/0101/0300/0402 and 0406–0413. Start with 0403+0404’s adjacent inventory/summary framing fix and 0412+0413’s save
   fence/channel-coverage evolution, preserving attribution and the individual regressions. Fold 0007 into 0004 and 0006 into 0005
   when regenerating the early parent/spool capabilities group, if intervening patches still apply. Keep 0406+0407 as a candidate
   replay-publication unit after checking it is separable from outage retention. Keep 0408 microphone buffering distinct and 0410
   startup / 0411 departure independently diagnosable. Apply old and candidate series separately to the same pinned upstream and
   compare tree IDs, then exercise compiled tests and real NVENC/x264 save/stop/replay and failure scenarios. Preserve all validation
   and provenance. No engine rebase or patch application was run for this review.

## (c) 0.4.2 performance

1. **Measure idle wakeups and blocked foreground latency.** `apps/shadowless-app/src/worker.rs:12–13,541–627` uses a 30 ms multiplex
   poll (~33 idle wakeups/s) and 1 s reconnect park. `apps/shadowless-app/src/player.rs:738–760` pumps every 100 ms even off the
   player/editor pages, and currently owns navigation stop and render-context repair. Test a wake-driven worker and restrict the
   player timer after moving that cleanup to reliable transitions. System-page polling is 3 s / 500 ms while updating and gated to
   the two settings panels (`apps/shadowless-app/ui/main.slint:239–245`). Pending editor probes retry at 100 ms and debounces are 180
   / 120 ms (`apps/shadowless-app/src/main.rs:946–965,1002,1025`). Core uses an idle 50 ms interruptible wait because shutdown
   handlers set an atomic, plus real deadlines for other work (`crates/core/src/ipc/core.rs:664–694`). Audio discovery is gated by
   capture/visibility and backs off 5 s → 15 s (`crates/core/src/ipc/core.rs:809–823`,
   `crates/core/src/audio_watch.rs:10–12,146–148`). The Windows console-close callback checks completion every 20 ms for up to 4 s
   during shutdown (`crates/core/src/ipc/windows.rs:238–245`). The engine adapter checks events every 25 ms during a session
   (`crates/gsr-adapter/src/backend.rs:709–755`). Measure wakeups, CPU and delivery latency for hidden, dashboard, editor, idle Core
   and active capture before consolidating timers. Preserve signal/console shutdown deadlines and cancellation.
2. **Measure duplicate metadata and real file copies separately.** Recovery list builds/clones a full index view, usage calls list
   again, and the app paginates before asking for usage (`crates/media/src/recovery.rs:313–335,359–365`,
   `crates/core/src/ipc/recovery.rs:138–155`, `apps/shadowless-app/src/worker.rs:471–489`). Spool list bounds frame size by
   reserializing each growing candidate prefix (`crates/core/src/ipc/recovery.rs:239–266`). These are accidental work at large
   library sizes. A consistent snapshot can share counts and bounded, once-encoded rows. Media fallback copies allocate one 1 MiB
   buffer per copy with cancellation per chunk and final sync (`crates/media/src/recovery.rs:1427–1442`,
   `crates/media/src/recovery/spool.rs:839–863`). Handle-relative reads and verified backups are justified. Compare same- and
   cross-filesystem replacement, ENOSPC, cancellation and restart. Spool descriptor clones at `crates/core/src/spool/mod.rs:698–701`
   do not copy media bytes. Prioritize FFmpeg remux I/O and replay snapshot lifetime over these metadata clones. Retaining the
   snapshot through live eviction is an engine invariant
   (`engines/gsr/patches/0407-Finalize-replay-validation-before-publication.patch:269`,
   `engines/gsr/tests/test_dynamic_audio.py:369`).
3. **Attribute active audio cliff costs.** Save-time graph fences protect route validity, and background checkpoints advance the last
   verified healthy watermark (`engines/gsr/patches/0412-pipewire-save-route-integrity.patch:487–505`). The discovery loop schedules
   a 100 ms cadence (`engines/gsr/patches/0409-Preserve-dynamic-audio-across-drains-and-route-outages.patch:527`). Opus reports about
   10 PipeWire round trips/s in the measured configuration. 0413 already suppresses checkpoints without an eligible watermark
   (`engines/gsr/patches/0413-pipewire-route-coverage-followup.patch:157–169`). Attribute round trips by active route state and
   measure save latency before changing checkpoint cadence. Validate short outages, late startup, port/side mapping churn, pauses and
   replay across eviction using saved packet coverage.

## (d) Justified, leave alone in 0.4.0

- **Separate lockfiles isolate graphs.** The Linux bundle builds workspace Core, app and overlay-layer separately
  (`tools/dev/build-dev-linux.sh:8–15`). Historical locked packages were 98, 542 and 508, respectively. There are also four tracked
  locks for overlay-win, Slint prototype, o5-shots and vinput. Package totals include platform and optional graph entries. Keep the
  lean headless build independent. Profile Slint build/cache costs and assess alignment only with a release-build comparison. App
  `wayland-backend` has zero lexical hits because it activates `client_system` for the Linux `layer` build
  (`apps/shadowless-app/Cargo.toml:14,38`). Keep it. The testing backend also serves the shipped `--selftest` command
  (`apps/shadowless-app/src/selftest.rs:2,16`).
- **Journal and compatibility checks carry behavior.** Keep manifest shape validation despite unused field warnings
  (`crates/core/src/spool/manifest.rs:13,29`), lease ownership, original identity, retained backup, migration guards, stock-engine
  fallback and user consent. Neither the file size nor older journal coverage justifies removing checks for data that may still
  exist.
- **Frozen Quick Editor.** The `ui_state` layout persistence functions and gallery generation warning are real
  (`apps/shadowless-app/src/ui_state.rs:24–60`, `apps/shadowless-app/src/worker.rs:103`, `apps/shadowless-app/src/main.rs:369`).
  Decide in 0.4.1 whether to restore or remove the layout and whether to consume or delete the generation field. The current identity
  key is name+tag. Avoid broad mechanical lint edits in tested platform-specific media code, especially same-type stat casts and
  libmpv FFI annotations.
