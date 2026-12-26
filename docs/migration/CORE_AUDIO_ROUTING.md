# Core audio routing (U6)

The audio page uses the Core control endpoint. Each request, reply, and event
is one UTF-8 line within the 4096-byte limit including the newline. Follow the
same request and subscription model as [capture configuration](CORE_CAPTURE_CONFIG.md).
Settings are owned by Core and shared between replay and recording modes that
the backend supports.

## Commands

| Command | Success reply | Use |
| --- | --- | --- |
| `audio-caps` | `audio-caps <JSON object>` | Discover backend features and bounds. |
| `audio-catalog [offset]` | `audio-catalog {"entries":[...],"total":N,"next":N_or_null}` | Start with no offset or `0` for a fresh enumeration. Follow `next` on the same connection until null. Entries are sorted by kind and ID. |
| `audio-settings` | `audio-settings [key=value ...]` | Explicit saved preferences in wire syntax. An absent key follows its launch default. |
| `audio-apply key=value [key=value ...]` | `ok` | Validate and apply the complete batch. Each key may appear once. |
| `audio-effective` | `audio-effective {"effective":object_or_null,"restart_required":[]}` | Snapshot of the active session and staged changes. |
| `subscribe audio` | `ok`, then audio events | Dedicated connection for subsequent audio events. Subscribe first and query the snapshot on a request connection. |

An entry has `kind` (`output`, `input`, or `application`), `id` (an opaque
string), `label` (display text), and `default` (boolean). Use the ID for
settings. In the GSR catalog, outputs are output-monitor sources and
`default_output`. Inputs include `default_input`. Entries for apps can change
as streams start and stop. A catalog change event invalidates existing pages.
Restart enumeration at offset `0` after an invalidation or when the user
refreshes. A backend can return an empty catalog, `err Unsupported` when
discovery is unavailable, or a legacy `err ...` for a failed probe, malformed
offset, missing snapshot, or an entry too large for a frame.

`audio-caps` fields are:

| Field | Type and meaning |
| --- | --- |
| `max_tracks` | Number or null when the backend did not specify a limit. The API accepts tracks 1–6. |
| `per_app`, `separate_mic` | Booleans for application stems and a separate microphone stem. `per_app` is false only when application capture is explicitly unavailable. |
| `app_support` | `supported`, `unconfirmed` or `unsupported`. GSR reads it from `--info` (`supports_app_audio|yes/no`). `unconfirmed` = a recorder too old to answer, or a failed probe: application tracks are still attempted and the capture reports `ApplicationAudioUnconfirmed`. `unsupported` = explicitly unavailable (or the backend has no such capability). Absent from older Cores. |
| `first_free_system_slot` | Boolean. When true, an explicit enabled system stem uses the lowest numbered slot unoccupied by enabled microphone or app routes. |
| `process_audio_availability` | Backend reason string or null. Windows uses `Available`, `UnsupportedWindowsVersion`, or `SourceUnavailable`. GSR can report `PipeWireApplicationAudioUnavailable`. |
| `endpoints`, `applications` | Booleans for endpoint and application discovery. |
| `catalog_changes`, `meters` | Booleans for backend notifications and session telemetry. |
| `live_levels`, `live_devices` | Booleans for applying the corresponding settings to an active session. |
| `codecs` | Array of accepted codec IDs. |
| `bitrate_kbps`, `automatic_bitrate` | Inclusive `[min,max]` or null, and a boolean advertising the additional value `0`. |

## Settings

Encode IDs as UTF-8 percent escapes for bytes outside letters, digits and
`._-:@`. Encode the identities individually and keep the route/list
delimiters literal. For example:

```text
audio-apply audio_routes=1=system,2=app:My%20Game,2=app:Discord,3=mic app_audio_disabled=Discord mic_gain=75
```

