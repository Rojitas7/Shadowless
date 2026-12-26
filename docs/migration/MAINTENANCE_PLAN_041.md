# 0.4.1 maintenance execution plan (prepared 2026-12-11; NOT started)

Sources: CODE_HEALTH_040.md (a)/(b) with file:line evidence, RC9_PRODUCTION_MIGRATION_REVIEW.md deferred items,
APPIMAGE_ASSESSMENT_040.md, GSR_UPSTREAM_MAINTAINABILITY.md, findings of the 0.4.0 finalisation session.
Ponytail filter applied: an item is kept only if it removes a real defect, real duplication or a real maintenance
cost; "extract by ownership" items are ordered after the defects they make testable, and each is split into the
smallest independently shippable step. Performance items are in `docs/perf/INVESTIGATION_PLAN_042.md` (0.4.2).

Legend — Codex: **yes** (bounded, file-owned, mechanical or well-specified), **review** (Claude implements, one
independent Codex review), **no** (needs lab/owner/integration context). Risk: L/M/H regression risk.

## Wave 1 — small, independent, safe (one PR each; any order)

| # | change | files | why | benefit | risk | deps | tests | Codex |
|---|---|---|---|---|---|---|---|---|
| 1.1 | Merge identical evdev rescan branches | `crates/input/src/evdev.rs:269` | accidental duplication | one code path for hotplug | L | – | fake backend: debounce-only, retry-only, both due | yes |
| 1.2 | Move (not clone) library fields | `apps/shadowless-app/src/worker.rs:379–389` | accidental clones | less allocation, clearer | L | – | paginated library, game tag, Unicode nested path | yes |
| 1.3 | Drop unused `wayland-protocols-misc` from vinput | `tools/dev/vinput/Cargo.toml:7–11` + its lock | unused dependency | smaller QA graph | L | – | build + isolated pointer smoke | yes |
| 1.4 | Remove `Presence::is_empty` | `crates/core/src/presence.rs:88` | dead | – | L | – | Core Linux + MSVC check, presence tests | yes |
| 1.5 | Decide `ui_state` layout functions + gallery generation field (restore or delete) | `apps/shadowless-app/src/ui_state.rs:24–60`, `worker.rs:103`, `main.rs:369` | dead code warnings in the shipped build | zero-warning shipped build | L | owner: Quick Editor stays frozen → delete unless the layout is wanted | app suite, selftest | yes |
| 1.6 | Strip engine + input helper into `<output>.symbols` | `linux/packaging/build_appimage.py` `strip_symbols` | A3 | consistent symbols handling | L | – | packaging tests; `rc-verify` stripped check extended to `usr/engine`, `usr/libexec` | yes |
| 1.7 | PROVENANCE wording on live gain (0200/0303 vs deferred 0900) | `engines/gsr/PROVENANCE.md` | misleading for GPL readers | accuracy | L | – | doc only | yes |
| 1.8 | Test fixtures create private (0700) socket dirs explicitly | grep `tempfile::tempdir` users that connect via `client` | the 0.4.0 `core_gone` test hung for 75 min because a tempdir was not 0700 and the client correctly refused it; other tests may silently depend on umask | deterministic tests | L | – | every touched suite; add a loop bound to any retry-forever test | yes |

## Wave 2 — protocol and lifecycle defects (each needs a test written first)

