# ScreenCast portal restore tokens — persistence, restarts, per-compositor limits (2026-12-07)
Goal (owner): no recurring authorisation prompt, including after restarting Shadowless. **Validation level: source-confirmed + web-reported only. No portal call, capture, picker or token was exercised on any real session (owner has not authorised it).**

## Confirmed in our tree (GSR 6.1.7, file:line)
- Spec facts (flatpak xdg-desktop-portal ScreenCast docs, interface v4+): `persist_mode` 0 none / 1 while app runs / 2 until revoked; `restore_token` returned by `Start`; **tokens are specified as single-use, but the real stack tested in `PORTAL_RESTORE_RESULTS.md` (portal 1.22.1 + xdph 1.5.0) kept the same token valid** — each restored session returns a NEW token that must replace the old one; a token that cannot be restored is ignored and the user is prompted; token data is vendor-private (GNOME/KDE/…), not portable between backends.
- GSR requests `persist_mode=2` and sends the saved token in `SelectSources` (`src/dbus.c:685-710`); if `SelectSources` with a token fails it retries **without** it (so a bad token silently becomes a prompt). The token returned by `Start` is parsed at `dbus.c:819-838` and saved by `capture/portal.c:121-150,192,220` to `$XDG_CONFIG_HOME/gpu-screen-recorder/restore_token` (override `-portal-session-token-filepath`). Restore is only attempted with `-restore-portal-session yes` (default off, `args_parser.c:298,598`).
- Shadowless today: accepts `portal` as a capture source (`linux/capture/gsr_capture.cpp:33`) but passes **neither** `-restore-portal-session` nor a private token path (LINUX_PERMISSIONS.md). So every portal start would prompt today.

## Consequences for Shadowless (design requirements)
1. Pass `-restore-portal-session yes -portal-session-token-filepath <shadowless-private path, mode 0600>`; token file belongs to Shadowless, not the user's GSR config.
2. Persistence across Shadowless restarts works only if the **latest** token was written before exit. Because tokens are single-use, a crash/kill between `Start` (old token consumed) and the file write loses consent → one prompt. Mitigation: write atomically (temp file + rename) immediately on `Start`; never delete the previous token until the new one is durable; treat "prompt appeared" as a recoverable state (UI notice), never a failure loop.
3. One recorder per token at a time (concurrent sessions would each consume/replace it).
4. Token validity is also lost when the user revokes it in the desktop's permission UI, changes monitors/windows (for window sources), or upgrades/changes portal backend. The UI must say "needs re-approval" instead of silently re-prompting repeatedly.
5. Keep per-monitor/source identity next to the token (a token restores the *previously selected* source).

## Per-compositor status (what is known vs unknown)
| Backend | Restore/persist support | Evidence quality | Known limits / risks |
|---|---|---|---|
| **GNOME** (xdg-desktop-portal-gnome) | reported to support persist modes since the feature landed in xdg-desktop-portal (PR #638 discussion) | web comment, unverified | none verified |
| **KDE** (xdg-desktop-portal-kde) | reported supported (Plasma 5.2x onward); behaviour varies by version | web comment, unverified | version-dependent |
| **Hyprland** (xdg-desktop-portal-hyprland, the owner's compositor) | token handling exists (open issue #446: restore token for a closed *window* silently shares another window of the same class; PR #426 mentions downgrading to `persist_mode=1`) | partial, from issue tracker; **whether monitor tokens persist across Hyprland/portal restarts is unverified** | prefer **monitor** sources over windows; window restore has a correctness bug; sessions are lost when the portal process restarts (hypothesis) |
| **wlroots/sway** (xdg-desktop-portal-wlr) | a third-party project reports `persist_mode=2` token stored and reused in headless sway | one web report, unverified | no RemoteDesktop portal; picker depends on chooser tool |
| **X11 sessions** | no portal needed; GSR uses XComposite/NvFBC/KMS | n/a | NvFBC/KMS paths keep their own prerequisites (ADR 0010 covers KMS) |
Chromium/Electron do not use restore tokens (irrelevant to us but explains why some portal backends see little real-world token traffic → less battle-tested).

## Test plan (plan A executed 2026-12-07 → `PORTAL_RESTORE_RESULTS.md`; B, C still need owner/hardware)
A. **Isolated, no user session:** private D-Bus + headless sway (agent-gui) + `xdg-desktop-portal` + `xdg-desktop-portal-wlr`; run GSR with `-w portal -restore-portal-session yes` and a temp token path; assert: first run prompts, token file appears (0600), restart of the recorder does not prompt, a corrupted token falls back to a prompt, a second consumer of the same token fails. Covers GSR/token logic and wlr only.
B. **Real Hyprland (owner's session, needs explicit go):** same assertions on xdg-desktop-portal-hyprland with a *monitor* source; then reboot/relogin persistence; record the portal/backend versions. Expect one picker dialog on the first run.
C. KDE and GNOME: need a VM or the friend's machine; same script, results go into the table above.
Pass criterion for "no recurring prompts": after one approval, 20 consecutive Shadowless restarts (clean and kill -9 of the recorder) → at most one re-prompt, and only after the kill -9 case if the token write was not yet durable.
