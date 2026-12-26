# Core capture configuration

The local Core control protocol uses UTF-8 lines. The limit is 4096 bytes
including the newline. Commands below use the existing Core control endpoint.
Use separate connections for requests and subscriptions.

## Commands and replies

| Command | Successful reply | Purpose |
| --- | --- | --- |
| `capture-caps` | `capture-caps <JSON object>` | Choices and limits for the current backend. |
| `capture-catalog [offset]` | `capture-catalog <JSON object>` | Paged monitor, GPU and encoder catalog. The default offset is `0`. |
| `capture-settings` | `capture-settings [key=value ...]` | Explicitly saved capture preferences. Omitted keys use launch defaults. |
| `settings` | `settings key=value ...` | Saved preferences and legacy display defaults. New fields appear when explicitly stored. |
| `apply key=value [key=value ...]` | `ok` | Validate and commit one batch of capture settings. |
| `set <key> <value>` | `ok` | Legacy single-setting command. New capture keys also work here. |
| `capture-storage` | `capture-storage <JSON object>` | Current clips root and volume space. |
| `capture-effective` | `capture-effective <JSON object or null>` | Latest backend-accepted launch configuration. |
| `subscribe capture` | `ok`, then `event capture-effective <JSON object or null>` | Dedicated live capture-configuration feed. Query `capture-effective` on a request connection for the initial snapshot. |

The capability object contains `default_source` and `monitor_capture_method`
(strings or null), `sources`,
`codecs`, `containers`, `fps_values`, `resolutions`, `replay_secs_values`,
`size_limit_mb_values` (arrays), `video_bitrate_step` (integer in kbps),
and `editable_output` and `private_output` (booleans). `fps`,
`video_bitrate_kbps`, `dimensions`, and `replay_secs` carry inclusive
`[min,max]` pairs or null for an unavailable range. A nonempty numeric values
array restricts its range to the listed values. Resolution dimensions apply to
both axes and require even values. An empty `size_limit_mb_values` array means
Core can store the preference and the backend does not enforce it.

Catalog pages have `total`, `next` (integer offset or null), and `entries`.
Follow `next` until null. Refresh from zero after hotplug because each request
can see a new catalog.

- Monitor entry: `{"kind":"monitor","id":"DP-1","name":"DP-1","width":2560,"height":1440,"primary":true,"selectable":true}`.
  `primary` can be null when the backend has no primary designation. GSR's
  direct default is its first usable monitor. A nonselectable entry is
  informational and cannot be used as a direct source.
- GPU entry: `{"kind":"gpu","id":"/dev/dri/card1","name":"nvidia"}`.
- Encoder entry: `{"kind":"encoder","id":"h264"}`. Use the separate `codecs`
  array for the selectable codec setting.

Storage replies have `root` (native absolute path), `free_bytes` (caller
available), `used_bytes` (used on the volume), and `total_bytes`. Volume usage
includes files outside the clips library. If the default root has yet to be
created, Core measures its nearest existing parent volume.

## Settings

Use `capture-caps` for available choices. `capture_source` and `output_root`
accept UTF-8 percent escaping using `%XX` for each byte. Escape spaces,
percent signs, path separators, and other punctuation when constructing the
wire line. For example, `apply output_root=%2Fhome%2Fme%2FSaved%20Clips fps=60`.

| Key | Wire value and bounds | Default and behavior |
| --- | --- | --- |
| `capture_source` | `auto`, `portal`, `focused`, `monitor:<catalog-id>`, `window:0x<XID>`, `desktop`, `game`. A catalog id is a selectable connector name. An XID is 1–8 hex digits and nonzero. | `auto` uses the engine launch source. `portal` asks the system picker for a window or screen when authorization is needed. `focused` tracks the focused X11 window. `desktop` and `game` are EngineHost modes. |
| `codec` | `h264`, `hevc`, `av1` from `codecs`. | GSR defaults to H.264 when available. EngineHost retains its launch default. |
| `container` | `mp4` or `mkv` from `containers`. | GSR defaults to MP4. EngineHost exposes its current container, derived from its audio codec. |
| `fps` | Integer 24–240, additionally restricted by `fps` and `fps_values`. | GSR defaults to 30. EngineHost retains its launch default, normally 60. |
| `video_bitrate_kbps` | Integer 0–100000, additionally restricted by the advertised range and step. | 0 is adaptive. GSR uses 1 kbps steps and selects CBR for positive values. EngineHost uses 1000 kbps steps. |
| `resolution` | `source` or even `WIDTHxHEIGHT` with each dimension 2–8192, additionally restricted by `dimensions` or `resolutions`. | GSR uses source size unless configured. Focused-window capture requires a size and uses 1920×1080 for `source`. EngineHost presets are 1280×720, 1920×1080, 2560×1440 and 3840×2160. With no preference it retains the launch configuration. |
| `replay_secs` | Integer 5–900, additionally restricted by `replay_secs` and `replay_secs_values`. | GSR uses its CLI duration when explicitly supplied, otherwise the saved duration or 10 seconds. EngineHost normally defaults to 300 and supports 15, 30, 60, 120, 300, 600 and 900. |
| `replay_on_launch` | `on` or `off` (`true` and `false` are accepted). | Off when unset. Opt-in makes one replay-start request when Core launches. Applying it has no immediate start or stop effect. |
| `output_root` | An existing writable absolute directory, or `default` to clear the override. The percent-escaped path is limited to 1024 bytes. A symlink or reparse point at the directory leaf is rejected. | The launch-configured clips directory is the default. GSR requires a private directory owned by Core's user with mode 0700. Files stay in their original folders. Capture, library and media commands switch together after the running session ends, or immediately when idle. The ordinary `event library-changed` reports the library switch. |
| `size_limit_mb` | Integer 0–100000 and, if advertised, a member of `size_limit_mb_values`. | 0 is adaptive. This is the **replay buffer limit**, not a library quota. GSR stores this preference and still uses a time-based buffer. EngineHost supports 0, 250, 500, 1000, 2000, 5000 and 10000 MB. |

