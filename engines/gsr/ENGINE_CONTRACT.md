# Shadowless engine contract, version 1

The interface between Core (`crates/gsr-adapter`) and the patched `gpu-screen-recorder` in this directory.
Everything here is **confirmed from source** unless marked *(assumption)*. Stock GSR implements none of it.

## Capability probe

`gpu-screen-recorder --info` prints `key|value` lines. A patched engine adds, in `section=system_info`:

| Line | Meaning |
|---|---|
| `shadowless_engine_contract|1` | Contract version. Core refuses a higher major version. |
| `shadowless_recording_position|1` | The `shadowless-recording-position` IPC request exists. |
| `shadowless_dynamic_audio|1` | Dynamic application audio can run (built with `GSR_APP_AUDIO`, PipeWire reachable). `0` when PipeWire is unavailable. |
| `shadowless_dynamic_audio_max_apps|64` | Application stems per session. Two more slots are reserved (PC remainder, microphone). |
| `shadowless_audio_manifest|1` | Atomic version 1 spool manifest and terminal finalization event. |
| `shadowless_audio_spool_commit|1` | Durable spool registration and remux commit journal. |
| `shadowless_audio_overflow|1` | Applications beyond the stem cap are mixed into `PC (other)`. |
| `shadowless_audio_ready|1` | Positive startup acknowledgement for a dynamic session. |
| `shadowless_audio_terminal_inventory|1` | Terminal recording and replay save results carry per-stream packet inventory. |
| `shadowless_audio_commit_cleanup|1` | Durable publication receipt in the manifest and automatic retirement of the engine commit journal. |
| `shadowless_capture_overlays|1` | The recorder accepts managed image and animation layers for SDR capture. |

A missing `shadowless_engine_contract` line means stock GSR. **Core must not set the variables below for such an
engine**: stock GSR ignores them and would silently record without dynamic audio. When dynamic audio was requested
and the line is absent, Core reports the engine as unsuitable instead of falling back.

## Activation and inputs (environment of the recorder process)

| Variable | Effect |
|---|---|
| `SHADOWLESS_DYNAMIC_AUDIO=1` | Enables dynamic application stems. The engine supplies one desktop remainder titled `PC (other)` and keeps the configured `Microphone` input. Fails fast with an error if PipeWire or application-audio support is missing. |
| `SHADOWLESS_AUDIO_SPOOL_DIR=/abs/dir` | Directory that receives `shadowless-audio-XXXXXX/` stem spools. Must exist and be absolute (otherwise recording fails to start). Core creates and owns the private per-session parent. Unset: `/tmp`. |
| `SHADOWLESS_AUDIO_APPS_FILE=/abs/file.json` | Live per-application choices: `{"<app name>": {"game": bool, "included": bool}}`, read once per discovery tick. Matching is case-insensitive. An invalid or unreadable snapshot leaves the last valid choices in effect. |
| `SHADOWLESS_GAME_AUDIO_APP=<name>` | Application that starts classified as game audio (case-insensitive). |
| `SHADOWLESS_GSR_PARENT_PID=<pid>` (>1) | Managed launch: the recorder exits (125) if its parent is not that pid and dies with its parent (`PR_SET_PDEATHSIG`). Unset: stock behaviour. |
| `SHADOWLESS_CAPTURE_OVERLAYS_FILE=/abs/file` | The adapter's private scene snapshot for live capture overlays. |

The capture overlay snapshot begins with `SL1\n`. Each following line is
`x<TAB>y<TAB>width<TAB>height<TAB>opacity<TAB>absolute path\n`. Geometry
uses ten-thousandths of the canvas and opacity uses percent. Entries run
from topmost to bottommost. A header-only snapshot disables composition.
The adapter replaces the complete file atomically. GSR decodes media on
a worker and draws the resulting RGBA textures into the recorder's
RGB framebuffer before video conversion. Both output modes use this
framebuffer. Missing or invalid media is skipped independently.

