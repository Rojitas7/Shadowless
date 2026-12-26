# Shadowless 0.4.0-rc5: physical validation (owner run)

Feature freeze: 0.4.0 only gets fixes found here. RC5 = RC4 + commit 21ec6cd corrections (fixed audio groups, user-folder validation, rounded player/editor, Alt+Z contract) + version label. Run Part D FIRST (the corrections), then Part A. Record PASS/FAIL + one line per item; any FAIL in Part A blocks 0.4.0.
Bundle: `~/.local/share/shadowless-dev-bundle-0.4.0-rc5` (`REVISION`, `MANIFEST.txt`, `SHA256SUMS`). `cd` into it for the commands below.

## What is shared with RC1-RC4 and the stable app (read first)
All dev bundles use ONE runtime/data/config set: socket `$XDG_RUNTIME_DIR/shadowless-dev/`, data `~/.local/share/shadowless-dev/`
(clips, restore token, pids, logs), config `~/.config/shadowless-dev/settings`, desktop entry `io.github.zefth051.ShadowlessDev`.
So RC5 sees the same clips/settings/shortcut registration as RC4. Only one dev Core can run: stop RC4 first
(`~/.local/share/shadowless-dev-bundle-0.4.0-rc4/shadowless-dev.sh down`). RC5's `up` refuses (exit 3) while another bundle's Core runs.
`--gsr` refuses while the stable Shadowless or a `gpu-screen-recorder` runs. The stable app and its data are never touched.
Clips live in `~/.local/share/shadowless-dev/clips` unless you change Settings > Storage.