| Key | Accepted values and default | Active session |
| --- | --- | --- |
| `audio_routes` | `auto` restores legacy routing. `-` selects no stems. Otherwise, comma-separated `N=system`, `N=mic`, or `N=app:ID`, with `N` from 1–6. System and mic may each be assigned once. The system slot is exclusive. A mic and multiple apps may share a non-system slot. Up to 12 distinct applications. | Restart |
| `system_audio` | `on`/`off`, also `true`/`false`. Defaults to enabled for the ordinary mixed plan and follows the system assignment for explicit routes. | Restart |
| `mic` | Same boolean syntax. Legacy mode uses the launch choice when unset and gives the mic its own track when enabled. An explicit mic route enables it when this preference is unset. | Restart |
| `app_audio` | Legacy comma-separated groups of `+`-joined application IDs. Up to four groups and 12 unique apps. Repeated apps use their first assignment. Empty or `-` clears. Apps take numbered stems after system and optional mic. Used with `audio_routes=auto`. | Restart |
| `app_audio_disabled` | Comma-separated list of up to 12 distinct routed IDs. `-` clears. IDs match assignments case-insensitively for ASCII. The assignment is retained when its stem is disabled. For static routing this controls capture of app stems, and a system mix can still contain that app. For dynamic routing it controls default inclusion. | Live for dynamic, restart for static |
| `isolate_apps` | Boolean. GSR can exclude enabled app stems from the system stem on the default output. Legacy grouped mode supports this for one app. Explicit mode also supports several apps. | Restart |
| `output_device`, `input_device` | Percent-encoded endpoint ID up to 256 bytes, or `default`. Legacy empty, `default_output`, and `default_input` tokens also select the default. | Live with `live_devices`, otherwise restart |
| `system_gain`, `mic_gain` | Integer 0–100 percent, normally 100. | Live with `live_levels`, otherwise restart |
| `system_mute`, `mic_mute` | Boolean, normally off. Mute retains the gain value. | Live with `live_levels`, otherwise restart |
| `mic_boost_db` | Integer 0–20 dB, normally 0. Applied alongside mic gain. | Live with `live_levels`, otherwise restart |
| `audio_codec` | `auto` follows the launch default. `aac` and `opus` require a matching advertised codec. | Restart |
| `audio_bitrate_kbps` | Integer 32–512 within the advertised inclusive range. `0` selects automatic bitrate when advertised. | Restart |

An application ID is 1–128 UTF-8 bytes, with a nonblank value. IDs cannot
contain control characters or `|`. Windows explicit app IDs resolve to
executable basenames, optionally including the `.exe` extension. Core rejects
duplicate normalized executables in enabled Windows routes. Source toggles
limit their assigned stems. To enable a system or mic stem in explicit mode,
include its route and leave the enable field unset or turn it on. Turning it
off keeps the assignment. Saved explicit routing takes precedence over legacy
groups. Existing `set KEY VALUE` calls also accept audio settings, and the
Unix `audio-devices` query retains the legacy device and application tokens.

## Atomic apply and errors

Core validates the complete candidate before touching live audio. A batch
with live and restart-only settings updates just the live subset and stages
the rest. Core atomically replaces the settings file if persistence is
configured, then publishes the new preferences and effective state. If the
backend rejects the live update, Core keeps the prior preferences and session
controls. If the file replacement fails after the update, Core restores the
previous controls. When delivery or restoration is uncertain, Core fences
that backend session and recovers from its last committed session snapshot.
An explicit stop/start applies staged settings. Automatic recovery retains
the existing session snapshot, including committed live updates.

Apply errors use `err audio-apply {"code":"...","key":"...","message":"..."}`.
`key` is empty for batch-level failures.

| Code | Meaning |
| --- | --- |
| `syntax` | Empty batch or token without `=`. |
| `unknown-setting` | Key outside the audio settings list. |
| `duplicate-setting` | Key repeated in the batch. |
| `invalid-value` | Invalid token, malformed or duplicate route, or value outside general bounds. |
| `out-of-range` | Track or bitrate outside the backend bounds. |
| `reserved-system-slot` | The enabled Windows system stem is assigned somewhere other than the first free slot. |
| `unsupported` | Codec or bitrate capability unavailable. |
| `capabilities` | Failed to query backend capabilities. |
| `persist` | Failed to stage or replace preferences, or preferences exceed the line limit. |
| `backend` | The live change failed or was rejected. |
| `unknown-result` | The command outcome could not be confirmed. Core fences the session. |

## Effective state and events

The `effective` object has `mode` (`mixed` or `tracks`), `tracks` (null for
mixed, otherwise an array), `system_audio`, `mic`, `isolate_apps`,
`output_device`, `input_device`, `system_gain`, `system_mute`, `mic_gain`,
`mic_mute`, `mic_boost_db`, `audio_codec`, `audio_bitrate_kbps`, and
`fallback` (array of reason strings). A track row has `number`, `role`
(`system`, `microphone`, or `application`), and `id` for applications.
Several rows may share a track. An empty array means video-only. A null field
represents an unset or unconfirmed value. An empty endpoint string represents
the OS default. Effective values are selected controls, including on hosts
which provide no exact physical endpoint readback.

`restart_required` lists changed settings held for the next session. It
reports `audio_routes` for changes to the stem layout, including legacy group
or app inclusion edits. Differences between saved preferences and fallback
values are described by `fallback`. The effective object is null when there
is no active capture, including during recovery.

