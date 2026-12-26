# ADR 0010 — Linux capture permissions: portal-first, no user-executable capability helper (ACCEPTED by the owner 2026-12-07)

Evidence: `docs/migration/PERMISSIONS_DESIGN.md` (Codex draft), adversarial `docs/migration/research/PERMISSIONS_REVIEW.md` + `THREAT_MODEL.md`, 22 negative/fixture tests in `tools/perms-fixtures`.
- Password prompt cause: `pkexec` per recorder start because Shadowless builds GSR with capabilities off (`kms_client.c:309-312`).
- Review result: shipping a `cap_sys_admin+ep` KMS helper that any local user can execute is a **critical** risk (no caller authorization, unauthenticated rendezvous socket, struct IPC without exact-size checks, hash does not cover loader/libdrm closure, update revocation gaps). CAP_SYS_ADMIN is needed only because `DRM_IOCTL_MODE_GETFB2` returns no handles to non-master non-capable callers (no narrower capability accepted).
## Decision (recommended; owner to confirm)
1. **Default path: XDG ScreenCast portal with restore tokens** (compositor-authorised, no password, no privileges, already supported by GSR `-w portal`). Core/UI/overlay never privileged.
2. **Direct KMS only as an opt-in, install-time-authorised broker**: a package-managed system service under a dedicated identity authenticates the recorder (peer credentials + seat/session/lock state), hands over frames via a private inherited channel; no world-executable capability binary, no pathname-based checks. Not to be implemented before a native privilege-boundary review.
3. Nothing is installed or modified on the dev machine; fixtures only.
## Open
- Portal restore-token behaviour on Hyprland (xdg-desktop-portal-hyprland), KDE, GNOME needs real-session testing (user authorisation).
- Whether per-frame privilege can be avoided entirely (portal) for the game-capture use case at acceptable quality/latency: measure.

## Owner decision (2026-12-07)
Approved: portal-first with no privileges. Direct KMS is a possible future opt-in only after its security is validated (native privilege-boundary review; the adversarial review's R1-R7 must be closed). Goal restated: **no recurring password prompts, including after restarting Shadowless** → see `docs/migration/research/PORTAL_RESTORE_TOKENS.md` (token persistence design + test plan; nothing exercised yet).
