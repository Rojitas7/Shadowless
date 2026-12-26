# Audio groups + Quick Editor audio gain: capabilities, model, migration (2026-12-09)

Supersedes the "four fixed tracks selector" proposal in LEGACY_LINUX_PARITY_AUDIT.md section 2. Status: DESIGN (nothing implemented yet).

## 1. Verified backend capabilities
| Fact | Evidence |
|---|---|
| GSR 6.2.1: every `-a` is ONE output audio track; sources inside one `-a` are merged with `\|` (`default_output\|app:firefox`); formats `default_output`, `default_input`, `device:ID`, `app:NAME` (case-insensitive), `app-inverse:NAME` | `man gpu-screen-recorder` (Audio Options) |
| A track cannot mix `app:` and `app-inverse:`; a merged track has a per-track source cap ("too many audio sources for one audio track, the maximum is %d") | strings of `/usr/bin/gpu-screen-recorder` |
| `name:TEXT` prefix sets the track title; without it the title is derived from the device name (`-exclude-metadata yes` drops it) | binary strings + `crates/core/src/serve_unix.rs:431` (names already passed) |
| No documented hard limit on number of `-a` tracks; mp4/mkv carry many streams. Product cap stays **6** (Windows OBS has 6 tracks: `src/Shadowless.Engine/Config.cs:47-60`, `NoFreeSystemTrack`->`TrackLimit{max:6}` `engine_host/replay.rs:720`) so one model works on both backends | code |
| App capture availability is probed (`--info supports_app_audio`; here `yes`, GSR 6.2.1) and degrades explicitly (`AppAudioSupport`) | `gsr-adapter/src/backend.rs:267-300` |
| Per-source recording gain is NOT a GSR CLI option. Today only system/mic gain+mute and mic boost exist, through the adapter levels file | `gsr-adapter/src/audio.rs:7`, `settings/audio.rs:30-36` |
| Application discovery is live on this machine (`--list-application-audio` lists current players); only apps currently producing audio are listed | ran it read-only |
| Existing model: `AudioPlan::{Mixed, Tracks(Vec<AudioTrack{number, role: System\|Microphone\|Application(AppIdentity)}>)}`, shared tracks allowed, track numbers 1..=6, key `audio_routes`, `isolate_apps` for the system track | `contracts/src/lib.rs:152-172` |
**Consequences:** independent tracks are limited to 6 (shown in the UI as a counter, validated before save). Per-group *recording* gain is only possible for System/Microphone groups; for others the UI offers no recording gain and points to export gain (honest capability, not faked). Unknown apps cannot be pre-assigned until seen: rules match on stable identity (see 2) and persisted assignments for unseen apps are kept and shown as "not running".

## 2. Model (separate concepts, as required)
- `SourceIdentity` (stable, from the adapter): `App{match_key}` (GSR application name, case-insensitive; the same string `-a app:` takes) | `Device{id}` (GSR device id) | `SystemRemainder`.
- `SourceDisplay` (UI only): name, icon, running/missing flag. Never persisted as identity.
- `Group{id, name, icon, enabled, mode: Combined|Individual, members: [SourceIdentity], gain_db?}`. Defaults (ids fixed, names localized): `game`, `chat`, `music`, `mic`, `pc`. Custom groups allowed (id = generated slug, cap by the 6-track budget).
- `OutputTrack{number, name, sources}` is the *compiled* result: Combined group -> 1 track named after the group; Individual -> 1 track per member named after the source display name. This is exactly the existing `AudioTrack` list plus an optional `name` (new field), so GSR/OBS adapters change little.
- `pc` group = `SystemRemainder`: compiles to the system device with `app-inverse:` entries for every app assigned to another enabled group (no duplicates by construction; reuses `resolve_isolation`). Unassigned apps and unknown apps land here. A source belongs to at most one group (validated).
- Auto grouping: NO name guessing. Default group membership is empty except `mic` (default input) and `pc` (remainder); the UI offers "Suggest" that proposes assignments from a small user-visible catalog (executable/app-id match, shown as suggestions the user accepts). Corrections persist.
- Dynamic cases: app start/stop -> assignments persist by identity, a not-running member is shown dimmed and its track is still created (silent) so track numbering stays stable; multiple streams of one app are captured by GSR under the same `app:` name; restart keeps the name; device unplug -> member shown "disconnected", track falls back to silence plus an explicit status (never silently re-pointed to another device); game change -> a group's `members` are static, a "Detected game" pseudo-member (resolved by Core game detection) is optional.