## Track model

* Track titles are written as the stream `title` and `handler_name` (MP4 and Matroska): `Microphone`, `PC (other)`,
  `App: <name>` and `Game: <name>`. `included: false` adds `(off)` before the colon in the title. Capture continues and choice changes preserve the stem index.
* `PC (other)` receives non-application streams and applications beyond the 64-stem cap. An application
  with a dedicated stem is excluded from the remainder. Nameless playback is mixed into the remainder.
  Virtual output nodes are excluded to avoid collecting loopbacks and capture-generated audio. Identities are case-insensitive and keep their
  assigned capture stream index for the session, including after a disconnect.
* Dynamic mode permits up to 66 input arguments. The engine supplies exactly one remainder track. The
  optional `Microphone` track must hold one device selector, either `default_input` or the configured managed
  microphone source. App selectors, default output and named monitor sources are rejected in that track.
* Failed app setup leaves capture and replay running. The engine reports the source and fails the affected
  recording save if it cannot include that source. A registered app whose spool cannot open remains
  available in replay. The failed recording retains its base and available spools.

## Clock and replay

* All stems share the pause-aware media clock. A stem discovered late starts at its media-clock offset
  (`track->initial_frames`, whole audio frames); the encoder timestamps are shifted by the same amount and the
  capture thread no longer pads silence from time 0 for it.
* Replay saves snapshot the registered tracks, map stable stream indices to contiguous output streams and keep the
  video clock origin for late or reopened sources. Dynamic replay drops whole audio packets starting before
  the video origin, including straddling packets. Dynamic RAM retains a predecessor keyframe within the
  configured GOP margin. If a video stall fills the ring behind its final keyframe, replay retains that
  decodable window until a new keyframe starts the next window.
* With dynamic audio disabled, replay uses the upstream first-packet normalization, per-track audio offsets,
  and packet-based RAM retention. Static device and app selection uses the upstream combined PipeWire
  stream when merged, and the literal application selector has no special meaning.

## Dynamic app-route lifecycle in 0.4.0

* **Ready.** `shadowless-audio-ready` acknowledges dynamic session initialization
  with a connected native router. Apps can be discovered and linked later.
  Registration assigns the stem a stable index. A route becomes ready when
  all required owned links are bound and negotiated. Link callbacks can
  establish full readiness between recorder polls. Declared stereo needs
  at least two source channels and coverage on both destination sides.
  Genuine mono and unspecified layouts can start with one source channel.
* **Late PTS.** A late stem starts at its whole-frame registration offset on the
  shared media clock. Replay retains the video origin. The engine leaves the
  interval before the stem's first packet empty and can encode silence after
  registration while PCM is unavailable.
* **First-attempt grace.** The 0.5 s timer starts when reconciliation first
  finds an eligible node's active route unready. Individual channel retries
  share this timer. Full readiness before the deadline clears setup on the
  last link event, including when the next poll runs after the deadline. A node
  leaving within the grace period normally clears setup as well. When setup
  reaches the deadline, an outage starts at the first failed attempt. A loss
  after full readiness enters route history. Discovery and preparation before
  the first attempt are outside the timer.
* **Established coverage.** A surviving source with a missing channel keeps
  its outage open until its required per-side coverage returns or a confirmed
  new mapping is fully ready. Compatible replacement ports can restore
  coverage. A changed channel count declared by the source or a genuine mono
  output can confirm a new layout.
  State-only node updates preserve the route. A metadata change that forces a
  live eligible source to move records any gap until its new route is ready.
  When a source becomes virtual, routing eligibility ends and any existing
  outage closes at the transition. Earlier saves can still overlap that
  retained interval.
