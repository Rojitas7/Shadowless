# Monorepo and history-preserving integration plan (proposal, nothing executed)

Evidence: `INVENTORY.md` §2. `linux` and `windows` share only `main` (5f633f5). The Linux line carries an older copy of the Windows tree plus `linux/`. A dry-run `git merge-tree` reports 79 conflicts, none under `linux/`.

## Target

One trunk `main`, short-lived feature/fix branches, one `VERSION`, one roadmap/ledger/ADR set. Old branches and tags stay untouched as history until you approve retiring them.

## Layout: adapt, do not invent

Do not create empty crates. Keep the working trees where they are and add structure only when code exists:

```text
Shadowless/
├── src/Shadowless/      Windows WPF app (stays until a replacement shows parity)
├── native/              OBS bridge, process-audio source (stays)
├── linux/               Qt app, GSR engine, helpers, overlays (stays)
├── shared/              NEW first: data both apps already use (input layouts JSON, game catalog, i18n strings)
├── crates/              NEW only after the Phase 1 gate passes (core, ipc first)
├── packaging/{windows,linux}/   move later in a pure-rename commit
├── docs/{agent,migration}/      one roadmap, one ledger
└── .github/workflows/   one ci.yml with per-platform jobs (path filters), release-windows/release-linux kept separate
```

Moves (`linux/` → `platform/linux`, etc.) happen in a rename-only commit after integration, so `git log --follow` and blame survive.

## Integration procedure (to run only after you approve)

1. Integration branch `integration/0.4.0` from `windows` (fda5ccc). Decide first whether `hotfix/windows-audio-routing-fallback` (73e23de, 0.3.4 RC) lands before: recommended, it is a regression fix.
2. `git merge --no-ff --no-commit refs/heads/linux`. Single merge commit keeps both parents and all authorship.
3. Resolve by ownership, not by hunk:
   - `src/`, `native/`, `installer/`, `packaging/msix`, `tools/`: keep the `windows` side (`git checkout --ours`). The Linux copy is stale (`src/Captail/*` is the old name).
   - `linux/**`: Linux side verbatim (no conflicts expected).
   - `docs/**`, `CHANGELOG.md`, `README.md`: hand-merge, one section per platform; ROADMAP becomes the unified backlog already started in `duo/r2win-claude` (2bd1fb7).
   - `.github/workflows/*`: union; rename to `windows-*`/`linux-*` where they collide.
   - `site/`: Windows copy plus Linux download section.
4. Second merge: `dev/linux-0.3.8` (descends from `linux`).
5. Verify before any push: Windows `dotnet build`+QA tools on CI, Linux `linux/build.sh` suites, identical results to the pre-merge baselines. Both CI sets must be green from the same commit.
6. Tag only with your approval. Historical tags (`v0.1.0`…`v0.3.3`, `linux-v0.3.2`…`linux-v0.3.7`) are never moved.

## Versioning

One `VERSION` file read by both builds (csproj currently hard-codes `0.3.2` on `windows`: confirm how release injects the real version before relying on it). Release tags become `v0.4.0` for both; old `linux-v*` stays as history. Per-platform asset names carry the OS.

## Risks

- Update channels: both updaters match on tag/asset naming (`linux-v*` vs `v*`). Changing the scheme can strand installed 0.3.x clients. Keep the old tag patterns working until 0.4.0 is out; verify with `update-qa.yml` and `linux/tests/updates`.
- Workflow name collisions change required-status-check names; confirm branch protection.
- Windows `windows/` directory is a stale worktree (`windows-ci-check`); do not use it as the integration base.
