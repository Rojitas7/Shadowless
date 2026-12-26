# Recording and replay in Core

`start` requests replay, `start recording` requests a standalone file,
and `start both` requests replay with the ability to attach a recording.
Core's supervisor owns one capture backend session at a time. Start commands
while a session is already running return an error. Use `stop` to end the
whole session.

| Backend | Replay and recording behavior | Pause and markers |
| --- | --- | --- |
| GSR on Arch Linux and CachyOS | `start both` supplies both `-r` and `-ro` and initially runs only the replay buffer. `record on` attaches a regular file to the existing encoder at its next keyframe. `record off` detaches and finalizes the file while replay continues. Replay saves remain available during the recording. | `start recording` supports pause and resume. GSR rejects pause in any replay session, including when a file is attached. Markers work in both recording modes with the bundled recorder's position request. |
| EngineHost on Windows 10 and 11 | With the recording protocol extension, `start recording` starts a standalone file and `start both` starts replay. `record on` attaches an OBS recording output to the replay encoders, and `record off` finalizes the recording while replay continues. Replay saves remain available while both outputs are active. | Standalone recording supports pause and resume through OBS. Combined mode rejects pause. EngineHost does not supply a recording position for markers. Existing chaptered clips and pending journals remain readable. |
| Core mock | Simulates both outputs independently. `start both` enables replay, and `record on/off` creates and closes a mock file in the clips directory. The mock's saves emit synthetic completion events. | Standalone mode simulates a pausable file clock. The mock can test journal writes and event ordering without a live capture. |

## Capabilities

Core adds `recording=<bool> pause=<bool> combined=<bool>` to `caps`, before the trailing `audio=` field (which stays last)
and includes the same three boolean fields in the top-level `capture-caps`
JSON object. `recording` enables standalone recording, `pause` enables
standalone pause and resume, and `combined` enables starting replay with
an attachable recording output. A missing field defaults to false.

## Effective state

Use `capture-state` → `capture-state <JSON object>`, or
`Client::capture_state()`, for an initial snapshot and after reconnect. The
fields are Core's readback of the session and its outputs.

- `replay_active` indicates an enabled replay session. EngineHost can report
  that it is still waiting for a game hook. The flag carries no buffer length
  or save-readiness guarantee.
- `recording_active` indicates a standalone recording or an attached regular
  file. In GSR combined mode, the recorder confirms attachment through its
  start notification. The `record on` and pause commands acknowledge requests
  before the recorder confirms the new state. EngineHost acknowledges
  attachment and pause after the corresponding OBS operation returns.
- `paused` indicates a paused recording file and clears when recording ends
  or the session stops, fails, or recovers.
- `replay_attachable` indicates an active session started in `both` mode,
  even before a recording is attached. Replay-only sessions report false.
  A missing field defaults to false.

Previously the supervisor exposed one `State` for the session plus
`RecordingChanged` and `PauseChanged` notifications. The launch configuration
returned by `capture-effective` carries settings, and overlay connections
also get replay and recording flags. The runtime fields live in the contracts
crate's `CaptureState`. Subscribe on another connection
for the existing `state`, `recording`, and `paused` updates. The control
stream reports `state replaying` for the combined session, then independent
`recording true/false` changes. Recovery relaunches the requested mode.
For a combined session this restores replay and requires a new `record on`
to attach another file.

## Windows EngineHost protocol

The private `hello` protocol stays at version 1. Core requires
`recordingProtocol: 1` and `recording: true` in the host's `caps` before it
requests either recording mode. It checks `pause: true` before sending pause
commands. Older hosts can still serve replay. They return Unsupported at the
Core boundary for recording modes, even if they carry the old OS-level
`recording` flag.

| Request or status | Recording extension |
| --- | --- |
| `replay-start` | Optional `mode` is `replay`, `recording`, or `both`. The default is replay. |
| `recording-set` | In combined mode, `on: true/false` attaches or detaches the regular file. |
| `recording-pause` | In standalone mode, `paused: true/false` pauses or resumes the file. |
| `status.replay` | `recordingActive` reports whether a file is attached. `recording` retains the terminal result of `recording-set` (off) or `replay-stop`, with the request `id`, `state` of `completed` or `failed`, and a `path` or `error`. Replay save results remain in `save`. |

Mutations use the existing request IDs and session generation. Standalone
startup uses the replay output for the existing OBS source-readiness path,
then attaches the file and releases replay before acknowledging start.
Rust validates the stop receipt and completed file before sending the same
`ClipSaved` event used by replay. Whole-session stop returns that event to
Core so it can process finalization before shutdown. If a replay save is
pending when a recording detaches, Core receives the replay result first.
A lost or failed receipt never announces the recording as saved. OBS keeps its existing
fragmented MP4 or MKV output and Core retains the existing publication
path. The GSR dynamic audio spool is specific to Linux.

The dashboard uses the same controls for both backends. When Core advertises
combined support, enabling replay from the dashboard sends `start both`.
On an attachable replay session, the Recording tile sends `record on/off`.
Pause is available only during standalone recording with advertised pause support.

## Save shortcut policy

Set `clip_while_recording` using the existing `set` command. This setting applies
immediately to `save`, the save shortcut, and overlay save requests.

| Value | During an active recording |
| --- | --- |
| `clip` | Request a replay save. This is the default. |
| `marker` | Add a recording marker with label `clip`. |
| `clip+marker` | Sample the recording position when Save is triggered, add a marker labeled `clip`, and request the replay save. Recommended when using both outputs. |

With no recording, all three values request a replay save. Standalone
recording has no replay buffer. In `clip+marker` mode, a backend with a
recording position saves the marker and the replay request reports its
usual unsupported error. Marker write
failures report an error and leave the recording running. In `clip+marker`
mode Core still requests the replay save.

The `marker` shortcut defaults to Ctrl+Shift+F9. Use `shortcut_marker` to
customize it. If an existing action uses that combination, it keeps the
binding and the marker shortcut starts unassigned. A press during an active,
unpaused recording adds an unlabeled marker to that recording. Paused
recordings refuse markers, and replay-only or idle sessions return
`NotRecording`. Replay saves never receive the recording's markers.
After finalization, Core embeds the journal's markers as chapters on a worker.
See [Recording chapters](CORE_MARKERS_CHAPTERS.md).

With an older GSR binary that lacks the private position request, Core
reports a marker error during recording. Recording and replay controls remain
available. The updated bundled GSR answers from the recording thread using
its pause-adjusted media clock and the attached file's first keyframe as the
origin. Markers before that keyframe use zero.