* **Save fence.** Replay and recording validate route outages after a PipeWire
  round trip, including any pending departure confirmation, with a shared
  one-second deadline per save. Failure to fence rejects the save. Native
  link notifications lack an audio-loss timestamp. A loss can reach back to
  the initial route attempt until a fence verifies the first ready route,
  and to the latest verified healthy checkpoint thereafter. Background polls
  request a checkpoint only when an established healthy route can advance
  its watermark. Pause entry and saves still request their own fences.
  Graph checkpoints cover event ordering and cannot measure PCM continuity.
* **Ordinary departure.** Playback-node removal can end a source normally while
  its registered stem remains on the timeline. The router treats a link loss
  as possible teardown when it can request confirmation from PipeWire. If the
  node disappears before confirmation and less than 0.5 s after the observed
  loss, the pending interval is discarded. Confirmed losses and expired setup
  are retained for save-overlap checks, including after later recovery.
* **Loss before departure.** A real outage on an established route can be
  mistaken for teardown when node removal arrives before the confirmation
  reply, typically within one PipeWire round trip. A save spanning the lost PCM
  can succeed without a route omission. This ambiguity remains in 0.4.0.
  A fix is planned for 0.4.1.

## Recording lifecycle

* Dynamic `-ro` requires replay mode. Dynamic recording uses a newly created regular local file.
  A simultaneous recording snapshots the first base video keyframe and latches a pause-aware media end at
  STOP. It leaves only that output in its stop drain for up to 150 ms of wall time. Replay and its encoders
  keep running. Shared codecs are never sent EOF for an individual output. The base and stems detach under
  one encoder destination lock. The remux enforces the latched end and checks the saved packet coverage.
  A stop before the first keyframe fails the recording save. Global STOP flushes the shared encoders
  and closes all outputs.
* Continuous or simultaneous recording writes each stem to `<spool>/shadowless-audio-XXXXXX/<n>.mkv` and, when
  recording stops, a worker remuxes base file + stems (stream copy) into `<recording>.dynamic-shadowless-audio-XXXXXX`, validates it and
  replaces the recording. Needs free space of about one recording size on the recording's volume.
* A base, spool, manifest or remux write failure prevents publication. The engine keeps the available base,
  stems and manifest. The deferred stop request reports failure and carries no successful recording path.
  A simultaneous recording can stop accepting packets while the background finalizer is still working.
  Its terminal failure also reaches a later global STOP, even if the per-file reply has already been sent.
* Route validation excludes overlap confined to a pause, including a pause
  still open at STOP. An outage crossing into recorded time fails validation.
  A graph checkpoint at pause entry helps establish whether an untimestamped
  loss began during the pause. If its conservative interval extends into
  recorded time, validation still fails.
* The remux keeps the base muxer selection, settings, chapters, metadata policy and regular-file mode.
  It checks per-stream packet counts and timestamp coverage after reopening the stage, including when the
  base has zero separate stems. Required A/V coverage allows up to 250 ms for startup and encoder tails.
  Whole audio packets crossing the end beyond container rounding are dropped. A short or empty required
  stem, or reordered video crossing the stop boundary, fails the save and leaves recovery media.
* With a Core-provided spool root, the engine leaves the spool directory available after finalization for
  layout and verified publication. With the default temporary root, successful finalization cleans it up.
  Core owns crash recovery using its session journal and the remaining spool files.

### Spool manifest

The engine writes `<spool>/shadowless-audio-XXXXXX/manifest.json` using a temporary sibling and atomic
rename and syncs the directory. It publishes a manifest at start and durably lists a stem with
`"state":"pending"` before opening its spool. Once the header and file are synced, the next manifest
drops the pending flag. The base path and inode, clock origin and final media end are recorded as they
become known. The manifest retains the final titles and physical indices for layout.

```json
{"version":1,"base":"/clips/recording.mkv","origin_us":0,"stems":[{"index":0,"file":"0.mkv","kind":"app","name":"App: Discord","app":"Discord","game":false,"stream_index":3,"first_audio_frame_us":2000000}]}
```

* `base` is an absolute path or `null` before the file is known. `origin_us` is the base video origin on
  the capture clock. It is zero for continuous recording and `null` until the first base keyframe is known
  for a recording started alongside replay.