`apply` accepts the keys in this table. Values are validated against the
current advertised options. A transaction can change any subset of keys, with
each key appearing once. Core validates the candidate without changing runtime
state, replaces the settings file atomically if persistence is configured,
then publishes the new preferences. A failed request keeps the previous file,
memory settings, and clips root. Existing `set` behavior remains for legacy
capture preferences, including FPS 24–144, codec, replay length, and size limit.
Legacy preferences and older settings files are resolved at launch.

A capture start takes a snapshot of the preferences. Edits during an active
session apply at the next explicit start. Automatic recovery retains the
session's snapshot and resolves it again against current backend capabilities.
Unavailable choices and narrowed ranges can produce a fallback without changing
the saved preference. A start can still fail if the backend cannot open a
source, use an encoder, or obtain authorization.

Apply failures use `err apply {"code":"...","key":"...","message":"..."}`.
The key is empty for a batch-level error.

| Code | Meaning |
| --- | --- |
| `syntax` | Empty batch or missing `=`. |
| `unknown-setting` | Key is outside the capture batch. |
| `duplicate-setting` | A key appears twice. |
| `invalid-value` | Invalid syntax or value outside the general setting bounds. |
| `unsupported` | The backend did not advertise the choice or setting. |
| `out-of-range` | Value is outside the backend's range, step, or discrete options. |
| `output-unavailable` | The directory is missing, inaccessible, or fails the backend directory policy. |
| `capabilities` | Core could not query the capture backend. |
| `persist` | Core could not replace the settings file or the resulting settings reply would exceed the line limit. |

Other commands use legacy `err ...` replies. Storage can report `Unsupported`
when Core has no clips directory, or a filesystem error when volume telemetry
is unavailable. A catalog can report a malformed offset or an oversized entry.

## Effective state and platform coverage

The effective object contains `capture_source`, `codec`, `container`, `fps`,
`video_bitrate_kbps`, `resolution`, `replay_secs`, `size_limit_mb`,
`output_root`, and `adjusted`. `adjusted` lists the keys Core or the backend
changed or ignored while computing the launch configuration. Compare these
values with `capture-settings` to show saved and active preferences. A null field
means Core has no supported or confirmed value. Numeric FPS and bitrate
represent accepted targets where available. They are distinct from measured
frame rates and throughput.

Core emits a snapshot when capture starts and whenever the backend reports an
effective change. It emits JSON null when the snapshot is cleared on stop or
failure, including during recovery. Legacy control and overlay subscriptions
keep their existing event sets.

- **Arch Linux and CachyOS (GSR).** The recorder's `--info` supplies monitor
  connectors and dimensions, the active GPU identity, codecs and container
  choices. Numeric bounds are the adapter's supported input envelope. Actual
  encoder limits can be narrower. On Wayland the portal owns screen and window
  selection, including any restored grant. Its selected surface identity and
  native dimensions are unavailable through GSR IPC. Direct monitor selection
  is available on the non-KMS X11 NVIDIA path. X11 window capture uses an XID
  or the focused window. GSR has no native window inventory or OS primary
  designation on Wayland. The backend reports any recognized codec fallback
  from the recorder log.
- **Windows 10 and 11 (EngineHost).** Core uses the existing `caps`,
  `replay-start`, and `status` messages. Host capture-source flags and the
  replay settings schema determine available options. The current host reports
  no monitor, GPU, or encoder catalog. The host reports active codec in replay
  status. Effective runtime bitrate and native dimensions are unavailable.
  Settings unsupported by the installed host remain saved for a compatible
  backend.

For the active replay, recording, and pause flags, use the
[`capture-state` runtime snapshot](CORE_RECORDING_REPLAY.md#effective-state).

## Rust client

Use `Client::capture_capabilities`, `capture_catalog`, `capture_storage`,
`capture_settings`, `apply_capture`, `effective_capture`, and `subscribe_capture`.
`capture_settings` decodes escaped source ids and paths.
`apply_capture` accepts raw key/value pairs and escapes values for the wire.
Server apply errors are accessible as `shadowless_client::ApplyError` through
`io::Error::get_ref()`. The capture subscription consumes a dedicated client
and yields `Option<EffectiveCapture>` snapshots. Existing start, stop, save,
settings, and subscription methods retain their signatures.
