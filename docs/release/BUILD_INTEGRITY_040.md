# 0.4.0 build integrity (2026-12-12)

## Finding: shared Cargo target served stale test binaries
Several overnight test runs used one `CARGO_TARGET_DIR` (`unified/target`) for different DUO worktrees. Cargo's
dep-info for workspace crates stores **relative** paths (`crates/core/src/lib.rs`) and the artifact hash does not
include the worktree location, so in worktree B cargo compares B's file times with an artifact built from worktree A
and can treat A's binary as fresh. Seen once: new migration tests in `duo/winfixm-codex` did not appear until a source
file was touched.

Possibly affected (evidence superseded below): every run with `CARGO_TARGET_DIR=unified/target` outside the
`unified` worktree, i.e. the winaudio, winfixl and winfixm verifications and the `rel/0.4.0-preview` gate runs.
Not affected: release AppImages. `tools/release/linux/build-release.sh` builds in the checkout's own `target/`, and
each app binary embeds its commit (`v0.4.0 · <commit>`), which matched every time.

Fix (owner 2026-12-12): each checkout builds in its own `target/` (Cargo's default; nothing in DUO or the repo sets
a shared one: the sharing came from ad-hoc `CARGO_TARGET_DIR=…` commands). Regression protection:
- `crates/contracts/build.rs` (built by the workspace, app, release and CI builds) fails the build when the target
  directory is outside the checkout; `tools/dev/test_target_guard.py` checks that (env var and `--target-dir`).
- `crates/core` unit tests include `checkout_guard`: a test binary reused from another checkout fails it.
- Remaining gap, documented: the build guard only re-runs when `CARGO_TARGET_DIR` changes, so a target inside
  checkout A used from B with the same env value is caught by `checkout_guard`, not at build time.
Build profiles are unchanged (`dev` line tables, deps without debuginfo).

## Clean verification (replaces the affected evidence)
Fresh detached checkout of `994374e` in `~/.cache/agent-scratch/20261212-clean/src`, own `target/` dirs,
`CARGO_TARGET_DIR` unset, engine rebuilt from `engines/gsr` (pinned upstream 6.2.1 + patch series). Scripts and logs:
`~/.local/share/dev-artifacts/shadowless/rc10-clean-994374e/` (`run.sh`, `run2.sh`, `logs/`, `INTEGRITY-RESULTS.txt`).

| Check | Result |
|---|---|
| commit / dirty tree | `994374ed13b2…` / 0 changes |
| Cargo.lock sha256 | `07a66510231512aed1b2727d1dccdc1a6d2fc85fe684f5659839cfa55fd6fade` |
| toolchain | rustc 1.99.1 (58cf8f9c3 2026-10-13), meson 1.12.1 (archived venv) |
| workspace tests | 550 passed, 0 failed |
| app (`--features layer`) / overlay-layer / overlay-win | 112/0, 6/0, 3/0 |
| MSVC check: workspace `--tests`, app `mpv,production`, overlay-win | all rc=0 |
| python: windows-kit, release/windows, release/linux, linux/tests/packaging | all OK (packaging: 1 skipped) |
| dotnet EngineHost Release build / `--qa-protocol` (fake engine) | 0 warnings / PASS |
| engine patched source tree | `6addaec99ce32443c85fe3f4c58cecebb5d323aa` (= licence audit's independent check) |
| engine binary | `73f9c285…6364` (earlier prebuilt `201fd0ae…`: same tree, not bit-reproducible) |
| release AppImage | `0a752386c4c9173dbeedea131eea3a94a6aa3ec009107873a71e48868a14d2a0`, app label `v0.4.0 · 994374e` |
| rc-verify `--capture` (private sway) / upgrade-from-0.3 (isolated HOME) | 13/13 / 9/9 |

Binary sha256s: `INTEGRITY-RESULTS.txt` (`bin_*`). Not reproducible bit-for-bit: Rust and the engine embed build
paths; `gsr-source.tar.gz` embeds `git am` commit times (same tree). Making these reproducible
(`--remap-path-prefix`, fixed `GIT_COMMITTER_DATE`) is a 0.4.x follow-up; the release uses this recorded build or a
recorded rebuild from the release commit.

Commits after `994374e` on `rel/0.4.0-preview` are docs and licence files only (`git diff --stat 994374e`). The
licence texts ship inside the AppImage, so the release build is made again from the final commit with the same
script.

## Final candidate `b295381` (2026-12-12, supersedes the `994374e` image)
Fresh checkout, own targets, engine rebuilt from `engines/gsr` and re-verified by `build-release.sh` (binary and
source tarball against `ENGINE-BUILD.txt` and this checkout's patch series), packaged notices checked against the
inventory (237 rows, 0 mismatches; the `994374e` image fails this gate: pre-audit notices, stale GSR digest).
Rust/python/dotnet suites ran at `31af0de` (551/0, 112/0, 6/0, 3/0, MSVC x3, python, dotnet 0 warnings + qa); the
commits up to `b295381` change no Rust, lockfile, engine patch or helper source; `tools/ci` and
`tools/release/linux` suites re-ran OK at `b295381`.

| Artifact | sha256 |
|---|---|
| `Shadowless-0.4.0-linux-x86_64.AppImage` (label `v0.4.0 · b295381`) | `aec31ad258bd2ee3350ca1016dad215a188b14807d901f50937d54c323a098a5` |
| engine `gpu-screen-recorder` (tree `6addaec`) | `73f9c285fba5aaeaab52812d570941697ecbb3d756d11811ad905448588e6364` |
| engine source `gsr-source.tar.gz` (reproducible; patches 0001-0416, tree `33c24447`, RC14) | `82f13e14200d69786e7d9a7e3800066c703dc5412d84f641bf90b503e14098da` |
| core / overlay (identical to the `31af0de` build from another path) | `cc04c4d4…` / `92cf5bf6…` |

rc-verify `--capture` 13/13, upgrade-from-0.3 9/9. Archive: `dev-artifacts/shadowless/rc11-b295381/`. The engine
binary rebuilt bit-identically in two checkouts at different paths, as did core and overlay.

## RC17 Windows build provenance
The RC17 Windows x64 Portable ZIP and Setup EXE were produced via the Linux cross-build pipeline (`tools/release/windows/linux-cross/`) from clean commit `693f64f`. Both the staged tree and Portable ZIP passed `tools/release/windows/check_package.py`, with the reused third-party payload (OBS 32.2.2, FFmpeg n9.1, mpv `git-bcde6b93cc`) byte-identical to CI run `49143034907`. The Setup EXE was compiled with Inno Setup 7.1.0 under an isolated Wine prefix; Windows runtime smoke tests (`Test-InstalledRelease04.ps1`, `Test-QuickEditor04.ps1`) were not run on Linux and still require a Windows host.
