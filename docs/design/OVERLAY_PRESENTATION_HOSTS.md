# Dashboard presentation hosts (Linux layer-shell, Windows)

Status 2026-12-09. The Slint UI is one codebase; what differs per platform is the *presentation host* that puts it on screen and the
trigger that shows it. Core is the single source of truth: the `toggle-overlay` shortcut flips Core's `interactive` flag, which is
broadcast on the overlay feed (`{"ev":"interactive","on":..}`) and on the control feed (`event interactive on|off`).

## Linux (implemented, verified in a private sway session)

| Piece | Where | Notes |
|---|---|---|
| Host | `apps/shadowless-app/src/layer_host.rs` (feature `layer`, `--layer`, `--resident`) | wlr-layer-shell, layer Overlay, namespace `shadowless-overlay`, anchored on 4 edges, exclusive zone -1, exclusive keyboard. EGL (glutin) + femtovg so libmpv keeps its GL path. |
| Residency | `--resident` | Process stays alive hidden. No surface exists while hidden; the event loop sleeps (about 55 wakeups/s total, ~0% CPU in a debug build). |
| Trigger | portal/Hyprland global shortcut -> `shortcut_action("toggle-overlay")`; fallback `shadowless-core req "shortcut toggle-overlay"` (`shadowless-dev.sh toggle`) for compositors without the GlobalShortcuts portal | The portal path itself was NOT exercised (private sway has no portal); the compositor-bound fallback was, with a real key press through the compositor. |
| Monitor | `monitors.rs`: Hyprland read-only IPC (`cursorpos` + `monitors`, scale/rotation aware) or sway focused output; otherwise the compositor chooses | Never writes compositor state or configuration. KWin/GNOME/others: compositor choice. |
| Hide | Esc (unless fullscreen/editor/dialog uses it), the close button, `interactive off`, or the compositor closing the surface (output unplugged) | Always: playback stops, mpv GL objects are freed, obsolete editor requests are invalidated (generation bump), page returns to the dashboard, Core is told (`interactive off`). |
| Menu | `overlay-layer --no-menu` | The old quick menu is disabled in the bundle; the overlay process keeps the recording/saving indicators and toasts. |
| Scale | integer `wl_surface` scale (crisp at 2x) | Fractional scaling (wp-fractional-scale/viewporter) is not implemented: the compositor rounds up and resamples. |

Esc: editor fullscreen exits first; dialogs consume it; in the editor it goes back to the clip list; elsewhere it hides the dashboard
(legacy: Esc hid the dashboard from any page; the extra editor step is intentional so a trim in progress is not dismissed by one key).

## Windows (inspected, not implemented as an overlay)

- Hotkeys: `crates/core/src/shortcuts_windows.rs` (`RegisterHotKey`, no hook, no elevation) already routes `toggle-overlay` to Core, which now
  broadcasts `event interactive on|off` to control clients.
- Presentation today: a normal winit window (`slint` backend-winit); `Update::Overlay` handling is compiled only with `layer`, so on Windows
  the flag is ignored by the app.
- Required for parity (spec: `docs/migration/research/OVERLAY_WIN32.md`): a Windows host implementing the same small contract
  (show/hide on `interactive`, report `hidden`, Esc hook): borderless topmost window, `SetForegroundWindow` on show, restore the previous
  foreground window on hide, monitor from `GetCursorPos` + `MonitorFromPoint`, DPI from `GetDpiForMonitor`. Not built or run on Windows.
- Verified: `cargo check --target x86_64-pc-windows-msvc` for `shadowless-app` (default features), `shadowless-core-proto`, `shadowless-client`.
  No Windows runtime validation.

## Measured (debug build, mock Core, private sway, 1080p, 5 synthetic clips)

| State | RSS | CPU |
|---|---|---|
| Hidden, idle (resident) | ~213 MB | ~0.1% (56 wakeups/s) |
| Dashboard visible, idle | ~213 MB | ~0.2% |
| Editor playing 960x540 h264 | ~443 MB | ~21% (software-heavy debug build + NVDEC interop thread) |
| Hidden after editor | ~258 MB, 56 wakeups/s | ~0.1% |
| After 15 open/editor/close cycles | 261 -> 273 MB plateau (no growth after cycle 3) | idle |

Before the fix the hidden loop spun at ~950 wakeups/s and the cuda event thread kept ~1000 wakeups/s after the editor closed, because mpv's
render context was only released on the next rendered frame.