| Event | Payload and handling |
| --- | --- |
| `event audio-effective <JSON object>` | Same shape as `audio-effective`. Sent for changed session snapshots, changed restart requirements, and session end. |
| `event audio-catalog-changed` | Invalidate the catalog and requery at offset 0. No payload. |
| `event audio-meters <JSON array>` | Rows contain `kind`, `id`, and `peak` as an integer 0–1000 (0 is silence and 1000 is full scale). Large samples can span several events and a slow consumer can miss samples. An empty array clears meters. |

The legacy coarse `audio-degraded` event remains on the ordinary control
feed for backend routing downgrades. Audio events use the dedicated feed.

## Backend behavior

- **GSR on Arch Linux and CachyOS.** Catalog queries use the recorder's
  `--list-audio-devices` and `--list-application-audio`. App routing requires
  the recorder's PipeWire feature. Refresh the catalog by querying offset 0.
  The existing recorder has no catalog-change or meter feed for static
  routing. Core writes a private, atomically replaced gain file for compatible
  recorders. The mic has separate gain, mute, and boost. See the GSR dynamic
  audio section for the current levels contract.
  The device and routing settings apply at restart and are reported as such
  in `audio-effective`. GSR accepts AAC or Opus, bitrate 32–320 kbps or 0,
  with the bundled defaults Opus and automatic bitrate.
- **Windows 10/11 through EngineHost.** Existing replay-start settings
  carry device IDs, source enables, level controls, routes, AAC/Opus, and
  bitrate 64–512 kbps. Opus selects MKV and AAC selects MP4. Windows process
  loopback requires build 20348 or later and a registered OBS source. Saved
  advanced layouts fall back to mixed audio with their source enables
  preserved when the gate or source is unavailable. EngineHost status
  supplies the actual stem layout and can report a dropped system stem.
  Existing EngineHost builds lack discovery, meters, and live audio mutation.
  Core advertises those capabilities as false and publishes level and device
  edits as restart-required until a host implements the opt-in protocol.

Fallback codes include `UnsupportedWindowsVersion`, `SourceUnavailable`,
`PerAppUnavailable`, `SeparateMicUnavailable`,
`PipeWireApplicationAudioUnavailable`, `TrackLimit`, `ReservedSystemSlot`,
`NoFreeSystemTrack`, `IsolationUnavailable`, `OutputDeviceUnavailable`,
`InputDeviceUnavailable`, `NoDefaultOutput`, `NoDefaultInput`,
`DeviceCatalogUnavailable`, `AudioCodecUnavailable`,
`AudioBitrateUnavailable`, and `AudioBitrateAdjusted`. GSR falls back to
the corresponding default if a stored device disappears and leaves that
source out when a default is also unavailable. The saved ID is retained.

### EngineHost opt-in protocol

Core recognizes optional booleans under `caps.audioRouting` named
`endpoints`, `applications`, `catalogChanges`, `meters`, `liveLevels`, and
`liveDevices`. Their absence means false. A compatible host can implement:

- `{"cmd":"audio-catalog","id":N}` returning
  `{"ev":"audio-catalog","id":N,"generation":G,"entries":[...]}` using the
  catalog row shape above. The query is read-only for the host mutation fence.
- `audioCatalogRevision` on polled status replies. A change during capture
  invalidates the Core catalog. `replay.audioMeters` uses the Core meter row
  shape and supplies a sample during capture.
- `{"cmd":"replay-audio-update","id":N,"generation":G,"settings":{...}}`
  with changed fields from `systemAudioDeviceId`, `microphoneDeviceId`,
  `systemAudioVolume`, `systemAudioMuted`, `microphoneVolume`,
  `microphoneMuted`, and `microphoneBoostDb`. It uses the same correlated
  success/error fence as other replay mutations and keeps the generation.
  A rejection needs to leave all controls unchanged. A successful reply
  acknowledges the entire batch and allows Core to commit it.

The Rust client exposes typed capabilities, catalog pages, effective state
and audio events. Use `apply_audio` for settings, passing raw device IDs and
escaping individual IDs in list settings before joining them. The returned
`io::Error` can carry the shared `ApplyError` via `get_ref()`.

## Application tracks that cannot be captured

The saved settings are never rewritten by a capture degradation. At each start Core resolves the saved routes against what the backend reports:

| `app_support` | Effective capture | `fallback` | `skipped_apps` |
| --- | --- | --- | --- |
| `supported` | Application tracks as configured. | none | `[]` |
| `unconfirmed` | Application tracks as configured (the recorder resolves `app:<name>` itself). | `ApplicationAudioUnconfirmed` (informational: no toast) | `[]` |
| `unsupported` | The application tracks are skipped. System and microphone routes keep their own tracks; the plan is **not** turned into mixed system audio and nothing is substituted. | `ApplicationAudioUnavailable` | the skipped application IDs |