## 3. Persistence + migration
- New key `audio_groups` (versioned, `%XX`-escaped like `audio_routes`). `audio_routes` stays readable.
- Migration on load (no destructive rewrite until the user saves in the new UI): legacy `audio_routes` -> groups (System track -> `pc`, Microphone -> `mic`, each Application track -> a custom group named after the app, shared track -> one Combined group); `app_audio` text + `isolate_apps` -> same path. Legacy Qt "Four tracks" (PC 1, Game 2, Music 3, Mic 4) -> the four default groups, Combined, numbers 1..4. The compiled output equals the old plan (covered by tests that compare old vs migrated `AudioPlan`).
- Recordings made before this work: no track titles -> fallback labels (`Audio 1..N`, "System/Microphone" when the adapter tagged roles, as today).

## 4. Track metadata in clips
Name is written at capture (`name:` in `-a`; OBS: track names in the engine host). Media crate must carry stream `title` through trim, export, merge, Replace/Restore and idle compression: use explicit `-map 0:a:N` + `-metadata:s:a:N title=...` re-applied from the probed titles (stream metadata is not reliably kept when re-encoding or when ffmpeg is told `-map_metadata -1`). The Quick Editor reads titles from `probe` (add `title` to the audio stream info) and falls back to `Track N`.

## 5. Quick Editor audio
- **Playback volume** (existing slider): extend range 0-130% via mpv `volume` (bounded, hard ceiling 130), never touches files.
- **Export gain**: compact expandable "Audio" panel opened from the existing audio control, default collapsed: Master gain and one gain per selected track (-30..+12 dB, default 0 dB, Reset), clipping warning when `gain + measured peak > 0 dBFS` (peak from one cheap `astats`/`volumedetect` pass cached per clip), optional "Prevent clipping" toggle that appends `alimiter` to the *changed* tracks only (unchanged tracks are never filtered).
- **Hear before export**: mpv `af=lavfi=[volume=XdB]` per selected audio track (via `--lavfi-complex`/per-track `aid` mixing when mixed playback; where impractical fall back to master-only preview and say so).
- **Export path** (`crates/media`): video `-c:v copy` is preserved whenever no video change is needed; only audio streams with gain != 0 are re-encoded (`-filter:a:N volume=XdB`, codec/bitrate as the source), other audio streams stay `-c:a:N copy`; trim modes (Precise/stream-copy), markers/chapters, Save as new / Replace (Recovery Store) / Restore use the same export function, so gain is a parameter of it, not a new path. Mixing stays an explicit separate action.

## 6. Implementation phases (each ends green + committed)
1. Contracts: `name` on `AudioTrack`, `Group` model + compile + validation + migration, pure functions with exhaustive tests (no I/O). *Claude.*
2. Core settings/protocol: `audio_groups` key, catalog events with display/identity split, capability report (max tracks, per-group gain support). *Claude.*
3. Adapters: GSR names and `app-inverse` compile, hotplug/app-change poll in the adapter (Linux-only), OBS engine host names. *Codex candidate (adapter + hotplug), Claude reviews; quota permitting.*
4. Media: title preservation + gain export + tests with synthetic tones. *Claude; Codex independent test review.*
5. UI: collapsible group page (icons, selectors), Quick Editor audio panel; visual checkpoint before delivery. *Claude.*
6. Validation with distinct synthetic tones per source (`ffmpeg lavfi sine` clips, private PipeWire null-sinks for the Linux capture path, mock backend), measure with `astats`; then update parity audit + HANDOFF.

