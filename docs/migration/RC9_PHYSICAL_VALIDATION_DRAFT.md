# Shadowless 0.4.0-rc9: physical validation (DRAFT, not approved)

Draft prepared 2026-12-10; Part C filled the same day after the H1/H5/H6 Core adoption (see Part C status). **No RC9 bundle exists.** RC9 is built only after H1 (dynamic-audio
readiness ack), H5 (stem inventory/journaled publication/cleanup) and H6 (pathname races) are fixed and independently
reviewed, and after the owner approves this plan. Sections marked *(pending H…)* are completed once those fixes land.

Same bundle rules as RC8 (`docs/migration/RC8_PHYSICAL_VALIDATION.md`, "What is shared" and "Start / stop / rollback"):
one shared dev data/config set, one dev Core at a time, nothing installed, stable app untouched.

Everything below was verified only with synthetic media, mocked IPC/transport and a private headless compositor. Each item
says what that covered and what only a physical run can show.

## Part A: carried over from RC8
Re-run RC8 Part A 1-14 and the Replace-original check (regressions in overlay, Escape, tray, Quick Editor, export-on-quit).

## Part B: new in RC9 (mock backend unless marked GSR)
1. **Settings → Input, default off.** Fresh settings: Input shows "Input overlay is off" and no device list. With the overlay
   off, `ls -l /proc/$(pgrep -f 'shadowless-core serve')/fd | grep /dev/input` prints nothing. *(Automated: layout `none`
   opens no device; this checks the real process.)*
2. **Layout preview.** Choose each layout: the preview matches it; Size/Opacity sliders change it; Cancel restores the
   previous layout. No device is read for the preview.
3. **Grant access (polkit).** Choose a layout, select your keyboard and mouse, tick the consent box, Grant access…: the
   polkit dialog appears once; after success `/etc/udev/rules.d/71-shadowless-input-access.rules` lists only the selected
   devices; status turns "Reading the selected input devices". Cancel the dialog once: "The request was cancelled.", no rule
   written. Revoke removes the rule. *(Never run in automation: pkexec and the helper were only mocked.)*
4. **Live HUD.** With access granted and Instant Replay on (mock is enough), the HUD appears in the chosen corner at the chosen
   size/opacity and lights the keys you press; it hides when the dashboard is open and when capture stops. Unplug/replug the
   keyboard: HUD recovers or the status explains why.
5. **Sidecar (GSR).** Enable "Save pressed keys with each clip", save a real replay while pressing W/Shift/Space/mouse: a
   `<clip>.inputs.json` appears; the Media Player shows the keys in sync with the video (seek back and forth); the keyboard
   button hides/shows them. With the full-keyboard layout the warning text is shown. Delete the clip: the sidecar goes to
   the Trash with it.
6. **DualSense (if available).** Same as 4-5 with the DualSense layout, including hotplug.
7. **Media Player mixer.** On a real multi-track clip: mixer button next to the volume opens the anchored popover; groups
   expand to the physical tracks; mute/solo/gain are audible; popover stays inside the panel at small window sizes.
8. **Quick Editor groups.** On a real grouped recording: "Show audio tracks" lists group headers; expanding shows each
   track's waveform matching what you hear; unticking in the timeline and in the Audio panel stays in sync; the four export
   layouts produce the expected track count (`ffprobe -show_streams`). *(pending H5 for clips recorded with dynamic stems)*
9. **About and diagnostics.** About popup version pill opens Settings → About. "Export diagnostics…" into a folder you pick:
   ZIP contains README.txt, report.txt, log.txt; `unzip -p <zip> | grep -c "$USER\|/home/"` prints 0. Nothing is uploaded.
10. **Updates (dev build).** About says in-app updates are off; Check is not offered. *(Public-build updater: mocked transport
    only. A live check against GitHub Releases and a real AppImage replacement need a separate owner-approved run with a
    public-updates build; not part of RC9.)*
11. **Launch at login on Hyprland.** Back up `~/.config/hypr/hyprland.conf` first. Enable Start with the system: one
    `# BEGIN SHADOWLESS AUTOSTART` block appears (an old 0.3 block is replaced, not duplicated); log out/in: Shadowless dev
    starts. Disable: the block is gone and the rest of the file is byte-identical to the backup (`diff`).
12. **Spanish.** Switch to ES: Settings → Input/About, update/input/diagnostics statuses and quit dialogs are in Spanish.

## Part C: audio blockers (H1/H5/H6, GSR, dynamic audio explicitly enabled)
Status 2026-12-10 (late):
- **Core side:** the grouped reviews G1 and G2 found 1 high and 3 mediums, fixed in e42a979. Their re-review found 2
  mediums, fixed in 5502bd0; the focused re-review `gfix2` is pending.
- **Engine side:** G3 found five open mediums (engine-fix4), and they block RC9. See `H1_H7_REVIEW_COVERAGE.md`.
- **Order:** the controlled physical engine test (`PHYSICAL_ENGINE_TEST_PLAN.md`, separate from RC9) runs before
  engine-fix4.
- **Physical test 1 (2026-12-10):** it stopped before capture with `Audio spool: Not a directory`. The cause was a
  clips folder under a symlinked ancestor (the bundle's `runs/current`). This is fixed in Core (see
  `PHYSICAL_ENGINE_TEST_PLAN.md`); RC9 must also pass with a symlinked `~/Videos`.
- **Owner requirement:** RC9 runs the full native Wayland layer-shell experience: the `shadowless-overlay` layer
  surface, Alt+Z menu, toasts and in-game indicator, as in RC8. A conventional app window alone does not pass RC9.
  The physical engine test bundle uses the plain window only because it isolates the engine.
Coverage: `docs/migration/H1_H7_REVIEW_COVERAGE.md`. Hardware-free evidence only until this part runs.
1. **Ready (H1).** Start Instant Replay with dynamic audio: `audio-effective` shows `dynamic_audio_ready: true` and
   `dynamic_audio_confirmed: true` within the startup timeout. Start an app afterwards: its stem appears. Run an older
   engine build (no `shadowless_audio_ready`): `dynamic_audio_confirmed` stays false and `dynamic_audio_ready` is null.
2. **Recording inventory (H5).** Record 30 s with two apps and the mic, then stop. The clip is published, `ffprobe -show_streams`
   matches the stems, and the session spool directory is gone.
3. **Replay inventory (H5).** Save a replay with two apps. The clip is published with no `audio-layout-unavailable` event.
4. **Kill during finalization (H5/H6).** `kill -9` the dev Core (only that PID) while a long recording finalizes, then restart.
   The recording is either already complete, with the spool removed and no second audio remux, or listed as recoverable.
   Nothing is deleted without a matching receipt.
5. **Output-folder change and rename (H6).** Change the clips folder between two recordings, then restart: both
   sessions are found. Rename the recording file during finalization: nothing is lost and the spool is retained.
