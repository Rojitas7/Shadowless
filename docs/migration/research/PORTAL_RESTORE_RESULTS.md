# Portal restore tokens — isolated lab results (2026-12-07)
**Scope:** plan A of `PORTAL_RESTORE_TOKENS.md`, run under owner authorisation in a fully private stack (own D-Bus daemon, own PipeWire, own XDG dirs, headless **sway** with GLES on the render node; kills only pids tagged with the lab dir). The live session, live PipeWire (pid unchanged) and live Shadowless were not touched. No desktop capture of the real screen; the only "screen" is a 1280x720 virtual output.
**Not covered (real Hyprland is plan B, needs owner "go"):** the compositor here is sway, not Hyprland (headless Hyprland needs DRM and aborted at `CBackend::create`). The portal backend IS the real `xdg-desktop-portal-hyprland` 1.5.0 + `xdg-desktop-portal` 1.22.1; Hyprland-specific window/workspace sources, KDE, GNOME untested.
Reproduce: `LAB=/tmp/pl tools/portal-lab/matrix.py` (≈3 min; results in `tools/portal-lab/last-results.json`). Evidence tags: **REAL-PORTAL** (real portal answers), **REAL-GSR** (installed gpu-screen-recorder 6.2.1 against that portal), **MODEL** (our reference token store, `tokenstore.py`, to be ported to Rust Core), **MOCK-USER** (`picker.sh` answers the picker; counts every prompt).

| # | Scenario | Evidence | Result |
|---|---|---|---|
| S1 | First authorisation | REAL-PORTAL | 1 picker prompt; token returned and persisted by the portal frontend in `xdg-permission-store` (`$XDG_DATA_HOME/flatpak/db/screencast`) |
| S2 | Token reuse, no prompt | REAL-PORTAL | 0 prompts, repeated use works |
| S2b | Single-use / rotation | REAL-PORTAL | **Not single-use here**: the same token is returned and stays valid. The spec text ("new token each time") is not what this stack does → still save whatever token `Start` returns, never assume the old one dies |
| S2c | 12 pairs of simultaneous sessions on one token | REAL-PORTAL | **Race**: 2–3 unexpected prompts per 12 pairs. Core must allow one portal session per token at a time |
| S3 | Recorder restart (real GSR, `-restore-portal-session yes`) | REAL-GSR | 0 prompts; GSR loads the token and saves it again. Frames never negotiated in this headless setup (GSR timed out after 5 s at PipeWire negotiation) — so *capture* is not validated, only the authorisation handshake |
| S4 | `xdg-desktop-portal` restart | REAL-PORTAL | 0 prompts |
| S5 | Backend (`xdph`) kill -9 + restart | REAL-PORTAL | 0 prompts |
| S6 | Permission store kill -9 + restart | REAL-PORTAL | 0 prompts, entries kept |
| S7 | Compositor kill -9 + restart | REAL-PORTAL | 0 prompts (output name `HEADLESS-1` stayed the same) |
| S8 | Whole stack restart, data dir kept ("relogin") | REAL-PORTAL | 0 prompts, token persisted on disk |
| S9 | Client kill -9 with live session | REAL-PORTAL | 0 prompts next start |
| S10 | Bogus token | REAL-PORTAL | falls back to one prompt, issues a new token |
| S11 | Revocation (permission-store entry deleted) | REAL-PORTAL | old token dead → one prompt → new token. The only signal is "a prompt appeared" |
| S12 | User cancels picker | REAL-PORTAL + MOCK-USER | `Start` fails with D-Bus `AccessDenied: Invalid session`, no token → Core must treat as "user declined", not retry in a loop |
| S13 | Token file written by GSR itself | REAL-GSR | created **0644**, written in place with `fopen("wb")` (non-atomic: a kill between truncate and write leaves an empty file). A file we pre-create 0600 keeps its mode |
| S14–S16 | Atomic save, 0600/0700, crash between tmp and rename, empty file → `.bak`, malformed token rejected | MODEL | pass |

## Consequences (feeds ADR 0010 / core-backend)
1. Core owns the token: directory 0700, file 0600, atomic write (`tokenstore.py` semantics), validate on load, keep `.bak`. Pre-create GSR's `-portal-session-token-filepath` file inside that directory; after each GSR start, adopt a valid token from it into the Core store.
2. Never run two portal sessions on one token concurrently (serialise start in Core).
3. Treat "prompt appeared / Start AccessDenied" as states (`needs-approval`, `declined`) shown in the UI; no automatic re-prompt loops.
4. "No recurring prompt after restart" holds on this stack for every restart class tried (recorder, Core, portal frontend/backend, store, compositor, full stack). The owner's real Hyprland (plan B) is still the deciding test; note the owner's `xdph.conf` already has `allow_token_by_default = true`.
5. Unverified: window sources, KDE/GNOME backends, multi-monitor naming changes, token expiry over days, real frame capture.
