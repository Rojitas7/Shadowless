# RC5 physical-test corrections (source only; RC6 NOT built)

Owner reported after RC5: (1) preview broken after switching clips in the Quick Editor (release blocker), (2) editor audio not grouped, (3) player/editor still busy.
Evidence pictures: `~/.local/share/dev-artifacts/shadowless/rc6-prep-evidence/` (the owner's own screenshots were not visible to the agent; the bug was reproduced independently).

## 1. Preview after clip switch (blocker): root cause and fix
**Reproduced** in private sway on the real NVIDIA GPU (NVDEC) with a 2560x1440 10-bit H.264 clip: the header kept the previous clip's data, duration 0:00, the picture area showed the previous clip's last frame and the whole app stopped answering.
**Cause:** the UI thread made SYNCHRONOUS libmpv calls (`mpv_get_property*` in the 100 ms tick, `mpv_set_property_string` for the video margins inside the render notifier, `mpv_set_property` for pause). On a clip switch mpv's core thread falls back from NVDEC to NVDEC-copy to VAAPI to software and, while reconfiguring the VO, waits for the render thread, which IS the UI thread, blocked inside the next sync call. All threads were in `futex_wait` (`ps -L`), mpv logged "mpv_render_context_render() not being called or stuck". When the hardware path fails to allocate (CUDA out of memory, e.g. a game is using the GPU) or the file is unsupported by NVDEC, this happens on any switch.
**Why the desktop showed through:** the picture area is a transparent hole by design (`background-color #00000000`, the dimmed game shows around the panel). If mpv draws nothing, the compositor shows the window behind.
**Fix (apps/shadowless-app/src/player.rs):** after `Mpv::new` the UI thread never blocks on libmpv: setters are `mpv_set_property_async`, state (time-pos, duration, pause, eof, aspect, video width, audio output, track-list) comes from observed properties drained with `mpv_wait_event(0)` into a cache (`Mpv::pump`), property events of the previous clip are ignored until START_FILE. A regression test forbids blocking calls in that file.
**Never expose the desktop:** `preview-state` (ready / loading / failed) drives an opaque cover in the editor and player picture areas until the CURRENT clip has produced video; END_FILE error or >12 s without video = "This clip's preview could not be loaded." If the render context is lost while a clip is open it is recreated and the clip reloaded at its position (paused).
**Verified:** `tools/dev/quit-e2e` P5 (6 clips: 8-bit H.264, HEVC 1080p60 3 audio, vertical no audio, 10-bit 1440p, rapid back-and-forth) and P6 (the former deadlock) with `E2E_BG='#ff00ff'`; P2 dirty-switch+discard; P3 hide/show then switch.
**Limits:** real GSR clips, a game using the GPU and the user's compositor were not available; the hardware fallback chain itself is mpv's. If a clip cannot be decoded at all the cover says so (the old code froze).

## 2. Audio groups in the Quick Editor
- The Audio popover now always shows the group tree (Game, Chat, Music, Microphone, PC, plus legacy groups) with expand/collapse, include/exclude per group and per track, gain per track (and per group in grouped layouts), member sources as the group's detail line, and a sentence explaining groups, sources and physical tracks.
- Layout strip: As recorded / Grouped tracks / Individual tracks / Merge to one track (recorded-map clips; backend unchanged: Core re-reads the map from the file). In As recorded the tree edits the physical tracks (the same state the timeline lanes use); group checkbox = all its tracks.
- Clips WITHOUT a recorded map (older recordings): tracks are sorted for DISPLAY into the five groups by track name (PC fallback), clearly labelled as a guess; only As recorded / Merge to one track are offered (grouped/individual need the real map). Nothing is written to the file.
- Legacy custom groups inside a recorded map keep their name (verified with "My old group") and export unchanged. Track names written by the recorder now appear in the flat track labels.
- Verified: A1 (three fixtures), A2 (expand/collapse, untick, four layouts), A3 (untick Chat, Save as new video: 3 audio tracks, original still 4). Unit tests in `editor_audio.rs`.

## 3. UX
- Player: control band padding 24/12 to 40/28 px and header padding 16 to 20 px (controls no longer hug the edges); overlay controls and auto-hide unchanged.
- Editor: top bar already reduced to Back, gallery toggle, name, Audio, Output, Save changes; no control removed without the owner's screenshot reference. Audio popover widened to 460 px and scrolls.
- NOT done: Medal/Windows-player-style redesign beyond spacing (no reference visible to the agent), Spanish translations of the new strings.