## 7. Owner decisions (2026-12-09, approved)
1. **Track limit is per backend, not global.** Windows/OBS: 6 (confirmed). Linux/GSR: conservative 6 by default (`GSR_TRACK_LIMIT`), higher only after verified recording/container/playback/export/performance tests. Core exposes `AudioCapabilities.max_tracks`; configs over the limit show a validation warning with grouping options; nothing is silently dropped (`GroupIssue::TooManyTracks`).
2. **Recording gain** limited to what the backend supports (system and microphone). No virtual routing infrastructure. Per-application/track gain is done in the Quick Editor (export gain). The UI keeps recording gain, playback volume and export gain visibly separate.
3. **Inactive sources keep a silent output track**; order, names and identities stay stable. Whether GSR picks up an `app:` source that starts after recording began (Discord joining a call, music starting) is NOT verified: needs an owner-authorised GSR run (see `docs/migration/AUTH_TEST_GSR.md`); if unsupported the UI must say so instead of renumbering.
4. Default groups Game, Chat, Music, Mic, PC approved; combined/individual modes, custom groups, persistent assignments, user-confirmed suggestions. Refresh discovers active sources without deleting assignments; configured-but-silent apps stay visible as inactive.
5. **Playback volume** ceiling raised to 200% (subject to mpv `volume-max`), default 100%, quick reset, visible indicator above 100%, never touches the file. **Export gain** -30..+12 dB, master + per track, reset, clipping warning, optional limiter; preview must apply master + track exactly once.

## 8. Implementation status
| Part | State |
|---|---|
| `contracts::GroupSet` (model, validation, compile, migration from routes and four-track) | DONE, 11 tests (`crates/contracts/src/groups.rs`) |
| Core setting `audio_groups` (escaped wire format, structural validation, round trip), compile into plan + track names + isolation, migrated view `effective_groups()` | DONE, tests |
| GSR adapter: group names as `name:` track titles, PC = system + `app-inverse:` of grouped apps | DONE, tested on the generated command line (`serve_unix_tests.rs`); real recording UNVERIFIED |
| Media export gain (master+track, limiter, only changed tracks re-encoded, video + other tracks stream-copied, names kept) | DONE, tests with synthetic tones measuring levels and comparing packet md5 (`crates/media/tests/editor_export.rs`) |
| Core/client protocol: `gain=`, `tgain=`, `limiter` on `trim` | DONE, parse tests |
| Audio capability/validation exposure to the UI, group catalog events | DONE: `audio-groups` request (groups in force), limit enforced by Core on `audio_groups` apply, `event audio-catalog-changed` / `audio-source` |
| Audio settings page (collapsible groups, icons, selectors, refresh) | DONE (`audio_groups.rs` 5 tests; verified with real pointer input in private sway). Not done: rename/icon picker in the UI, per-group recording gain |
| Quick Editor audio panel (export gain, playback to 200%, preview) | PARTIAL: export gain (master, per stream, limiter) and playback to 200% DONE and verified (+2.0/+4.9/+2.0 dB measured). TODO: group hierarchy (needs recording-time mapping), hear-before-export per-track preview, clipping warning from a peak pass |
| Adapter hotplug/dynamic source watcher | DONE (Codex task, reviewed): `audio_watch.rs`, polls only while capturing or the dashboard is visible; mic reconnect is reported, capture is not restarted. Windows engine-host track names: TODO |
| Track titles through Replace/Restore/idle compression | Replace/Restore/trim/export covered for mp4 `handler_name`; idle compression does not exist yet |
Known limits found: mp4 drops the stream `title` tag (only `handler_name` survives), so GSR's `name:` reaching the clip in mp4 is UNVERIFIED (mkv keeps `title`). Core ipc recovery test and `ffmpeg_failure_after_staging_preserves_original` flake ~1/6 under parallel load (`RecoveryStore::list` returns `busy` right after a failed export): pre-existing race, to investigate.

## 9. Remaining for the audio work (not in this slice)
- Grouped export profiles (grouped / individual / single mix) and the versioned recording-time group-to-stream mapping (needs a post-recording remux step: MP4 `handler_name`, MKV `title`); until it exists the editor cannot show groups above streams, and Replace keeps independent streams.
- Real GSR checks (owner-authorised): `name:` titles in MP4, late-starting `app:` sources, more than 6 tracks, DaVinci Resolve import.
