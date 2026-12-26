# Shadowless 0.4.0 rc1 (private development bundle, NOT a release)
Source revision: see REVISION (dev/0.4.0-unified). Installed bundle `shadowless-dev-bundle-0.4.0-dev` (4b8ae67) and `...-rollback` are untouched; roll back by simply using them again.

## Start / stop (this bundle shares the runtime dir, config and clips folder with the installed dev bundle: run only ONE at a time)
1. Stop the old one: `~/.local/share/shadowless-dev-bundle-0.4.0-dev/shadowless-dev.sh down`
2. Start this one: `~/.local/share/shadowless-dev-bundle-0.4.0-rc1/shadowless-dev.sh up --gsr`  (real recorder, portal picker; plain `up` = mock capture)
3. Open the dashboard: Alt+Z (or `shadowless-dev.sh ui` / `shadowless-dev.sh toggle`).  Stop: `shadowless-dev.sh down`.
Logs: ~/.local/share/shadowless-dev/{core,app,overlay}.log. Only share them when you choose to; Core logs the reason whenever a saved clip gets no audio layout ("no audio layout written for ...").
Before recording with audio groups, set them up in Settings > Audio (groups win over the launch audio plan; with no groups stored, `--gsr` runs with `SHADOWLESS_DEV_AUDIO` default `none` = no audio). To test audio: `SHADOWLESS_DEV_AUDIO=mixed shadowless-dev.sh up --gsr` only if you do not use groups.
Nothing here records by itself; no capture starts without you. When the portal picker appears choose what YOU want captured.

## Checklist (tick as you go; note anything odd)
- [ ] Overlay: Alt+Z shows/hides; Esc closes; dashboard opens at the library.
- [ ] Monitor selection: Settings > Video > Display lists your monitor; pick it; hint text sane.
- [ ] Instant Replay: Start, wait ~30 s, Save; toast "Clip saved"; clip appears in the library.
- [ ] Recording: start/stop a recording; marker button adds a marker; clip appears.
- [ ] Audio groups: create Game/Chat/Music/Mic groups, assign sources, record with a visible tone/app; check the recorded track names in the Quick Editor.
- [ ] Layout metadata: open the clip in the Quick Editor: Audio panel shows As recorded / Grouped / Individual / Single mix; shared (pre-mixed) streams say "one shared stream". If absent, check core.log for the "no audio layout written" reason.
- [ ] Quick Editor video: preview shows VIDEO (not blank), seek, play/pause, trim handles, zoom.
- [ ] Alt+Z persistence: edit (trim, mute a group), Alt+Z away and back: edit state, panels and playhead restored (playhead must NOT jump to 0:00).
- [ ] Export while hidden: Save as new video, Alt+Z during the export; export finishes; one output file; toast shown.
- [ ] Grouped export: Audio > Grouped; output has one track per group; names/order right; check A/V sync by ear/eye on a clap or beep.
- [ ] Individual / Single mix export; mute a group; per-group gain; "Prevent clipping" advisory text.
- [ ] Replace and Restore: Replace original (tick the confirmation); original recoverable from Recovery; Restore returns byte-identical file; the confirmation resets after changing the layout or hiding the overlay.
- [ ] MP4 and MKV: record/export both containers; both open in the Quick Editor with the same audio hierarchy.
- [ ] Hardware encoder: while recording run `nvidia-smi pmon -c 5 -s u` (look for the enc column on gpu-screen-recorder), and note codec via `ffprobe -show_streams`. GSR runs with CPU fallback disabled.
- [ ] After the session: `shadowless-dev.sh down`; check no leftover `gpu-screen-recorder`/`ffmpeg` processes.
Please send logs/clips only if you want them looked at.