* `index` and `file` identify a spool inside the directory. `kind` is `app`, `remainder`, or `microphone`.
  `app` is the application identity or `null` for a non-app stem. A microphone already in the base file
  has no spool entry.
* `stream_index` is the zero-based index in the remuxed file, with base streams first. `first_audio_frame_us`
  is the whole-frame registration offset on the capture clock, before encoder priming and remux trimming.

### Remux commit and recovery

The engine closes and syncs the spools and base before remux. Its version 1 `commit.json`
records the absolute `base` and `stage` paths, `base_dev`/`base_ino`, `stage_dev`/`stage_ino`,
`end_us` and `state`. The base and stage share a directory. After validating ownership of the
session and these paths, recovery can distinguish the following states.

| State | Evidence and retry |
|---|---|
| Writing | The journal reserves the stage name before creation, with zero stage identity until the engine records the actual identity. The stage is unverified. Preserve the base and spools. A recovery owner may discard a partial stage only after validating its ownership and identity. Preserve an unidentified stage for inspection. |
| Staged | Stage contents and the containing directory are synced, and the stage passed validation. If the base still matches its original identity and the stage matches the staged identity, recovery may replace the base once and sync the base directory. If the base already matches the staged identity, sync the directory and continue with publication cleanup. |
| Published | The base points to the verified stage and its parent directory is synced. The cleanup step installs the manifest receipt before retiring the journal. |
| Cleaned | The manifest receipt matches the output identity. The engine removed `commit.json` and its scratch files and synced the spool directory. The receipt remains with the stems in Core-managed sessions. |

The publication receipt lives in the top-level object of the session's installed
`manifest.json` with `version` equal to the JSON integer `1`. Its `base` field is the
absolute output path as a JSON string. Both `published_dev` and `published_ino` are
unquoted unsigned JSON integers, written in decimal from the verified stage's
`st_dev` and `st_ino`. After validating the session and `base` path, recovery checks
that `lstat(base)` identifies a regular file whose device and inode exactly match
both receipt values. That match proves publication even after journal retirement.

The engine syncs the verified stage and its directory before replacement. It syncs
the base's parent directory after replacement, then fsyncs the updated manifest
temporary file, renames it to `manifest.json`, and fsyncs the spool directory. Only
then does it unlink the journal and its scratch file and sync the spool directory
again.

Publication and cleanup are idempotent for the same validated identities. Treat any other base identity
as a conflict and retain all inputs. With a matching published identity, never remux the stems onto the
base again. A kill during a metadata update can leave a partial `.commit.tmp` or `.manifest-published`.
Use only the last installed journal or manifest. Those temporary siblings belong to the engine cleanup
step and can be replaced on retry. An `incomplete` marker may accompany a reported failure. A matching
published identity still takes precedence over that marker. A kill before a muxer trailer can leave
unreadable media.

The engine emits terminal success after durable journal retirement. Core verifies the finished output
against the terminal inventory and manifest, then owns removal of the managed spool media and session
directory. For interrupted engine publication, Core's existing recovery must retain data until it
understands the journal states and manifest receipt. That reader is outside this engine patch series.
Older v1 engines can leave `prepared` or `committed` journals. Require
`shadowless_audio_commit_cleanup|1` for the cleanup contract above.

## Events

Existing events use the recorder log prefix `gsr info: `. The new
`shadowless-audio-ready`, `shadowless-audio-recording-result` and
`shadowless-audio-replay-finalized` events use `gsr info: shadowless-engine-contract: `.
For example, the ready line begins
`gsr info: shadowless-engine-contract: shadowless-audio-ready: `.
This keeps the existing v1 log reader compatible with the additional events.