## Start / stop / rollback
- Mock backend (no capture, safe): `./shadowless-dev.sh up` then `./shadowless-dev.sh ui`; stop: `./shadowless-dev.sh down`; `status`.
- Real capture (owner-authorised, Part A items marked GSR): `./shadowless-dev.sh up --gsr` (portal picker + restore token; audio: `SHADOWLESS_DEV_AUDIO=...` as before).
- Overlay toggle: Alt+Z via the GlobalShortcuts portal, or bind `~/.local/share/shadowless-dev-bundle-0.4.0-rc5/shadowless-dev.sh toggle` in Hyprland.
- Rollback: `./shadowless-dev.sh down`, then `~/.local/share/shadowless-dev-bundle-0.4.0-rc4/shadowless-dev.sh up [--gsr]`. Nothing is installed or replaced.
- Hung process: `./shadowless-dev.sh down` (signals only processes whose executable is this bundle's binaries).

## Part A: first physical run (Linux, Hyprland + DMS)
Start with the mock backend for 1-9, then restart with `--gsr` for 10-14.
1. Overlay: Alt+Z shows the dashboard over a real game/desktop, ~80 % backdrop, real input (clicks, keyboard) works, no black/clipped panels. Version label reads `v0.4.0-rc5 · <revision>` (no `+`).
2. Escape: closes popups first, then leaves full screen, then goes to the Dashboard; on the Dashboard it hides. Alt+Z after hide returns to the same place (paused).
3. Tray (DMS): icon appears; left click = open; menu Open / Open clips folder / Settings / Quit all work. Restart DMS: the icon comes back. After Quit the icon is gone at once.
4. Quick Editor: change a trim; Escape/Back/another clip -> "Discard changes?" (and the markers note); Keep editing keeps everything; Alt+Z hide/show keeps the trim and playhead; trimming back to the start clears the question. Playing/seeking/zooming never asks.
5. Settings: stage a change; Escape asks; Keep keeps it; Alt+Z keeps it staged; tray Quit -> Discard -> (only if recording) Keep recording leaves it staged.
6. Player: controls auto-hide after ~3 s of playback and return on mouse move; F fullscreen, Escape leaves it.
7. Export a real clip of >= 1 min (Save as new video). While it runs: tray Quit -> "Quit when finished": banner shows, new work refused, app exits after the output exists; output plays, original unchanged (`sha256sum` before/after).
8. Same again with "Cancel export and quit": no `.shadowless-*` files in the clips folder, original unchanged, nothing left running.
9. Same again, then Cancel on the pending-quit banner: export completes, app stays, you can start new work.
10. (GSR) Instant Replay on, save a real clip with the hotkey: it appears in the library with the expected name/folder and plays.
11. (GSR) Save a clip and press tray Quit within about a second: the clip is complete in the library after restart; nothing half-written.
12. (GSR) Start a recording, add a marker, tray Quit -> "Stop recording and quit": app exits only after the file exists; it plays; the marker is a chapter.
13. (GSR) Existing capture/audio behaviour: record ~30 s with your usual sources; audio tracks present; storage destination is the one shown in Settings > Storage.
14. After every Quit: `./shadowless-dev.sh status` shows all three stopped; `pgrep -a 'shadowless|gpu-screen-recorder|ffmpeg|mpv'` shows nothing of Shadowless.
Replace original: on a COPY of a clip, Replace, Quit immediately, relaunch, History > Restore: bytes identical (`sha256sum`).

## Part B: optional advanced diagnostics (unusual / potentially disruptive; skip on the first run)
- Disk-full recording finalization: mount a small tmpfs (`mkdir /tmp/shadowless-small; sudo mount -t tmpfs -o size=8M tmpfs /tmp/shadowless-small`), point Settings > Storage there, record until full, then Quit. Expected: app stays open with "Recording could not be finalized", Core keeps running, files remain. `sudo umount` afterwards and restore the storage path.
- Kill Core during an export (`pkill -x shadowless-core`): clips folder must hold no partial output after relaunch (leftover `.shadowless-*` files are cleaned at start).
- Unplug/disable the audio device during a recording, then Quit.

## Part C: Windows (separate machine; nothing below has ever run)
Status vocabulary: COMPILED = `cargo check --target x86_64-pc-windows-msvc` passes (done). PROTOCOL QA = scripted Core/client tests (done on Linux hosts). PHYSICAL = a person ran it on Windows (NOT done for any item here).
1. Native notification-area icon appears once; left click opens the overlay; right click shows Open / Open clips folder / Settings / Quit.
2. Quit from the tray ends the process and removes the icon immediately (hover over the tray: no ghost); starting again works.
3. Restart explorer.exe: the icon is re-added.
4. Replay save and recording publish clips; replay save then immediate Quit leaves a complete clip.
5. Hybrid-GPU laptop: capture on the iGPU and dGPU outputs; note which GPU the game runs on.
6. Overlay activation hotkey, Escape/Alt+Z semantics as in Linux 2-5.

## Part D: re-check the RC4 corrections (do first on RC5)
- Settings > Storage: choose `~/Videos/Shadowless` (0755): accepted, no 0700 error. Type a bad path: reason shown under the field, page stays, old folder still used. (Do not chmod anything.)
- Settings > Audio: five fixed groups, no "new group" box; an old custom group (if you had one) still lists with "Remove legacy group"; old clips still open.
- Alt+Z from Dashboard/Library/Player/clean Settings: reopens on the Dashboard. From the Quick Editor: reopens the same clip/trim, paused.
- Settings with an unapplied change: Alt+Z and Hide refuse with a message; Done failing keeps them refused; Cancel then allows hiding.
- Browse... (native folder dialog) with a staged change still hides/returns; starting a recording that opens the portal picker still hides the overlay.
- Player and Quick Editor look rounded with margins at your resolution; playback, auto-hide, fullscreen unchanged.
- Still unverified by anyone: real GSR capture/finalization, real portal picker with a dirty Settings page, Windows runtime. The corrections in 21ec6cd have not had an independent review.

## Logs and diagnostics
- `~/.local/share/shadowless-dev/core.log`, `overlay.log`, `app.log` (shared by all dev bundles; overwritten at each `up`).
- Save before restarting: `mkdir -p ~/shadowless-rc5-logs && cp ~/.local/share/shadowless-dev/*.log ~/shadowless-rc5-logs/`.
