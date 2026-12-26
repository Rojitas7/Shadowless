# Next milestone: real Core integration (prepared 2026-12-07; nothing started)
Order is by real dependency; Codex and Claude work in parallel from the first hour. DUO: make a new slug (e.g. `m2core`), branch from `dev/0.4.0-unified`; `duo plan` manifest; one Codex implementation job per worktree; verify by running tests yourself before `duo commit`.
## Tasks
| id | owner | class | scope (owned paths) | done when |
|---|---|---|---|---|
| core-ipc | codex | feature/l | `crates/core/**` | headless Core serves the overlay IPC protocol (JSON lines: `replay`, `recording`, `clip-saved`, `interactive`, `overlay-action`, `overlay-closed`; schema in `apps/overlay-layer/src/main.rs` + `fakecore.py`) over a 0600 Unix socket; survives client reconnects; tests. |
| core-backend | codex | feature/l | `crates/core/**`, `crates/contracts/**` | `crates/core` uses `contracts::{CaptureBackend,Supervisor,AudioPlan}`; `gsr-adapter` implements `CaptureBackend` (merge its local mirror types into `contracts`); fault-injection tests keep passing; **closing every UI/overlay client does not stop replay** (test). |
| core-gsr-real-fixtures | codex | test/m | `crates/gsr-adapter/tests/**`, `docs/migration/AUTH_TEST_GSR.md` | script + checklist for the AUTHORISED real run (portal source, temp token path, 10 s replay, one save, stop): not executed. |
| portal-tests-A | claude | test/m | `tools/portal-lab/**` | isolated private-D-Bus + headless-sway lab for restore-token assertions (plan A in `PORTAL_RESTORE_TOKENS.md`); runs without touching the live session. |
| slint-win-prep | claude | ui/m | `prototypes/ui-slint/**` | cfg-gate the Linux-only GL glue; document Windows GL resolver/state differences; library with ~1000 synthetic clips + timeline smoothness measurement on Linux. |
| overlay-win32-spec | claude | research/m | `docs/migration/research/OVERLAY_WIN32.md`, `apps/overlay-win/**` (skeleton only) | spec + compilable-on-Windows skeleton, untested. |
| winhost-extract-plan | codex | research/m | `docs/migration/research/WINHOST_EXTRACTION.md` | dependency map of `ObsReplayEngine.cs` on WPF/app classes; ordered extraction steps; test inventory. |
| licence-dist-checklist | codex | research/m | `docs/migration/research/LICENSE_DIST.md` | per-binary provenance table for libmpv DLL / FFmpeg / VC++ CRT / OBS plugins from `tools/Acquire*.ps1` pins (reads scripts, needs web for upstream build flags: Claude supplies those as local files). |
## Already validated — do NOT redo
Qt vs Slint playback/soak/resource-release, overlay slice on sway, decode matrix on GTX 1650, GSR IPC adapter against a fake, perms fixtures + negative tests, licence repo audit, ObsBridge audit, audio audit (hypotheses unreproduced).
## Gates needing the owner
Real capture, real GSR run, portal prompts on the live Hyprland session, game benchmarks, any privileged install, Windows host.