* `shadowless-audio-app: {"name":"<escaped>","game":<bool>}` when an application stem is registered.
* `shadowless-audio-app-failed: {"name":"<escaped>","reason":"<code>"}` when an optional stem is dropped.
* `shadowless-audio-overflow: {"name":"<escaped>"}` once per overflow identity after all matching
  nodes have bound and negotiated their required links. Link loss or rejection triggers reconciliation
  and retry. An observed outage still missing after 500 ms reports `reason:"route-unavailable"` on
  evaluation. Retained route outages affect overlapping recording saves, even after recovery.
* `shadowless-audio-overflow-limit: further identities mixed into the remainder` when overflow name
  reporting exceeds its storage bounds. The links remain eligible for routing.
* `shadowless-audio-ready: {"mode":"replay","spool":"/absolute/path"}` once after dynamic
  audio startup and while the native router is connected. `replay` covers replay with any number of
  apps, including zero. `both` covers replay with record-on support configured. Both replay modes
  report the configured spool root. `recording` reports the active recording's engine spool directory.
  Core can require this acknowledgement in addition to `--info` before confirming dynamic mode.
  Readiness covers initialization. Source availability and save completeness are tracked by later events.
* `shadowless-audio-router-failed: PipeWire connection lost` once when the native router loses its server.
  Routing retries within a live connection. After server loss the capture may continue, but replay and
  affected recording saves fail and identify the router loss. Restart the recorder with a new native router
  to restore dynamic application audio. A recovered Pulse microphone does not restore native app routes.
* `shadowless-audio-finalizing: progress` at the start of finalization and at most every 2 s while copying.
* `shadowless-audio-recording-result` carries the terminal recording result below. Success also emits
  the v1 summary `shadowless-audio-finalized: {"path":"/absolute/recording.mkv","streams":N}`.
  Failure also emits the v1 summary
  `shadowless-audio-finalize-failed: {"path":"/absolute/recording.mkv","spool":"/absolute/spool"}`.
* `shadowless-audio-replay-finalized` carries the terminal result for a replay save, including a failed start
  or an incomplete packet window. The event precedes the existing saved-path callback and IPC result.
  Before publication, dynamic replay validation rereads the staged video and audio streams and checks
  their packet counts and timestamp coverage. Per-application `route-unavailable` outages that overlap
  the saved replay window are reported as warnings in `omitted` while keeping the valid video and
  healthy audio streams (the affected app's stem stays silent for its uncovered span; it is never
  rerouted to whole-PC capture). Fatal omissions (`router-disconnected`, `route-fence-failed`,
  `PipeWire route history`, `audio-thread-failed`, `discovery-pending-at-save`, overflowed omissions,
  or packet validation failures) reject the replay and leave no published path.
  A router disconnect affects all subsequent saves in the session.
  A failed deferred `save-replay` IPC reply uses the existing `data` field for
  the failure message, including the affected audio source and reason when known.

```json
{"path":"/clips/Replay.mkv","streams":2,"success":true,"reason":null,"stems":[{"index":1,"title":"PC (other)","spool":null,"packets":140,"duration_us":2986000,"status":"included","reason":null}],"omitted":[],"additional_omissions":0}
```

`path` names the recording base or replay output, or is null before an output path is assigned.
`streams` is the total successful output stream count including video. It is zero on failure.
`stems` contains the expected audio streams, including audio already in the base. `index` is the
zero-based output stream index. `title` is the intended track title even when metadata is excluded.
`spool` is the absolute input stem path, or null for base or replay audio. `duration_us` spans
the first retained packet timestamp to the last retained packet end, on the output clock. Packet
counts describe retained packets, not decoded PCM. A failed result can report zero for streams whose
packets could not be counted. On failure, `failed` identifies a stream with a specific problem and
`unpublished` marks the other streams of the unsuccessful output. `omitted` lists source titles
and reasons for sources without a mapped stream. When identities exceed diagnostic capacity,
`additional_omissions` records the omitted diagnostics. Any omission or missing coverage prevents
success. Packet and stream inventory can be checked against the saved file before publication.
The inventory travels on a single log line. A reader must allow for JSON escaping of up to 66
full spool paths and 66 omitted source titles. A 2 MiB line bound covers these events on Linux.
The Core adapter must recognize the new event names and allow their larger lines when negotiating
these capability bits.