| # | change | files | why | benefit | risk | deps | tests | Codex |
|---|---|---|---|---|---|---|---|---|
| 2.1 | **L4: Core alive without UI** — launcher waits for app readiness (it already waits for Core's socket) and Core quits or respawns the app when the resident app dies before subscribing | `crates/core/src/launcher.rs` (`start`, `Spawn::app`), `ipc/core.rs` subscribe path | partial start leaves an invisible Core; double-click then only toggles a dashboard nobody draws. Same family (Codex review of b1pkg): if the overlay spawn fails, the launch reports failure but Core and the app keep running and later launches never retry the overlay — roll back or retry the missing overlay under the launch lock | no "running but invisible" state | M | owner decision (respawn once vs quit) | launcher_tests: app that exits before subscribe; agent-gui `rc-verify` lifecycle | review |
| 2.2 | Overlay intent vs observed state (dirty-settings refusal after Core off) | `apps/shadowless-app/src/worker.rs:161–173,588–592,624–627,831`, `main.rs:300–304,1833–1847` | source finding: surface can stay shown while Core is off | correct Alt+Z state | M | – | dirty settings + hotkey + full queue; clean hide; portal cancel; feed loss | review |
| 2.3 | Stable rejection codes at the protocol seam (keep legacy text) | `crates/core/src/ipc/core.rs:1074–1077`, `crates/client/src/lib.rs:853–869`, `worker.rs:208–216,768–782,903–956` | app parses Rust `Debug` strings; busy is `WouldBlock` | robust errors, removes unescaping code | M | define support window for old Core | transport loss, busy, permanent failure, old Core | review |
| 2.4 | Gate the connected local-scan fallback on a missing capability | `worker.rs:362–388,985` | any rejected library command silently scans locally; `ok().flatten()` hides transport errors | no surprising library contents | M | 2.3 | rejected command, transport error, old Core | review |
| 2.5 | Bound queued app media work before spawning (coalesce replaceable work) | `worker.rs:666–730,757–782` | per-request threads, no admission for keyframes/previews | no thread pile-up on rapid selection | M | – | rapid selection, stalled FFmpeg, quit during export (quit-e2e A/B/P5) | review |
| 2.6 | L9 cold CLI parity: `--version`/`-v`, clear errors | `crates/core/src/launcher.rs` | 0.3 supported them | parity | L | – | launcher_tests | yes |
| 2.0 | **K10: diagnostics show a value only for numeric types**: `notice!` passes a placeholder value through only when the argument is a numeric type (compile time), never because its text looks like a number; strings stay `<…>` | `crates/diagnostics/src/lib.rs:104–111` (`safe_value`), the 20 production `notice!` sites | owner 2026-12-11: K10 accepted for RC9 only on the reviewed call sites; digit-only user strings are not inherently safe | structural guarantee, no per-site review | L | – | fail_closed.rs: a `String` of digits is hidden, a `u64` is shown; Core export tests | review |
| 2.7 | L3 legacy-instance guard (0.3 running beside 0.4) | launcher + legacy lock | race + one-way | no double capture | M | isolated coexistence test design | coexistence test in private session | no |

## Wave 3 — durability and migration robustness

| # | change | files | why | benefit | risk | deps | tests | Codex |
|---|---|---|---|---|---|---|---|---|
| 3.1 | Parent-directory barrier for settings, migration record, input sidecars, named exports | `crates/core/src/settings.rs:473–491,542–552`, `legacy_migration.rs:635–649`, `crates/input/src/recorder.rs:152–178`, `crates/media/src/lib.rs:1310–1335`, `stems.rs:68–72` | flush+rename without dir fsync (crash can lose the rename) | crash-safe prefs/migration | M | define how a post-rename dir-sync failure is reported | injected failure before/after rename, retry | review |
| 3.2 | S5 durable migration journal + changed legacy input | `legacy_migration.rs` | recovery covers interruption only with stable input | safe re-run | M | 3.1 | kill between steps; edit 0.3 file between runs | review |
| 3.3 | S6 legacy discovery diagnostics + unsupported encodings | `legacy_migration.rs` | silent skips | supportability | L | – | fixtures with bad encodings/paths | yes |
| 3.4 | L7 desktop/config staging ancestry + launcher log path validation | `launcher.rs`, autostart | unverified paths | no writes through symlinked dirs | M | – | symlinked autostart/log dirs | review |
| 3.5 | L8 login repair after moving the AppImage (Hyprland binds, effective login state) | autostart + `shortcuts_linux.rs` | stale `exec` after a move | shortcuts/autostart survive a move | M | – | moved AppImage in private session | no |

## Wave 4 — structure (only after waves 1–3; one extraction per PR, no behaviour change)

| # | change | files | why | benefit | risk | deps | tests | Codex |
|---|---|---|---|---|---|---|---|---|
| 4.1 | Move Core IPC transport/lifecycle **tests** out of `ipc/core.rs`, then extract one dispatch group at a time | `crates/core/src/ipc/core.rs` (2,377 lines, top fix count) | review cost, merge conflicts | smaller diffs per fix | M | 2.3 | full workspace + IPC ordering tests unchanged | yes (tests move), review (dispatch) |
| 4.2 | Split app `main.rs`/`worker.rs` by workflow around existing modules (settings, library/recovery first) | `apps/shadowless-app/src/main.rs`, `worker.rs` | 89/85-commit churn hotspots mixing workflows | locality | M | 2.2–2.5 | app suite + selftest + quit-e2e | review |
| 4.3 | Core spool: separate engine proof + receipts from discovery/lease | `crates/core/src/spool/mod.rs` | mixed responsibilities | testability | M | 3.1 | spool + recovery suites, power-loss boundaries | review |
| 4.4 | Replace timing sleeps in marker/chapter tests with injected position + explicit readiness | `crates/core/src/ipc/tests.rs:1007–1022,1173–1188` | flaky under load | deterministic CI | L | – | the tests themselves, under `stress` | yes |

## Wave 5 — packaging, engine and release plumbing

| # | change | why | risk | deps | Codex |
|---|---|---|---|---|---|
| 5.1 | **0.4 Linux release workflow** (CI builds the unified AppImage with `build_appimage.py --prebuilt`; today `linux-appimage-ci.yml`/`linux-release.yml` still build 0.3 Qt) | releases from CI, not a workstation | M | public updates stay off until the owner enables them | yes (workflow) + review |
| 5.2 | Retire legacy Qt/WPF build paths only after 5.1 and the Windows cutover (CODE_HEALTH (b)9) | 98k lines of legacy tree | M | 5.1, Windows W2–W7 | no |
| 5.3 | Regenerate the GSR series as ~8 topic patches with identical tree hash | cheaper upgrades | L (tree-hash gated) | engine freeze lifted | review |
| 5.4 | Minimal FFmpeg/libmpv build for the bundle (estimated 100–150 MB unpacked saved) | size | H (codec/playback coverage) | 5.1, playback matrix | no |
| 5.5 | Versioned engine log protocol + compiled parser fixture | fragile free-text contract | M | 5.3 | review |

## Execution notes

- One branch per wave item; Codex gets items marked **yes** with a brief naming the files/lines above, the tests, and
  "behaviour unchanged" as acceptance; max 2 concurrent, medium effort (high only for 2.1/3.1/3.2).
- Every item runs: focused tests → workspace suite → MSVC core check (`cargo check --target x86_64-pc-windows-msvc -p
  shadowless-core-proto --tests`) → `tools/dev/rc-verify` on a packaged build for anything touching launcher, app
  lifecycle, packaging or migration.
- Keep: IPC ordering, recovery transactions and leases, user consent, no-clobber, frozen Quick Editor, stock-engine
  degradation, migration aliases.
