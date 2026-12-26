# Startup options on Linux

Settings has two independent options, both off by default:

- **Launch Shadowless at login** opens Shadowless in the background at the next
  desktop login. It does not enable recording by itself.
- **Start Instant Clip when Shadowless launches** starts replay buffering on any
  fresh launch, including a manual launch. It does not register login startup.
  A previous continuous-recording selection never starts recording automatically.

Saving applies login registration immediately; replay-on-launch takes effect on
the next launch. Cancel leaves both saved options unchanged. Capture startup
errors use the existing dashboard status messages; drivers, permissions, audio,
and engine prerequisites still apply.

## Registration

Shadowless writes its own desktop entry to
`$XDG_CONFIG_HOME/autostart/io.github.zefth051.Shadowless.desktop` (normally under
`~/.config`). This supports sessions that process XDG autostart entries.

This is the only thing Shadowless writes for login startup: it never edits
compositor or shell configuration (`hyprland.lua`, `hyprland.conf`, DMS, sway
config). Disabling removes only that entry, and only if Shadowless generated it.

Sessions that process XDG autostart: GNOME, KDE Plasma, Xfce, and Hyprland or
sway started through UWSM or another systemd session (check with
`systemctl --user is-active xdg-desktop-autostart.target`, which prints `active`).

### Compositors without XDG autostart

Hyprland or sway started directly (no UWSM/systemd session) do not read the
entry. Add one line to your own configuration instead of enabling the setting:

- Hyprland (Lua): `hl.on("hyprland.start", function() hl.exec_cmd("'/path/to/Shadowless-0.4.0-linux-x86_64.AppImage' --background") end)`
- Hyprland (hyprlang): `exec-once = '/path/to/Shadowless-0.4.0-linux-x86_64.AppImage' --background`
- sway: `exec '/path/to/Shadowless-0.4.0-linux-x86_64.AppImage' --background`

Use the AppImage's persistent path. If both the entry and such a line run, the
single-instance lock keeps one Shadowless; still, use only one of them.

**Upgrading from 0.2/0.3:** those versions wrote a block between
`BEGIN SHADOWLESS AUTOSTART` and `END SHADOWLESS AUTOSTART` markers into
`hyprland.lua`/`hyprland.conf`. 0.4 leaves it alone. In a session that runs XDG
autostart, delete the block (markers included) by hand so only one mechanism
remains; it may still point at the old AppImage.

AppImage registration uses the persistent AppImage filename, never the temporary
FUSE mount path. Source builds use the executable in the build directory; retain
that directory while login startup is enabled. Moving an AppImage requires
launching the moved copy once so its enabled registration can be refreshed.

The single-instance protocol keeps a second start harmless: background
launches do not open or toggle the existing window.

## Global shortcuts

Shortcuts are registered through the XDG GlobalShortcuts portal. On Hyprland,
whose portal does not assign keys itself, Shadowless also adds runtime binds
with `hyprctl` (in memory only, never written to configuration files). A key
combination already bound by you or another app is not overwritten; Settings
shows it as a conflict. Shadowless removes only binds tagged as its own
(production and development builds use separate tags). A configuration reload
drops runtime binds, so Shadowless registers them again when Hyprland reports
the reload.

## Clip folders

Every recent clip has an **Open containing folder** icon between **Open** and
**Move clip to Trash**. It opens that clip's actual directory, including its
game subfolder, through the desktop file manager.