## IPC

* `shadowless-recording-position` replies `<microseconds> <path>` for the active recording or `idle`. The reply is
  produced on the recorder thread, uses the media clock and excludes paused time.
* With dynamic audio enabled, generated recording and replay names avoid existing files and `<name>.markers.json` sidecars.

## Source-level application exclusion (0.4.1)

Applications marked `included:false` in the live choices file are excluded at the PipeWire routing source
(`src/pipewire_audio.c`, `src/recorder/recorder.c`):
* `gsr_pipewire_audio_should_link` rejects any excluded application node for every route (dedicated stem,
  `PC (other)` remainder, and static/inverted routes), covering startup, late-appearing streams, restarts,
  multi-stream browsers, and device changes.
* Dynamic discovery (`recorder_select_app`) skips allocating a new stem for an already-excluded application;
  re-including the application live allows discovery to allocate and link it on the next poll.
* Live exclusion of a routed application immediately removes its owned stem and remainder links and clears
  pending route-loss state so intentional unlinking never reports `route-unavailable`. Patch `0414`'s
  zero-gain gate remains as defense-in-depth while any buffered stem PCM drains.

## Not part of version 1

KMS helper staging (`deferred/0901`).

## Physical acceptance

Phase F needs an audio server and capture hardware to verify PipeWire link transitions and real mixed
overflow, gain and timing for stock merged sources, pause/resume and late-stem A/V alignment, replay
retention under capture load, and finalization of real continuous and simultaneous recordings. The
hardware-free fixtures exercise the clock, routing decisions, replay packet storage, deferred STOP
result, and on-disk manifest and remux behavior with synthetic media.

## Live gain and microphone recovery (contract version 1, additive)

These additions use engine contract version 1. The `--info` system section
advertises `shadowless_live_gain|1` and `shadowless_mic_hotplug|1`. These
lines describe engine support and are independent of the current audio
server, microphone availability, and dynamic application-audio capability.

### Recorder environment

| Variable | Behavior |
|---|---|
| `SHADOWLESS_AUDIO_LEVELS_FILE` | Absolute path to Core's private levels file. Unset or empty uses unity gain. |
| `SHADOWLESS_MICROPHONE_SOURCE` | The case-sensitive device selector in `-a`, after stripping an optional `device:` prefix. A matching device input receives microphone gain and recovers in place. Unset or empty leaves device inputs on the regular GSR path. Pass `name:Microphone` for this track in dynamic mode as required by the engine track contract. |
| `SHADOWLESS_MICROPHONE_FOLLOW_DEFAULT=1` | Resolve the current default input for the matching microphone and switch when the audio server changes it. An explicit source stays pinned when this flag is unset or any other value. The legacy `default_input` selector always follows the default. The environment identifies an existing input and does not create a track by itself. |
| `SHADOWLESS_FOUR_TRACK_AUDIO=1` | Use the game and music values for static tracks titled exactly `Game` and `Music`. Other static sources use system gain, with microphone gain taking precedence on the selected input. Dynamic stems use the live game flag for game gain and system gain for other application stems and PC remainder. |

Core atomically replaces the levels file with one line of space-separated
linear multipliers, `system microphone game music\n`. System, game and music
are in [0, 1] and microphone is in [0, 10]. Zero mutes, one is unity. The
legacy two-value line sets system and microphone and resets game and music
to unity. Spaces or tabs, an optional final newline, and CRLF are accepted.
The file must be regular and at most 256 bytes. Bad counts, extra tokens,
non-finite values, out-of-range values, embedded NUL bytes, and read failures
retain the last valid tuple. Startup defaults all gains to one.

