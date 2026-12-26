# Production paths, identity and the 0.3 → 0.4 upgrade

Goal: installing 0.4 over 0.3 feels like an ordinary update. The same app identity, the same recordings folder and
library, the user's compatible preferences, and the same launch-at-login entry, with no import UI or wizard. The
code lives in `crates/core/src/paths.rs` (layout), `launcher.rs` (Linux release entry), `autostart.rs`,
`legacy_migration.rs` and `legacy_migration_windows.rs`.

## Profiles

The profile is fixed **at build time** (cargo feature `production` on `shadowless-core-proto`; the app forwards it).
The environment cannot switch it.

| | Production (release packaging only) | Development (every other build, tests, dev bundles) |
|---|---|---|
| App id | `io.github.zefth051.Shadowless` (the 0.3 id) | `io.github.zefth051.ShadowlessDev` |
| Legacy 0.3 config | read once, migrated | **never** named, never read |
| Locations | 0.3 locations (below) | separate `shadowless-dev` / `ShadowlessDev` locations |

A development build therefore cannot read, migrate or overwrite a real 0.3 or 0.4 configuration. Tests resolve both
profiles from synthetic environment lookups (`paths_tests.rs`, `launcher_tests.rs`).

## Linux (XDG)

| What | Production | Development |
|---|---|---|
| 0.4 settings | `$XDG_CONFIG_HOME/Shadowless/core-settings` | `…/shadowless-dev/settings` |
| UI files (language, editor layout) | `$XDG_CONFIG_HOME/Shadowless/<name>` | `…/shadowless-dev/<name>` |
| 0.3 config (read only) | `$XDG_CONFIG_HOME/Shadowless/Shadowless.conf`, else `$XDG_CONFIG_HOME/Captail/LinuxGsrSpike.conf` | none |
| Migration record | `core-settings`'s folder, `legacy-0.3-migration.json` | n/a |
| Logs (capped 4 MiB + one `.1`) | `$XDG_STATE_HOME/Shadowless/logs` | `…/shadowless-dev/logs` |
| Portal restore tokens | `$XDG_STATE_HOME/Shadowless/portal-tokens` | `…/shadowless-dev/portal-tokens` |
| Thumbnails (regenerable) | `$XDG_CACHE_HOME/Shadowless/thumbs` | `…/shadowless-dev/thumbs` |
| Runtime (0700) | `$XDG_RUNTIME_DIR/Shadowless/{core.sock,launch.lock}` | `$XDG_RUNTIME_DIR/shadowless-dev/…` |
| Recordings | 0.3 `outputDirectory` if set and present, else `Videos/Shadowless`, falling back to `Videos/Captail` as 0.3 did | dev bundle `--clips-dir` |
| Recovery Store / spool | `<recordings>/.shadowless-spool` (kept with the recordings it protects; never in a cache) | same |

Rationale:
- Settings stay next to the 0.3 file, so a user finds one Shadowless folder.
- Logs and tokens are state, not configuration.
- Thumbnails are the only cache.
- Recovery data is never put in a cache directory that a cleaner may empty.
- The runtime directory is private, per user, and separate per profile. 0.3's sockets (`shadowless-linux.sock`,
  `captail-linux.sock`) are only probed.

### Release launcher (`AppRun` → `shadowless-core launch`)

- **Command line:**
  - The 0.3 options are kept: `--background`, `--toggle` (default), `--show`, `--hide`, `--save`, `--capture` and
    `--quit`.
  - Precedence is the same as 0.3: quit > save > capture > hide > show > toggle.
  - Each verb maps to one Core request: `shortcut toggle-overlay`, `interactive on/off`, `save`,
    `shortcut toggle-capture`, `quit`.
- **A 0.4 instance is already running:**
  - The command is forwarded to it.
  - `--background` does nothing.
  - No second Core or app starts.
- **0.3 is still running:**
  - The launcher detects it when 0.3's socket answers. It is never taken over and nothing is created.
  - The user is asked to quit it. Only `--quit` is forwarded, in 0.3's own protocol.
- **Nothing is running:**
  - `--quit`, `--save` and `--hide` report "Shadowless is not running." without starting anything.
  - Any other option takes `launch.lock` (flock), creates the private directories, removes a stale socket, then
    starts Core detached (`serve <sock> --backend gsr --gsr-bin <bundle engine>`).
  - It waits up to 10 s for `caps`, then starts the resident app (`--layer --resident --core <sock>`), then applies
    the verb.
- **AppRun** keeps the 0.3 environment setup and dependency checks (bundled engine tools, host
  ffmpeg/ffprobe/pactl), then `exec`s the launcher. `launcher_tests::apprun_checks_dependencies_then_hands_the_0_3_options_to_the_launcher` covers this with a stub bundle.

### Desktop identity and launch at login

- **Hidden desktop entry:**
  - `~/.local/share/applications/io.github.zefth051.Shadowless.desktop` keeps the same bytes as 0.3 (`NoDisplay`,
    `Exec="<AppImage>" --toggle`).
  - It is written only when absent or when it carries 0.3's marker comment. A user's own entry is never replaced.
  - It follows a moved AppImage.
- **Launch-at-login entry:**
  - `~/.config/autostart/io.github.zefth051.Shadowless.desktop` is the same entry 0.3 wrote
    (`Exec="<AppImage>" --background`), so one entry is shared and never duplicated.
  - The launcher never turns it on. It only rewrites `Exec` of our entry when its AppImage no longer exists (the user
    moved or renamed the file).
  - Toggling it from Settings writes the 0.3 bytes.
  - The Hyprland block keeps the 0.3 markers and command (`exec '<AppImage>' --background`). A 0.3 block is replaced
    in place.
