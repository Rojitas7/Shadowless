# Windows audio parity in 0.4.0

Windows Core sends `replay-start.settings` to EngineHost. EngineHost deserializes
and normalizes the linked Engine `Config`, then starts the same OBS replay graph
used in 0.3. The table’s status describes the preview before this change.
File links point to the current implementation.

| Windows 0.3 field | Windows 0.4 setting | `replay-start.settings` key | Preview status and EngineHost behavior |
| --- | --- | --- | --- |
| `CaptureSystemAudio` | `system_audio` | `captureSystemAudio` | **OK.** Enables device loopback in simple mode and the System complement in Advanced mode. [Legacy config](../../src/Shadowless/Config.cs#L53), [Core source toggles](../../crates/core/src/engine_host/replay_audio.rs#L119), [OBS source](../../src/Shadowless/ObsReplayEngine.cs#L1309) |
| `SystemAudioDeviceId` | `output_device` | `systemAudioDeviceId` | **OK** at start. The WASAPI output source uses the endpoint ID, with an empty ID selecting the default. Separate and Advanced System tracks capture across outputs. **MISSING** live selection and device discovery in the preview. This change exposes discovery. [Legacy config](../../src/Shadowless/Config.cs#L57), [Core controls](../../crates/core/src/engine_host/replay_audio.rs#L176), [OBS device selection](../../src/Shadowless/ObsReplayEngine.cs#L1314), [Host catalog](../../src/Shadowless.EngineHost/ObsRuntimeEngine.cs#L86) |
| `SystemAudioVolume` | `system_gain` | `systemAudioVolume` | **OK** at start. Integer percent scales the device loopback and the process System sources. [Legacy config](../../src/Shadowless/Config.cs#L54), [Core controls](../../crates/core/src/engine_host/replay_audio.rs#L176), [OBS gain](../../src/Shadowless/ObsReplayEngine.cs#L1585) |
| `SystemAudioMuted` | `system_mute` | `systemAudioMuted` | **OK** at start. OBS applies zero System gain while retaining the configured level. [Legacy config](../../src/Shadowless/Config.cs#L55), [Core controls](../../crates/core/src/engine_host/replay_audio.rs#L176), [OBS gain](../../src/Shadowless/ObsReplayEngine.cs#L1617) |
| `CaptureMicrophone` | `mic` | `captureMicrophone` | **OK** for the source toggle. The preview implicitly turned a standalone mic choice into Advanced routing. Core now uses simple device audio for a standalone toggle. [Legacy config](../../src/Shadowless/Config.cs#L58), [Core layout resolution](../../crates/core/src/engine_host/replay_audio.rs#L40), [OBS source](../../src/Shadowless/ObsReplayEngine.cs#L1323) |
| `MicrophoneDeviceId` | `input_device` | `microphoneDeviceId` | **OK** at start and for preferred-device hotplug. The active engine refreshes the input on endpoint notifications. **MISSING** live selection and device discovery in the preview. This change exposes discovery. [Legacy config](../../src/Shadowless/Config.cs#L63), [Core controls](../../crates/core/src/engine_host/replay_audio.rs#L176), [Host notification registration](../../src/Shadowless.EngineHost/ObsRuntimeEngine.Replay.cs#L74), [OBS mic refresh](../../src/Shadowless/ObsReplayEngine.cs#L1538) |
| `MicrophoneVolume` | `mic_gain` | `microphoneVolume` | **OK** at start. OBS scales the mic by its configured percent and boost. [Legacy config](../../src/Shadowless/Config.cs#L59), [Core controls](../../crates/core/src/engine_host/replay_audio.rs#L176), [OBS gain](../../src/Shadowless/ObsReplayEngine.cs#L1620) |
| `MicrophoneMuted` | `mic_mute` | `microphoneMuted` | **OK** at start. OBS applies zero mic gain while retaining the configured level. [Legacy config](../../src/Shadowless/Config.cs#L60), [Core controls](../../crates/core/src/engine_host/replay_audio.rs#L176), [OBS gain](../../src/Shadowless/ObsReplayEngine.cs#L1620) |
| `MicrophoneBoostDb` | `mic_boost_db` | `microphoneBoostDb` | **OK** at start. EngineHost normalizes to 0–20 dB and the graph converts dB to linear gain. [Legacy config](../../src/Shadowless/Config.cs#L61), [Core controls](../../crates/core/src/engine_host/replay_audio.rs#L176), [Host normalization](../../src/Shadowless.Engine/Config.cs#L88), [OBS gain](../../src/Shadowless/ObsReplayEngine.cs#L1620) |
| `AudioBitrateKbps` | `audio_bitrate_kbps` | `audioBitrateKbps` | **OK.** Windows resolves to 64–512 kbps per audio encoder. [Legacy config](../../src/Shadowless/Config.cs#L64), [Core encoding settings](../../crates/core/src/engine_host/replay_audio.rs#L119), [OBS encoder](../../src/Shadowless/ObsReplayEngine.cs#L1921) |
| `AudioCodec` | `audio_codec` | `audioCodec` | **OK.** The graph selects AAC or Opus. Replay uses MP4 for AAC and MKV for Opus. [Legacy config](../../src/Shadowless/Config.cs#L66), [Core encoding settings](../../crates/core/src/engine_host/replay_audio.rs#L119), [OBS encoder](../../src/Shadowless/ObsReplayEngine.cs#L1921), [Core container selection](../../crates/core/src/engine_host/replay_capture.rs#L143) |
| `SeparateAudioTracks` | `windows_audio_routing.separateGame` | `separateAudioTracks` | **MISSING.** The Host already applied the key when supplied in launch JSON. Core settings and migration now carry it. With System enabled, tracks are System 1, detected Game 2, and optional Microphone 3. [Legacy config](../../src/Shadowless/Config.cs#L71), [Core mode mapping](../../crates/core/src/engine_host/replay_audio.rs#L119), [OBS routing](../../src/Shadowless/ObsReplayEngine.cs#L2566) |
| `AudioRoutingMode` | `windows_audio_routing.advanced` or `audio_routes` / `audio_groups` | `audioRoutingMode` | **MISSING** in legacy migration. The preview generated Advanced for explicit groups but could preemptively discard the plan before OBS loaded. EngineHost now checks for the packaged source provisionally and reports OBS’s actual availability after startup. [Legacy config](../../src/Shadowless/Config.cs#L73), [Core plan mapping](../../crates/core/src/engine_host/replay.rs#L670), [Host capabilities](../../src/Shadowless.EngineHost/ObsRuntimeEngine.cs#L41) |
| `ProcessAudioRoutes[].Executable`, `.Track`, `.Enabled` | `windows_audio_routing.routes` or `audio_routes` / `audio_groups` and `app_audio_disabled` | `processAudioRoutes[].executable`, `.track`, `.enabled` | **IGNORED** in migration. Enabled and disabled legacy routes now retain their executable and one-based slot, including shared and sparse slots. Normal groups already emit enabled routes. [Legacy config](../../src/Shadowless/Config.cs#L74), [Windows migration](../../crates/core/src/legacy_migration_windows.rs#L63), [Core native mapping](../../crates/core/src/engine_host/replay_audio.rs#L119), [OBS route targets](../../src/Shadowless/ObsReplayEngine.cs#L2608) |
| `AdvancedMicrophoneTrack` | `windows_audio_routing.microphoneTrack` or mic slot in `audio_routes` / `audio_groups` | `advancedMicrophoneTrack` | **MISSING** in migration. The Host already honored explicit Advanced mic slots. The native layout now preserves the imported slot. [Legacy config](../../src/Shadowless/Config.cs#L75), [Core native mapping](../../crates/core/src/engine_host/replay_audio.rs#L119), [OBS mic mixer](../../src/Shadowless/ObsReplayEngine.cs#L1323) |
| `AdvancedSystemAudioTrack` (derived) | `system_audio` plus occupied slots | `captureSystemAudio` and route/mic slots | **IGNORED** when Core converted a displaced System slot or full Advanced layout to mixed. EngineHost now chooses the first unoccupied slot. If all six are in use, it omits System and explains why while preserving the remaining routes. [Legacy derivation](../../src/Shadowless/Config.cs#L79), [Core resolution](../../crates/core/src/engine_host/replay_audio.rs#L56), [Engine derivation](../../src/Shadowless.Engine/Config.cs#L48), [Host effective status](../../src/Shadowless.EngineHost/ObsRuntimeEngine.Replay.cs#L230) |
| `CaptureSource` (video setting that affects audio) | `capture_source` | `captureSource` | **OK** from 0.4 capture settings. Legacy capture target remains deferred under the existing video migration policy. Explicit Game Capture can follow the detected game executable across endpoints when process loopback is available. [Legacy config](../../src/Shadowless/Config.cs#L47), [Core capture mapping](../../crates/core/src/engine_host/replay_capture.rs#L165), [OBS game routing](../../src/Shadowless/ObsReplayEngine.cs#L2570) |

Discord voice uses the same executable route as any other application. For
example, an enabled `Discord.exe` route sends received voice audio to its chosen
track. The microphone remains a separate source. The legacy
`DiscordRichPresenceEnabled` field migrates to `presence` and does not go through
the audio engine. [Windows translation](../../crates/core/src/legacy_migration_windows.rs#L256)

## Migration and fallback

- The Windows migration offers the native layout through the version-1 atomic
  settings transaction. A Windows-only supplement also upgrades earlier
  version-1 records. It reads the previous config without writing to it, and
  honors an existing 0.4 group, route, or routing selection. A native layout
  can be cleared with `windows_audio_routing=auto`. That setting otherwise
  takes an escaped JSON object with `advanced`, `separateGame`,
  `microphoneTrack`, and `routes`. `advanced` takes precedence over
  `separateGame`, as in 0.3. [Migration plan](../../crates/core/src/legacy_migration.rs#L510),
  [Windows supplement](../../crates/core/src/legacy_migration.rs#L694),
  [Settings precedence](../../crates/core/src/settings/audio.rs#L254)
- The native settings token is bounded to 2 KiB to fit Core’s 4 KiB settings
  reply. Routes from larger legacy layouts remain in the migration record, with a
  capture-time notice that the previous layout needs review and device audio
  is mixed. An earlier record with deferred routes and a missing source gets
  the same notice, since that record alone cannot establish which mode was
  active. [Settings validation](../../crates/core/src/settings/audio.rs#L284),
  [Migration fallback](../../crates/core/src/legacy_migration_windows.rs#L63)
- Windows 10 below build 20348 and hosts without a registered process source
  use mixed device audio for a requested split. The requested routing stays
  saved. Core passes the effective result to the existing audio notice path so
  the overlay says that mixed audio is in use. A live Advanced System
  complement excludes routed process trees. An isolation request that the
  resolved layout cannot fulfill still emits `IsolationUnavailable`.
  [OBS exclusion](../../src/Shadowless/ObsReplayEngine.cs#L1657),
  [Core notices](../../crates/core/src/engine_host/replay_audio.rs#L70),
  [Host status mapping](../../crates/core/src/engine_host/replay.rs#L555),
  [Audio notice deduplication](../../crates/core/src/ipc/audio.rs#L267)
- Current device, mute, volume and boost choices take effect at replay start.
  While capture is active, an explicit input or output selection or gain edit
  still requires a capture restart in 0.4. The Host does not advertise the
  live-update extension, and the linked Engine Config audio fields use
  init-only setters. Preferred microphone unplug/replug already follows the
  Host’s endpoint callback path within the active capture. The app catalog is
  a snapshot of running executables, so appearing there does not establish
  that an application is currently producing sound. [Host capabilities](../../src/Shadowless.EngineHost/ObsRuntimeEngine.cs#L41),
  [Engine config](../../src/Shadowless.Engine/Config.cs#L22),
  [Host maintenance loop](../../src/Shadowless.EngineHost/ObsRuntimeEngine.Replay.cs#L154)
- The migration hook applies to Windows configuration sources. GSR still uses
  the existing Linux route and migration paths.

## Track identity and saved metadata

OBS names the audio encoders `System / Game`, `Microphone` or `Mixed audio` for
the usual single-track cases. Separate audio uses `System`, `Game` and
`Microphone`. Advanced audio uses `Track N - <sources>` and plain `Track N` for
unassigned slots below the highest used slot. Several sources can share one
slot, with names joined using ` + `. The graph limits Advanced names to 96
characters. [Encoder assignment](../../src/Shadowless/ObsReplayEngine.cs#L1936),
[Name builder](../../src/Shadowless/ObsReplayEngine.cs#L2629)

Media probes stream `title`, `name`, and `handler_name` as well as the optional
`shadowless_audio_layout` format tag. A valid 0.4 group map takes precedence.
Without that map, the player uses the probed title and the editor infers a
display group. `Track 4 - discord` infers Chat and `Track 5 - Microphone` infers
Microphone. Arbitrary executable names typically infer PC. A title naming
both an app and a mic can be placed in the mic group because that match wins.
Neither case changes the physical stream selected by the player or editor.
A sparse Advanced layout may expose a silent slot as another PC track. These
are differences between the shared encoder’s labels and the editor’s
inferred groups. Check which tags the packaged muxers actually emit on Windows.
Core attaches an explicit 0.4 group map only when the effective plan matches
the requested plan. A System slot reassignment or an executable spelling
normalized by EngineHost can prevent that equality and leave the clip using
the OBS titles.
[Media title priority](../../crates/media/src/lib.rs#L86),
[Group-map validation](../../crates/media/src/lib.rs#L1250),
[Core plan match](../../crates/core/src/ipc/core.rs#L1736),
[Player stream titles](../../apps/shadowless-app/src/player.rs#L79),
[Editor inference](../../apps/shadowless-app/src/editor_audio.rs#L159)

## Windows owner test

Use a Windows 11 22631-or-newer desktop and a Windows 10 22H2 desktop (build
19045). Use a test user with a copy of a real 0.3 profile, two distinct render
endpoints, and two microphone inputs. Quit 0.3 before starting 0.4. For each
fresh migration scenario, use a test profile with no 0.4 settings or completion
record. Put the prepared `config.json` at `%APPDATA%\Shadowless\config.json`
and leave `SHADOWLESS_SETTINGS` unset so production migration runs.

1. **System and mic on Windows 11.** In the 0.3 test config use Simple mode,
   System on, mic off, AAC, and output A. Play a recognizable tone through A
   and a different tone through B simultaneously. Start replay, wait for the
   buffer to contain both tones, and save. Expect a single audio stream with
   only A’s tone. In 0.4 select mic A, enable mic, set 60% and +6 dB, then restart
   capture. Speak a phrase while A plays. Save and check a single mixed stream
   contains both signals. Save another sample with mic mute and one with System
   mute, restarting capture after each setting change. Each mute should remove
   only its own signal. Restore both mutes to off and verify the selected
   levels persisted.
2. **Device selection and hotplug.** Choose output B and mic B in 0.4 and
   restart capture. Check that the saved clip contains only B’s tone and the
   phrase from mic B. Leave capture running, make mic A the Windows default,
   and unplug B. Speak into A, reconnect B, wait for Windows to enumerate it,
   and speak into B. Save one clip spanning all three phrases. Verify the
   recording followed B → A → B, the preferred setting still names B, and
   capture remained running. Repeat with the mic on a separate track.
3. **Advanced and Discord voice on Windows 11.** In a fresh 0.3 profile put
   `Discord.exe` on track 4, mic on track 5, and a browser route on track 6
   with its Enabled checkbox off. Keep System on. Start a Discord call with
   consent from the test participant. Make the participant, local microphone
   and browser emit distinct cues, with Discord and the browser on different
   render endpoints. Launch 0.4 and save. Solo track 1 to hear the browser
   without Discord, track 4 to hear received Discord voice without the
   browser, and track 5 to hear the local mic. Verify the disabled browser
   route does not create a dedicated track, and that track 4 resumes when
   Discord restarts. Repeat once with Opus. Verify the migration record is
   version 1 and the SHA-256 of the source `config.json` is unchanged.
4. **Separate game tracks on Windows 11.** Migrate another 0.3 profile with
   Simple routing, Separate Audio Tracks on, System on, and mic on. Select
   Game Capture in 0.4, launch a supported game, and wait for the video hook.
   Play a game cue, the browser cue, and a mic phrase. Save and solo the
   System, Game and Microphone streams in order. Check each cue appears only
   in its assigned stream. Save one more clip with the mic disabled and
   confirm there are two audio streams.
5. **Windows 10 fallback.** Repeat the Advanced and Separate migrations on
   build 19045. With System and mic enabled, replay must start, the overlay
   must report that mixed device audio is in use, and the saved clip must
   have one audio stream containing the expected device audio and mic. Stop
   and start the same layout again and check that the unchanged condition
   does not spam a second notice in the same Core session. Recheck the saved
   routing and the `config.json` checksum.
6. **Saved metadata.** Run this for each saved AAC MP4 and Opus MKV, and retain
   the output and the 0.4 player/editor audio rows with the test results.
   `index` is the container stream index, so use its order among audio streams
   when checking the one-based OBS track labels.

   ```powershell
   $clip = 'C:\path\to\saved-clip.mp4'
   ffprobe -v error -select_streams a -show_entries 'stream=index,codec_name,sample_rate,channels:stream_tags=title,name,handler_name:format_tags=shadowless_audio_layout' -of json $clip
   ```

   Check for the mode-specific titles above in the non-generic stream tags.
   In the Advanced example expect `Track 1 - System`, `Track 4 - discord`
   and `Track 5 - Microphone` with the silent slots in order. Compare the
   player’s labels and solo controls with the same physical streams in the
   editor. Record any default handler, missing title, stream-order mismatch,
   or unexpected `shadowless_audio_layout` as a separate failure from capture.

Physical Windows audio, endpoints, process-loopback, GUI notices and actual
saved-clip metadata require this desktop test. The fake EngineHost tests
exercise the contract and routing outcomes without loading OBS.

## Worker validation

- `cargo +stable test -q -p shadowless-core-proto legacy_migration` passed
  36 tests across the library and CLI targets.
- `cargo +stable check -q --target x86_64-pc-windows-msvc --workspace --tests`
  passed.
- `~/.dotnet/dotnet build src/Shadowless.EngineHost -c Release -p:EnableWindowsTargeting=true`
  passed with zero warnings and errors.
- `~/.dotnet/dotnet src/Shadowless.EngineHost/bin/Release/net10.0-windows/Shadowless.EngineHost.dll --qa-protocol`
  passed the fake protocol and routing tests, including the Windows 10,
  missing-source, and six-occupied-track cases.
- The full `cargo +stable test -q -p shadowless-core-proto` command encountered
  the sandbox’s filesystem and socket restrictions. A rerun using writable
  `XDG_CONFIG_HOME` and `XDG_CACHE_HOME` with `--no-fail-fast` passed
  292 tests and left these 11 Unix socket or runtime-directory tests failing.
  A direct Unix-domain socket bind also returned `EPERM`.

  - `launcher::tests::a_busy_0_3_with_a_full_accept_queue_is_still_detected`
  - `launcher::tests::a_held_launch_lock_refuses_a_second_start`
  - `launcher::tests::a_running_0_3_instance_is_never_taken_over`
  - `launcher::tests::a_running_core_receives_each_command_and_background_is_a_no_op`
  - `launcher::tests::a_start_launches_core_then_the_app_and_shows_the_dashboard`
  - `launcher::tests::cold_start_waits_for_a_core_that_is_still_starting`
  - `launcher::tests::commands_that_need_a_running_instance_do_not_start_one`
  - `launcher::tests::development_launches_never_touch_the_production_identity`
  - `launcher::tests::the_pre_rename_build_is_detected_too`
  - `presence::tests::talks_to_a_fake_discord`
  - `shortcuts_linux::tests::a_hyprland_config_reload_asks_for_the_binds_again`