The engine shares one cached tuple across tracks and attempts a read at most
once per 60 ms, including failed reads. A background reader keeps levels file I/O off the
capture threads. Changes affect PCM captured after the refresh. Gain applies to owned resampler output before mixing or encoding
with saturation for signed PCM. Floating-point boost scales the samples
without an added limiter. The levels file changes neither playback volume nor
audio-device volume.

### Microphone events and recovery

The engine emits informational log lines of this form:

```text
gsr info: shadowless-audio-mic: {"state":"lost","source":"alsa_input.usb_example"}
gsr info: shadowless-audio-mic: {"state":"restored","source":"alsa_input.usb_example"}
```

The source is the JSON-escaped Pulse source name, or the configured selector
if a default has yet to resolve. `lost` refers to the source that was active
or whose open failed. `restored` follows the first complete PCM chunk,
including the initial successful open. Repeated failures produce one loss
event per outage. A default switch emits loss for the old source and
restoration for the new source. Temporary underflow alone does not emit loss.

The capture thread opens a direct record stream using the Pulse protocol
(PipeWire-Pulse on supported Linux desktops). It watches source removal and
default changes, confirms the exact source before connecting, and checks
the stream's source index before consuming PCM. Monitor sources are rejected.
A pinned source keeps its identity across retries and does not fall back to
another input. This path needs no virtual sink, loopback, audio-server
autostart or writes to the desktop's audio settings.

Connection and lookup operations are asynchronous. Failed attempts retry
after 500 ms with a one-second deadline for each asynchronous open step.
While disconnected, the thread fills elapsed capture-clock frames with
silence, including when a microphone is missing at launch. Pausing still
suppresses frame submission. Reopening discards the old stream's partial
PCM chunk and keeps track PTS and encoder state. Managed mic and dynamic
capture use a coherent pause generation and drop stale PCM across pause
boundaries. Microphone reconnect padding uses the last known latency and
resets drift estimation when PCM resumes. A source returning between
polls or changing names on reattachment can affect when it becomes usable.
An explicit selection requires the original name to return.

The Pulse approach uses the same source names as GSR device enumeration
without requiring the optional PipeWire application router for mic-only
recordings. It uses a dedicated client, an acknowledged subscription and nonblocking
reads so reconnect work runs beside capture-clock silence. Default-follow
periodically refreshes the cached source even without notifications and
retries failed lookups. A mainloop error discards the failed loop before reconnecting.
A chunk containing only a Pulse hole supplies silence without declaring the microphone restored. A capture
thread that cannot initialize its microphone or resampler logs an error
and makes dynamic saves fail. The existing CLI
still enumerates the server at startup for device inputs. Managed mic source
validation tolerates absence at that point. A managed microphone in a stock merged device-and-app track
is rejected with a diagnostic. Use a separate microphone track for managed gain and reconnect. Windows capture uses its own
engine and is outside this extension.

Hardware-free fixtures cover gains, parsing, refresh, source selection,
stream transitions and silence frame counts. Physical validation on Arch
Linux and CachyOS must still confirm server notification behavior, reappearing
and changing default inputs, privacy indicators, and audible A/V sync through
unplug, pause, and reconnect in both replay and recording.

### Residual Phase B risks

The native application router retries links within a live PipeWire connection. A server restart still
requires recreating the router. Virtual application outputs and channel layouts without supported port
names need physical acceptance. The application registration event describes stem ownership. Verified
routing is reported separately through overflow and route-failure events.

The stop drain shares encoders with replay. Physical marker tests must establish its effect on A/V
boundaries, encoder delay and reordered frames across formats. Also validate paused mic reconnect,
default device notifications and drift compensation on real hardware. Nonblocking audio-server
polls bound protocol waits. Kernel or filesystem stalls can still delay spool commits, the single
choices read per tick, and muxer I/O. Recording paths must stay in an engine-owned directory because
FFmpeg reopens reserved paths and path checks cannot exclude a concurrent external replacement.
