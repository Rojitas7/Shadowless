# Physical GSR test 2026-12-09: findings (the run FAILED its isolation requirements)

Evidence classes: **log** = portal/system journal and scripts (not recordings); **synthetic** = generated fixtures; **not inspected** = the recordings, which may contain desktop content and were not opened, decoded or uploaded after the first numeric probe. They stay in `/tmp/shadowless-physical-20261209/clips/` until the owner decides.

## What happened
- Portal log (log): `Selection output: [SELECTION]r/screen:DP-1` then one `SHAREDATA`. The whole output DP-1 was shared, not the pattern window. The recordings are 1920x1080 (the monitor size; the window was 948x1024). Whether the picker choice came from the owner or a picker default is unknown; the harness could not tell either way.
- Audio was audible and ran until it was killed by hand; closing the pattern window changed nothing; there was no watchdog.

## Harness defects (static review of the first scripts, now retired in `physical-20261209/retired/`)
1. Tones were played with `ffplay` and `PULSE_SINK=...`. SDL on a PipeWire system may ignore `PULSE_SINK` and use the default output, which here is the owner's USB headset. The "route to sink" check printed nothing (a broken awk match), so the failure to isolate went unnoticed: the harness did not fail closed.
2. Tones had `-t 600` (ten minutes) and were stopped only by the script's own teardown, which ran after ~2 minutes of fixed sleeps. No tone had a lifetime tied to the session.
3. The script never looked at the pattern window after starting it. Closing it was invisible. Fixed `sleep` calls drove the sequence.
4. Capture target: Core always passes `-w portal` to GSR (`gsr-adapter/backend.rs`), so what is captured is exactly what the portal returns. Core/GSR cannot request "this window only", and nothing in the harness verified the returned selection. Hyprland's portal returned a screen selection.
5. No independent maximum duration; cleanup was a `trap EXIT` that did run, but nothing bounded a run that stalled before `start` returned.
6. `core serve --audio tracks:...` (CLI override) was used for the audio plan; see metadata below.

## v2 harness (static only, NOT run): `physical-20261209/run.sh`, `audio-up.sh`, `audio-down.sh`
- Tones: `ffmpeg ... -f pulse -device shadowless_test_sink`: the sink is the explicit output device (an absent sink is an error, never a default-sink fallback). After 2 s every `SlTone*` sink input is checked through `pactl -f json` to be on the test sink; otherwise everything is torn down and the run exits non-zero. Each tone has `timeout 150`.
- A watchdog subshell ends the whole run after 150 s; `trap` on EXIT/INT/TERM/HUP, idempotent cleanup; cleanup also runs when `audio-up` or the window check fails.
- After `start`, the journal is read: the selection must match `[SELECTION]r/window`; otherwise the recorder is stopped and clips are removed before anything is saved (the stop-before-save order is the point; a screen selection is still a transient full-display capture while the picker returns, which the script cannot prevent; only the owner choosing a window prevents it).
- The window is polled every second; if it disappears the session ends.
- Still unverifiable by script: that the window really is the only content (a window capture of a window with transparent areas shows the desktop behind it on some compositors). Treat any future run as needing the owner's own check of the result.
- Needs the owner's explicit new authorisation. Do not run it before that.

## Recording metadata: no layout tag, no stream names
Paths (all go through `Core::handle_event` -> `Event::ClipSaved` and `stop_capture_with_layout`): Instant Replay save and normal recording stop both reach `queue_clip_layout`; the container is irrelevant to the hook (MP4 needs `+use_metadata_tags`, MKV takes global tags natively; the media layer applies the right flags for both). The hook writes only when a layout was compiled at start AND the backend later confirmed the requested plan (`AudioEffective` with an identical plan, no fallback, no skipped app).
- Synthetic evidence: a unit test (`capture_layout_tests`) proves a layout is compiled only when the plan matches the configured groups; an injected plan (such as the CLI `--audio tracks:` override of `core serve`) with default groups compiles to none, so the clip keeps plain `Track N` streams by design.
- Most likely cause for THESE clips (static reading, `requested_audio`): the harness ran on fresh settings with only the CLI plan `tracks:1=app:SlTone1,2=app:SlTone2`. Stored groups win over the launch plan; with none stored the layout compiles against the default groups, which do not match that plan, so no layout (and no group-chosen stream names) is produced by design. Not provable without the clips; the real app with groups configured in Settings is the case that matters and is still unverified on real GSR.
- Other possible reasons (plan never confirmed effective, clip older than capture) are now distinguishable from the log.
- (older wording) UNCONFIRMED for the real GSR clip: which of {no layout compiled, plan never confirmed effective, clip older than capture} applied. Core now logs the exact reason whenever a saved clip gets no layout ("no audio layout written for <file>: <why>"); the next authorised run (or the real app with groups configured) will show it without reading the recording.
- Verified synthetic: the tagged 3-stream MP4 fixture is read by the editor and drives the hierarchy.
- Release status: whether the real app + GSR path writes the layout for a clip from groups configured in Settings remains **unverified on real GSR**. Do not describe it as working.

## DTS warning
`Application provided invalid, non monotonically increasing dts to muxer in stream 0: N >= N` appears when decoding a valid variable-frame-rate H.264 MP4 to `-f null`: reproduced with a synthetic clip whose frame times jitter by a few ms (`ffprobe` finds no duplicate packet DTS in it). It is the null muxer re-timestamping VFR video, not evidence of corrupted output. Not proven for the private clips (not inspected). Opening the real clip in the editor/exporting with Replace is the practical test for the owner.

## Hardware encoder
`nvidia-smi pmon` listed no encoder activity for the recorder in the sample taken (sampled for a few seconds, ambiguous). Encoder use is therefore NOT demonstrated. GSR was started with `-k h264 -fallback-cpu-encoding no`, so a CPU fallback was disabled, which implies a GPU encoder, but that is an inference.
