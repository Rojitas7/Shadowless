# Codex job briefs (durable copies)
Original session-scratchpad prompts for jobs that stopped on the Codex limit with partial uncommitted work in their duo worktrees (`../<slug>-codex`). Relaunch from these, continuing the existing diff.

`<slug>.resume.md` = the exact continuation prompt to launch (brief + "keep the partial diff" note):
`duo codex <slug> docs/migration/briefs/<slug>.resume.md --effort medium --allow-write` from this worktree,
core-recovery first, engine-fix3 only after core-recovery runs cleanly. A backup of each partial diff
(including untracked files) is kept in `~/.local/share/dev-artifacts/shadowless/codex-partials-2026-12-10/`.
