# Shadowless 0.4.0-rc8: physical validation (owner run)

RC8 = RC7 + the clip-path fix. Root cause of the RC6/RC7 playback failure (found from the RC7 logs): the player built clip paths from the launch-time `--clips-dir` while the library list came from Core's effective folder (Settings > Storage), so clips of a changed library were opened in the wrong folder ("No such file or directory"). Diagnostic logging stays (`grep -aE '^(player:|mpv\[)' ~/.local/share/shadowless-dev/app.log | tail -80`). Revision ad41fb8 + Spanish message + label.

Feature freeze: 0.4.0 only gets fixes found here.

Bundle: `~/.local/share/shadowless-dev-bundle-0.4.0-rc8` (`REVISION`, `MANIFEST.txt`, `SHA256SUMS`). `cd` into it for the commands below.

## What is shared with RC1-RC5 and the stable app (read first)
All dev bundles use ONE runtime/data/config set: socket `$XDG_RUNTIME_DIR/shadowless-dev/`, data `~/.local/share/shadowless-dev/`
(clips, restore token, pids, logs), config `~/.config/shadowless-dev/settings`, desktop entry `io.github.zefth051.ShadowlessDev`.
So RC8 sees the same clips/settings/shortcut registration as RC5. Only one dev Core can run: stop RC5 first
(`~/.local/share/shadowless-dev-bundle-0.4.0-rc5/shadowless-dev.sh down`). RC8's `up` refuses (exit 3) while another bundle's Core runs.
`--gsr` refuses while the stable Shadowless or a `gpu-screen-recorder` runs. The stable app and its data are never touched.
Clips live in `~/.local/share/shadowless-dev/clips` unless you change Settings > Storage.

## Start / stop / rollback
- Mock backend (no capture, safe): `./shadowless-dev.sh up` then `./shadowless-dev.sh ui`; stop: `./shadowless-dev.sh down`; `status`.
- Real capture (owner-authorised, Part A items marked GSR): `./shadowless-dev.sh up --gsr` (portal picker + restore token; audio: `SHADOWLESS_DEV_AUDIO=...` as before).
- Overlay toggle: Alt+Z via the GlobalShortcuts portal, or bind `~/.local/share/shadowless-dev-bundle-0.4.0-rc8/shadowless-dev.sh toggle` in Hyprland.
- Rollback: `./shadowless-dev.sh down`, then `~/.local/share/shadowless-dev-bundle-0.4.0-rc5/shadowless-dev.sh up [--gsr]`. Nothing is installed or replaced.
- Hung process: `./shadowless-dev.sh down` (signals only processes whose executable is this bundle's binaries).

## Part A: first physical run (Linux, Hyprland + DMS)
Start with the mock backend for 1-9, then restart with `--gsr` for 10-14.
1. Overlay: Alt+Z shows the dashboard over a real game/desktop, ~80 % backdrop, real input (clicks, keyboard) works, no black/clipped panels. Version label reads `v0.4.0-rc8 · <revision>` (no `+`).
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

## Part 0: library-directory change regression (do first)
1. `down` the previous bundle, `up` + `ui` from this one (default launch folder).
2. Settings > Storage: choose your existing library (the folder that already holds recordings from the previous Linux version), apply with Done.
3. Open clips from Recent replays / the gallery: Media Player plays (duration > 0:00, picture shown); Quick Edit opens; switch between several clips, including one inside a game sub-folder; Show in folder opens the same folder.
4. Quit everything (`down`), `up` + `ui` again WITHOUT touching Settings: the applied library still plays.
5. Move or rename one clip outside the app, then open its (stale) entry: the message "This clip's file was not found in the library folder..." (Spanish if the UI is Spanish), black cover, no hang. Restore the file afterwards.
6. Known limit (0.4.1 evaluation): Core lists ONE game-folder level (`Game/clip.mp4`). With the library set to `~/Videos`, older recordings in `~/Videos/Shadowless/<Game>/` are two levels down and are not listed; set the library to `~/Videos/Shadowless` to see them.
7. Still open and separate: Core warning `no audio layout written for ... no layout was compiled at capture start` on a real recording (see KNOWN_ISSUES_0.4.0.md).
Report PASS/FAIL per step; for a FAIL return the `player:` / `mpv[` log lines.

## Part D: RC6 changes (still to check)
RC8 = RC5 + `61b1ba0` (preview deadlock fix: no blocking libmpv calls, opaque preview cover) + `151bef5` (Quick Editor audio groups) + RC8 polish (Spanish strings, shared-stream wording). Label `v0.4.0-rc8 · <revision>`.
1. Rapid switching between REAL clips of different resolutions and codecs (e.g. 1080p H.264, 1440p HEVC, a 10-bit clip if you have one) with the gallery, PageUp/PageDown and the < > buttons: each shows its own picture within a second or two, the header/duration/timeline follow, the app keeps answering.
2. Same while a game is using the GPU (hardware decode may fail to allocate; mpv then falls back). Expected: a brief "Loading preview…", then the picture (software decode) or "This clip's preview could not be loaded." Never a frozen app.
3. Preview failure never exposes live desktop content: during loading or failure the picture area is black with text, never the window/desktop behind. (Note anything else you see in that area, with the clip name.)
4. Real GSR recording: record ~30 s with your usual sources, open it in the Quick Editor > Audio: the groups (Game/Chat/Music/Microphone/PC) match what Settings > Audio had, with the right members in the grey detail line. Compare with `ffprobe -show_entries format_tags=shadowless_audio_layout <clip>` (present = recorded map).
5. Expand/collapse groups; untick a group and single tracks (As recorded): the timeline lanes ("Show audio tracks") follow; a group with a "(one shared stream)" track cannot be split (one checkbox/gain for the whole stream).
6. Export behaviour on COPIES (Save as new video), checking `ffprobe -select_streams a -show_entries stream=index:stream_tags=handler_name` on the result:
   - As recorded with one group unticked: exported track count = ticked tracks.
   - Grouped tracks: one track per group with members. Individual tracks: one per recorded stream. Merge to one track: exactly 1.
   - The original clip is unchanged (`sha256sum` before/after) in every case. Do NOT use Replace original for Grouped/Merge unless you accept losing the separate tracks (a confirmation is required).
7. An older clip without a recorded map: groups are shown as "guessed from track names" and only As recorded / Merge to one track are offered.
8. Carry-over from RC5 (unchanged, still to confirm): Settings > Storage accepts `~/Videos/Shadowless`; Alt+Z reopens on the Dashboard (Quick Editor: same clip/trim, paused); dirty Settings refuses hide; rounded player/editor.
- Still unverified by anyone: real GSR capture/finalization, the real portal picker with a dirty Settings page, Windows runtime. The corrections have not had an independent review.

## Logs and diagnostics
- `~/.local/share/shadowless-dev/core.log`, `overlay.log`, `app.log` (shared by all dev bundles; overwritten at each `up`).
- Save before restarting: `mkdir -p ~/shadowless-rc8-logs && cp ~/.local/share/shadowless-dev/*.log ~/shadowless-rc8-logs/`.
