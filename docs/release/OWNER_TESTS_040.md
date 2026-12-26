# Owner tests for 0.4.0 (2026-12-12)

Only what cannot be verified without your hardware. Already passed and **not** repeated: RC9 session A #2 + targeted
runs (P1, P3, P5, P6, first-launch picker, migration, storage path, admin-dialog input suspension, HUD opacity,
shortcut recovery, XDG-only login) and session B (grant/revoke/restore).

## Linux — step 1: per-app audio (≈20 min) — required before the merge
Bundle `~/.local/share/dev-artifacts/shadowless/physical-audio-ddfbf77/` (same code as the release branch head; no
code change since `ddfbf77`). It runs on a **copy** of your profile; RC9 and `~/.config/Shadowless` are untouched.
Follow its `README.md`: quit RC9 → `./test.sh owner` → `./test.sh start` → checklist 1–6 → `./test.sh stop` →
`(cd runs/current && sha256sum -c source-profile.sha256)`. Watch especially: no app missing after the output switch
and replug, nothing playing twice, Discord voice on its own track. Known by design: audio that reaches an output only
through a virtual stream (`node.virtual`, e.g. EasyEffects) is not recorded per app — tell me if you rely on that.
Send `runs/current/logs/`, `./test.sh status` and any bad clip.

## Linux — step 2: release AppImage smoke (≈5 min) — after the merge and the final build
I build the final AppImage from the merged commit and run `rc-verify --capture` + the 0.3 upgrade check on it.
You then replace RC9 (procedure and rollback: `docs/migration/PERSONAL_DEPLOY_RC9.md`, same file name):
1. Start from the menu/launcher; Alt+Z opens the dashboard over a game; Escape closes it.
2. Save one replay with your shortcut; open it in the Media Player; play 5 s with sound.
3. Log out and back in: exactly one Shadowless running (`pgrep -c shadowless-core` → 1), replay on.

## Windows — only if you have a Windows PC available (see `docs/release/WINDOWS_OWNER_TESTS_040.md`, written when
the Windows package exists). Without native Windows evidence the Windows 0.4.0 package is **not** released.