`audio-effective` carries `fallback` and `skipped_apps`. A skipped app returns by itself when support does, because only the effective plan changes. Core sends one overlay toast per distinct condition (`Application audio unavailable`, listing the apps); restarting capture under the same condition is silent, and the memory clears when the condition does. `unconfirmed` is shown only in the state, never as a toast.

## GSR dynamic audio

### Capability negotiation

Core reads the `shadowless_*` keys from `section=system_info`. At every
managed launch, including an automatic restart, Core opens the recorder
executable and uses that open file for both `--info` and execution. A package
replacement or symlink retarget cannot substitute a different executable
between probe and start.

Dynamic audio requires contract version 1, `shadowless_dynamic_audio|1`, a
positive `shadowless_dynamic_audio_max_apps`, and the `shadowless_audio_manifest`,
`shadowless_audio_overflow`, and `shadowless_audio_spool_commit` feature bits.
The dynamic limit counts dedicated app stems. Legacy `caps tracks=Some(6)`
and `audio-caps.max_tracks` describe the static track limit.

- `audio_routing=auto` preserves explicit CLI and stored static routes,
  groups, and legacy app lists. For unqualified GSR launches it currently
  selects the named static device plan. After the release gates are met,
  set `DYNAMIC_AUDIO_DEFAULT` in `crates/core/src/serve_unix.rs` to `true`
  to make compatible Linux sessions choose dynamic audio automatically.
- With automatic dynamic audio enabled, missing capabilities and a selected
  output device keep the session on static audio. The effective snapshot
  includes `ReducedCapabilityStaticAudio` and the reason. Explicit
  `audio_routing=dynamic` fails before launch when capability negotiation
  fails. Explicit dynamic routing uses all outputs and reports
  `DynamicAudioUsesAllOutputs` when a device preference exists.
- `audio_routing=static` selects the named PC and microphone device plan.
  `audio_routing=legacy` selects the existing mixed or manual plan. Turning
  off system audio leaves the separately enabled microphone available.
- Windows 10 and 11 preserve the setting and use EngineHost routing.
  `audio-effective.linux_audio_routing_available` reports platform support.

`audio-caps` exposes the dynamic limit in `dynamic_audio_tracks`, support in
`dynamic_audio` and `engine_contract`, and the rejection reason in
`dynamic_audio_unavailable`. The active snapshot includes
`dynamic_audio_blocked`, `registered_stems`, and
`dynamic_audio_confirmed`. Confirmation becomes true on a dynamic engine
registration, overflow, or finalization event. Contract v1 has no ready
event for an empty replay session, so its confirmation can stay false after
the IPC listener starts.

### Activation and live choices

Only the managed recorder inherits `SHADOWLESS_DYNAMIC_AUDIO=1`, the private
absolute `SHADOWLESS_AUDIO_SPOOL_DIR`, `SHADOWLESS_AUDIO_APPS_FILE` and
`SHADOWLESS_GAME_AUDIO_APP`. A contract-v1 launch also inherits
`SHADOWLESS_GSR_PARENT_PID` set to Core's PID. Probes clear all session
variables. Dynamic audio passes one named `PC (other)` placeholder and a
named `Microphone` track when the microphone is enabled and available. The
recorder replaces the PC placeholder with its unassigned-source route.

Core opens and journals a private `.shadowless-spool/<session-id>/` under
the effective clips root before each dynamic launch. The adapter receives
the leased directory through the launch context.
[Core audio spool and recovery](CORE_SPOOL_RECOVERY.md)

Core creates the apps file before launch and atomically replaces it as
preferences or registered application names change. Its shape is
`{"PipeWire app name":{"game":false,"included":true}}`. The file uses the
saved spelling at launch and the recorder's registered spelling when known.
The current engine compares the escaped spelling case-insensitively for ASCII,
including names with quotes and backslashes. Core rejects control characters
in configured identities and exposes invalid recorder audio records as
degradation. The include flag describes default inclusion in the
recorded track metadata. The engine still captures the stem so the source
remains available for editing. The PC remainder captures unassigned audio
and engine-reported overflow, with distinct registered application stems.

### Groups and settings

The default groups are Game, Chat, Music, Microphone and PC. Microphone is a
device group. Explicit per-app choices take precedence over the detected
game name, then the first matching custom rule, then built-in rules. An
explicit non-game choice skips Game rules and still evaluates the remaining
rules in order.
The game name comes from Core's existing focused-game catalog hook at
session start. Advanced game detection remains scheduled for 0.4.1.

