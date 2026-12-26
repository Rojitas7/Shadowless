# Claude Code instructions

`AGENTS.md` is the shared agent guide for Claude Code and Codex; read it first.

Always apply `docs/PRODUCT_PHILOSOPHY.md` (single source of truth): Shadowless
is install-once, zero-friction, user-comfort-first, safe and transparent,
compatible with its target systems (`docs/COMPATIBILITY.md`) and degrades
gracefully without touching saved preferences. Run its checklist before adding
or reviewing features. Do not copy its text here.

## Standing authorisation: Shadowless 0.4.0 DUO merges (owner, 2026-12-08)
Scope: ONLY Shadowless 0.4.0 / `dev/0.4.0-unified`. Local `--no-ff` merges of DUO branches into `dev/0.4.0-unified` need no per-merge confirmation when ALL hold: ownership respected; no unreviewed out-of-scope changes; relevant tests pass; a cross-review was done (`duo review`); no unresolved conflicts; history preserved; no known regressions; the DUO ledger is updated. Does NOT include: merges to main, force-push, tags, releases, sudo, privileged changes, real captures of the owner's desktop. All other restrictions stay (push only via `tools/ci/push-ci.sh` with a clean audit; no live-session interference).