- **Migration:**
  - `startup/launchAtLogin=true` becomes `autostart=on` only while that entry still exists.
  - If the user removed it, it stays off silently. Migration never creates or removes entries.

### Not imported, by decision

- **The 0.3 GSR portal token** (`~/.config/gpu-screen-recorder/restore_token`). It belongs to GSR's default location
  and a different process. The first 0.4 portal capture shows one permission prompt; the new token is then kept in
  0.4's own token directory.
- **Permissions of any kind** (input devices, udev, groups). 0.4 never grants or widens a permission during
  migration. `input_layout` defaults to `none` and never opens a device.

## Windows

| What | Production (desktop distribution) | Development |
|---|---|---|
| 0.4 settings | `%APPDATA%\Shadowless\core-settings` | `%LOCALAPPDATA%\ShadowlessDev\core-settings` |
| 0.3 config (read only) | `%APPDATA%\Shadowless\config.json`, else `config.json.bak`, else `%APPDATA%\Captail\config.json` | none |
| State | `%LOCALAPPDATA%\Shadowless\state` | `%LOCALAPPDATA%\ShadowlessDev\state` |
| Cache (thumbnails) | `%LOCALAPPDATA%\Shadowless\cache` | `%LOCALAPPDATA%\ShadowlessDev\cache` |
| Core control pipe | `\\.\pipe\shadowless-<user SID>` | `\\.\pipe\shadowless-dev` |
| Launch at login | HKCU `…\Run` value `Shadowless` = `"<install dir>\Shadowless.exe" --background` | HKCU `…\Run` value `ShadowlessDev` |
| Recordings | 0.3 `OutputDirectory` (0.3 default `Videos\Shadowless`, falling back to `Videos\Captail`) | test folders |

0.3's own cache files are left untouched (`%LOCALAPPDATA%\Shadowless\log.txt`, `obs`, `obs-plugin-cache`,
`thumbnails`). 0.4 uses the `state` and `cache` subfolders.

The desktop package builds `shadowless-launch.exe` and stages it as `Shadowless.exe`. It sits beside
`shadowless-core-proto.exe`, `shadowless-app.exe`, and `overlay-win.exe`. EngineHost is at
`engine\Shadowless.EngineHost.exe` relative to that folder. Build Core and the launcher with the Core
`production` feature and enable `shadowless-core-proto/production` in the UI build.

`Shadowless.exe` accepts the 0.3 launch options and defaults to `--toggle`. It sends commands to an existing
0.4 Core over the current-user pipe. A running 0.3 instance accepts only `--quit` through the 0.4 launcher.
On a cold start the per-user launch mutex serializes Core, app, and overlay startup. They run without console
windows and write to `core.log`, `app.log`, and `overlay.log` in the state's `logs` subfolder.
`--background` starts the processes without requesting the dashboard.

**`config.json` migration** (`legacy_migration_windows.rs`):
- System.Text.Json PascalCase properties are matched case-insensitively and a BOM is accepted.
- They are translated into the shared 0.3 keys, so validation, "a choice made in 0.4 wins", the atomic apply,
  read-back and the completion record are the same as on Linux.
- Values migrated:
  - buffer, fps, bitrate and codec;
  - output folder;
  - per-game folders and Discord presence;
  - replay on launch;
  - audio devices, levels, mutes and boost;
  - indicator and position;
  - accent;
  - shortcuts. Windows' replay toggle stays the capture toggle, and pause keeps its binding.
- Preserved verbatim under `windows/...` in the record, not applied: language, capture source, monitor index, capture
  method, GPU preference, resolution, size cap, per-process routes, capture overlays and player volume.
- It runs once before settings load in a release Core. It never runs with `SHADOWLESS_SETTINGS` (tests, CI) and never
  in development.
- Verified with synthetic JSON on Linux and an MSVC target compile check. Migration of a real Windows profile
  still needs runtime verification.

### Microsoft Store installs (investigated, not yet supported)

- **Where 0.3 Store builds kept their files** (`AppDistribution.IsMicrosoftStore`):
  - config in `ApplicationData.Current.LocalFolder\config.json`, which is
    `%LOCALAPPDATA%\Packages\<PackageFamilyName>\LocalState\config.json`;
  - caches in `LocalCacheFolder`.
- **What 0.3 did on its first Store start:** it **moved** the desktop `%APPDATA%\Shadowless\config.json` into
  LocalState and deleted the desktop cache folders.
- **Launch at login** uses the package `StartupTask` `ShadowlessStartup`, not the Run key.
- **Consequences for a Store 0.4:**
  1. The layout must add the LocalState `config.json` as the first legacy candidate. It must be resolved through the
     package identity (`GetCurrentPackageFamilyName` / `ApplicationData`), not guessed.
  2. Settings belong in LocalState. Packaged writes to `%APPDATA%` are virtualised.
  3. Launch at login must keep `StartupTask` `ShadowlessStartup`.
- **Status:** these belong to the tracked Windows packaging work and must land before any Store 0.4 submission.

## Guarantees and their tests

- **Non-destructive:** the 0.3 file is only read (bounded, regular file). A test checks that its bytes are unchanged.
- **Atomic:** settings are replaced atomically and read back before the completion record is written.
- **Idempotent:** a record means `AlreadyDone`. An interrupted run converges to the same result.
- **Damaged input:** a damaged 0.3 file fails with nothing written. An unreadable 0.4 file is never replaced by
  defaults.
- **Dev isolation:** development layouts name no legacy file. `--legacy-config` is passed only by the production
  serve defaults.