Built-in Chat matches apps such as Discord, TeamSpeak, Microsoft Teams, Zoom
and Mumble. Music matches Spotify, mpv, VLC, Rhythmbox, Strawberry and Tidal,
among others. Unmatched names go to PC. Name matching is ASCII
case-insensitive, consistent with the existing GSR and Core app identity
handling.

`audio_rules` is an ordered JSON list. A bare match or a `contains:` prefix
matches a substring, and `exact:` matches the full name.

```json
[
  {"match":"exact:Discord Beta","group":"chat"},
  {"match":"contains:Web Player","group":"music"}
]
```

`audio_app_choices` is a JSON object with the same shape as the engine's
apps file. Use these values as percent-encoded settings tokens through
`audio-apply` and `audio-settings`. An empty list or object clears that
setting. `app_audio_disabled` remains readable and applies when an app has
no new explicit choice. The new fields extend the existing settings format.
Stored routes, groups and legacy recordings require no migration.

### Events

Core parses the recorder's `gsr info: shadowless-audio-*` log lines and emits
the following frames to `subscribe audio` clients.

| Frame | Payload |
|---|---|
| `event audio-app <json>` | `{"name":"Discord","game":false,"group":"chat","included":true}`. `game` is the recorder flag at registration. `group` and `included` reflect Core's current classification and choice. |
| `event audio-app-failed <json>` | `{"name":"Discord","reason":"..."}`. Registration failed for the named source. |
| `event audio-overflow <json>` | `{"name":"Discord"}`. The recorder routed the app into the shared PC remainder. |
| `event audio-finalizing` | The recorder reported finalization progress. |
| `event audio-finalized <json>` | `{"path":"/absolute/clip.mkv","streams":4}`. The recorder reported completion. |
| `event audio-finalize-failed <json>` | The recorder retained recording data after a failed finalization. |
| `event audio-mic <json>` | `{"available":false,"source":"alsa_input.example"}` for mic loss and restoration. |
| `event audio-degraded <json>` | Router loss, unrepresentable recorder metadata, or omitted overflow identities. |
| `event audio-layout-unavailable <json>` | The clip remains readable after Core could not verify or attach its layout. |

`event finalization-progress`, `event clip`, the recording state and the
existing commands retain their formats. Reconnecting clients can read the
microphone status, capped overflow counters, and bounded degradation and
layout history via `audio-effective`. History that did not fit is counted
in `omitted` or indicated by `metadata_omitted`.

Heartbeats renew the adapter's inactivity window up to eight windows per
reply or exit wait. Core still processes stop synchronously. A missing or
failed dynamic recording finalization report suppresses the success event.
Managed recordings also require Core spool verification before publication.
Current engine `commit.json` handoff remains an open release gate in the
[Phase B disposition](CORE_REVIEW_PHASE_B.md).

### Recorded layout

Before Core verifies and cleans a recording spool, it retains one manifest
snapshot matched to the output path. The layout builder checks each manifest
stem's absolute FFmpeg stream index against the final suffix, then writes
audio-only ordinals into `shadowless_audio_layout` v1. Present titles must
agree with the mapped slots. Fixed static slots and a matching manifest can
supply missing titles. Replay layouts use the titles on that output.

The v1 PC remainder is a shared `pc-other` group whose sources are `system`
and `unknown mixed sources`. The recorder does not report per-output overflow
membership. Session overflow events remain available as diagnostics. Disabled
app sources preserve their legacy `App (off):` and `Game (off):` titles.
Core uses a separate v1 key only when the legacy source key would collide
with a literal app identity. A stable
identity across inclusion changes still needs separate title or inclusion
metadata in the layout model.

### Levels

Core enables the private levels file only when contract v1 advertises
`shadowless_live_gain|1`. A running GSR session exposes its supported controls
in `audio-caps.live_gain_roles`. Dynamic audio supports PC and Game gain.
Dynamic non-Game stems follow PC gain, so a separate Music gain is unsupported.
For static plans Core enables the engine's four-track selector when an exact
`Game` or `Music` track is present. A separately managed mic supports gain,
mute and boost. Mic recovery requires `shadowless_mic_hotplug|1`.

A batch with an unsupported live gain returns `err audio-apply` with
`code=unsupported` and leaves the saved and effective settings intact.
For supported controls, Core atomically replaces the file with
`system microphone game music
` in linear units. Game and Music inherit
the PC controls until individually set. The engine reads the file
asynchronously. The protocol has no PCM readback.
