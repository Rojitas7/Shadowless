# Migration to one trunk (state 2026-12-07)

**Branch:** `dev/0.4.0-unified` (local, not pushed). Merge parents: Windows line `windows` ⊂ hotfix ⊂ vcruntime (ba0076f), Linux `dev/linux-0.3.8` (023bb25), `duo/u040a-*`, `duo/u040b-*`, `duo/u040c-*`. `main` untouched. Reversal: every earlier ref is unchanged; snapshot `~/.local/share/shadowless-backups/refs-before-unified-20261207.txt` + bundle `shadowless-all-20261207.bundle`; to abandon, delete only this branch/worktree after the owner agrees.

## Layout now
- `crates/` — shared Rust workspace (std-only): `core` (headless core prototype + mock engine + IPC), `contracts` (Capabilities, typed errors, state machine, AudioPlan degradation, Supervisor), `gsr-adapter` (GSR JSON-lines control, fake GSR, 15 tests). Root `Cargo.toml` is the workspace; `cargo test --offline` passes (25 tests).
- `apps/overlay-layer/` — separate-process overlay (Slint software renderer + wlr-layer-shell), own manifest.
- `tools/perms-fixtures/` — Python fixtures + negative tests for the privileged-helper design (22 tests; never touches the real system).
- `prototypes/` — UI comparison (`ui-qt` w/ vendored MpvQt, `ui-slint`) and `bench/` harness. Kept as reference; not shipped.
- Unchanged working trees: `src/` + `native/` (Windows WPF/C#/libobs), `linux/` (Qt/GSR). `docs/platform-linux/` keeps the Linux docs verbatim and **still needs a hand merge** into the root docs (README, CHANGELOG, ROADMAP, THIRD_PARTY_NOTICES, DEPENDENCY_AUDIT, FEATURES, RELEASING…): do it after the UI decision, file by file, preserving both histories.
- Paths cited in older docs (`prototypes/core|contracts|gsr-adapter|overlay|perms`) moved as above.

## Not done / next
UI framework decision (see BENCHMARKS), extracting the Windows engine host (ADR 0009), CI for the Rust workspace, SPDX headers for the licence change (ADR 0008), docs hand merge, `build.sh`/Windows CI verification of the unified tree (Windows only via CI; nothing pushed).
