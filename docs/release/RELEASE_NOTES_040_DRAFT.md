# Shadowless 0.4.0 release notes — DRAFT

Publication and platform availability are pending owner approval.

Instant Replay can keep running after you close the Shadowless window. The new interface brings together the dashboard overlay, clip library, Media Player, Quick Editor, audio mixer, and settings.

On first start, Shadowless imports compatible 0.3 settings, including shortcuts, audio choices, and your save folder. Your existing clips stay where they are, and Shadowless leaves the original 0.3 settings file intact.

## Windows

- **Continuous recording.** Start a standalone recording and pause or resume it as needed. On supported setups, you can also start and stop a recording while Instant Replay keeps running and save replay clips during the recording. The dashboard shows recording, pause, and recording-with-replay controls only when your capture setup supports them.
- **Windows 10 audio fallback.** When Shadowless can't capture apps separately, it records mixed system audio.
- **Videos folder.** Shadowless follows your Windows Videos folder, including when you’ve moved it. An explicitly chosen save folder still takes precedence.
- **Desktop upgrades.** Setup uses the existing install folder and clears out known 0.3 program files and matching old shortcuts. If you installed 0.3 with Setup, upgrade with 0.4.0 Setup. If you switch to the portable ZIP while 0.3 is still installed, the 0.3 uninstaller can later remove the settings both versions use.
- **Before first start.** Quit 0.3 from the tray or run `Shadowless --quit`. A running 0.3 instance blocks 0.4 from starting. If both versions start at the same time at sign-in, they can compete for capture and shortcuts. Quit both and start 0.4 again.
- The Microsoft Store build stays on 0.3 for now.

## Linux

- **Desktop portal capture.** Shadowless uses the desktop portal for capture. The old direct capture path and its permissions helper are gone, so capture no longer prompts for an administrator password, even after a restart.
- **Per-app audio.** Application tracks follow the output you select, Discord voice calls are captured as their own source, and switching outputs keeps audio continuous. Shadowless imports your 0.3 per-app choices and merges duplicate names. If per-app capture can't start, Shadowless switches to mixed audio and tells you.
- **Launch at login.** Shadowless uses the same standard XDG autostart entry as 0.3 (`~/.config/autostart/io.github.zefth051.Shadowless.desktop`). It leaves your compositor configuration alone.
- **Built-in media playback.** The AppImage includes libmpv and its libraries, so you can use playback without installing the `mpv` package.

### Upgrading from 0.3 on Linux

- Quit 0.3 from the tray before starting 0.4 for the first time. Logging out and back in also closes the previous session. The 0.3 updater replaces an AppImage in place and keeps its original filename.
- **Hyprland users.** Older versions may have added a block between `-- BEGIN SHADOWLESS AUTOSTART` and `-- END SHADOWLESS AUTOSTART` in `hyprland.lua` or `hyprland.conf`. If your session already runs XDG autostart entries, as UWSM does, you can remove that block by hand. If you leave it in place, the second launch hands over to the first. See `docs/STARTUP.md` for other setups.

## Known limitations

- Windows: clip playback in the app needs the Vulkan loader (`vulkan-1.dll`) that GPU drivers install. On a PC without it (for example some virtual machines or the basic display driver), Shadowless still starts, records and saves clips, but the clip player shows "Playback is unavailable".

- Pause and resume work only for standalone recordings. Windows can't add markers to new recordings, but existing clips with chapters remain readable.
- On Linux, audio that reaches an output only through a virtual PipeWire stream, such as some effects chains, is excluded from per-app tracks to avoid recording it twice. Up to half a second of per-app audio can be missing without a warning when an app starts or exits after losing its audio connection. An app's audio can begin 0.13–0.41 seconds after capture starts.
- In Quick Editor, saving a cut that starts partway through a long MKV clip is blocked. The default MP4 format supports these cuts.
- Migration records some 0.3 settings without applying them, including capture layers, idle compression, continuous-recording preferences, routing mode, and scene settings. If a crash interrupts migration and Shadowless reports that nothing carried over, restart it to retry.
- Notification style and size labels are still in English. The library looks for clips in the selected save folder and one game-folder level below it.
- If the window fails to open after a startup crash, run `Shadowless --quit` and start Shadowless again.
- In-app updates are disabled in 0.4.0. Updates are manual until signed update manifests are available.

## Verify your package

Check the package's SHA-256 against `SHA256SUMS.txt` from the same release. On Linux, run `sha256sum -c SHA256SUMS.txt`. On Windows, run `Get-FileHash` on the package and compare the result with the matching entry.

Developed with AI assistance from Anthropic Claude and OpenAI Codex. Shadowless is derived from Captail by FaulMit and retains its GPL-2.0-or-later attribution. See `licenses/` and `THIRD_PARTY_NOTICES.md` inside the package for third-party notices.
