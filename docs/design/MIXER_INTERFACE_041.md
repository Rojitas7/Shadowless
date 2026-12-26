# Shared Audio Mixer Interface (Shadowless 0.4.1)

## Purpose
One shared mixer model (`apps/shadowless-app/src/mixer.rs`) and one shared Slint component (`apps/shadowless-app/ui/mixer.slint`) serve both the **Main Player** (floating drawer over the cinema preview) and the **Quick Editor** (compact docked side panel on the right).

## Canonical Group Order & Expandability
Groups are always rendered in this exact order:
1. **Game** — direct control (never expandable).
2. **Chat** — expandable to per-app rows **only** when independent streams exist.
3. **Music** — expandable to per-app rows **only** when independent streams exist.
4. **PC** — expandable to per-app rows **only** when independent streams exist.
5. **Microphone** — direct control (never expandable).

**Rule**: Never show adjustable children for a destructively mixed group (`individual == false`).

## Gain, Mute Inheritance, and Limiter
- Linear gain range per row and master: `0.0 ..= 2.0` (`0% ..= 200%`, +6 dB boost above 100%).
- Effective gain for stream `s` in group `g`:
  - `0.0` if `master_muted || g.muted || s.muted`.
  - Otherwise `master_volume * g.volume * s.volume`.
- Group volume and group mute never overwrite child stream values; unmuting a group restores each child's own mute state.
- `SharedMixer::needs_limiter()` returns `true` when any active stream has effective gain `> 1.0` or when multiple active streams sum above `1.0`. Both playback (mpv `lavfi` `alimiter`) and export (FFmpeg `alimiter=limit=0.95:attack=5:release=50`) engage a limiter to prevent clipping.

## Layout Reader Seam & Fallback
`SharedMixer::from_tracks(tracks, layout_source)` reads recorded layout metadata through `AudioLayoutSource::read_layout(&self) -> Option<AudioLayout>`.
- When no layout is available or stream counts do not match:
  - **RC16 2-track clips**: mapped to `PC` + `Microphone` (both non-expandable).
  - **Legacy 1-track clips**: mapped to `PC` (non-expandable).
  - **Multi-track clips without layout**: classified by track title into canonical groups, non-expandable.

## Recorded audio layout

This section specifies how a clip file tells the player and Quick Editor which audio streams exist, their logical group (`Game`, `Chat`, `Music`, `PC`, `Microphone`), any per-app identity, and whether a group is **independent** (expandable to individual child streams) or a **destructive mix** (single combined stream, no expandable children).

### 1. Metadata precedence (what the reader inspects)

A player reads a clip via `ffprobe` (format tags + per-stream tags, in audio-stream ordinal order `0..N-1`, independent of FFmpeg's absolute stream index):

1. **Container tag `shadowless_audio_layout`** (authoritative when present and valid; parsed by `shadowless_media::AudioLayout::from_tag`, `crates/media/src/audio_layout.rs:12,90-139`):
   - **Format**: `v<1|2>;<records>;E:<byte_len>` where `<records>` is `;`-delimited:
     - Group record: `G:<id>,<name>,<i|c>`
       - `<id>`: canonical group IDs are `game`, `chat`, `music`, `pc`, `mic`, `pc-other` (dynamic remainder), `mixed` (Single mode).
       - `<name>`: display name (`Game`, `Chat`, `Music`, `PC`, `Microphone`, `PC (other)`, `Mixed audio`).
       - `i` = **independent** (one physical stream per child source in this group; each stream has `sources.len() == 1`).
       - `c` = **combined / destructive mix** (exactly **one** physical stream for the entire group; `sources` lists the contributing source keys for display/attribution only — they are NOT independently controllable).
     - Stream record: `S:<audio_index>,<group_id>,<source1>+<source2>...`
       - `<audio_index>`: 0-based ordinal among audio streams (`0, 1, ...`).
       - `<group_id>`: matches a `G:` record's `<id>`.
       - `<sources>`: `+`-delimited source keys:
         - `system` → `PC`
         - `mic` → `Microphone`
         - `app:<AppName>` → application `<AppName>`
         - `off:<RawTitle>` → legacy excluded/disabled stem (when an enabled app shares the same name)
         - `unknown mixed sources` → anonymous/overflow remainder (`PC (other)`)
         - *(empty, `v2` only)* → an intentionally present but silent/unpopulated fixed category bus (`Game`, `Chat`, `Music`, `PC`, `Microphone`).
   - **Version semantics**:
     - `v1`: used by Dual, Single, Individual (per-app stems), and legacy manual groups. Groups can be `i` or `c`.
     - `v2` (`AudioLayout::RECORDING_CATEGORIES_VERSION`): used by **Groups** mode (destructive category buses). Every group is `c` (`individual == false`) and has one canonical ID (`pc`, `game`, `chat`, `music`, `mic`).

2. **Per-stream titles** (fallback when `shadowless_audio_layout` is absent — e.g. raw engine output before Core tags it, low-disk fallback clips, RC16 clips, or legacy 0.3 clips):
   - Read in priority order (`StreamInfo::recorded_title`, `crates/media/src/audio_layout.rs:225-233`):
     1. stream tag `title` (Matroska `TrackName`, written by GSR + FFmpeg)
     2. stream tag `name`
     3. stream tag `handler_name` (MP4/MOV, written by GSR patch `0001` and OBS/FFmpeg), ignoring generic muxer defaults `SoundHandler` and `AudioHandler`.

### 2. What each clip generation actually writes

| Clip type | `shadowless_audio_layout` tag | Actual stream titles (in audio ordinal order) | Mixer interpretation |
|---|---|---|---|
| **0.4.0 RC16 (Dual, default)** | `v1;G:pc,PC,i;G:mic,Microphone,i;S:0,pc,system;S:1,mic,mic;E:...` (or `G:mic` first on raw GSR before Core remux/tag; always follow `audio_index`) | `PC`, `Microphone` (or only `PC` / only `Microphone` if one is disabled) | `PC` (destructive/device, not expandable) + `Microphone` (direct). |
| **0.4.0/0.4.1 Single** | `v1;G:mixed,Mixed audio,c;S:0,mixed,system+mic;E:...` | `Mixed audio` | Single combined stream under `PC` (destructive mix, no children). |
| **0.4.1 Groups (save-time mix / OBS buses)** | `v2;G:pc,PC,c;G:game,Game,c;G:chat,Chat,c;G:music,Music,c;G:mic,Microphone,c;S:0,pc,...;S:1,game,...;...` | Dense subset of `PC`, `Game`, `Chat`, `Music`, `Microphone` (PC first; separated buses present even when silent). | Every group is a **destructive mix** (`c`): show direct volume/mute per group in order `Game, Chat, Music, PC, Microphone`. **Never** show expandable app sliders even if `S:` lists `app:...` attribution sources. |
| **0.4.1 Individual (GSR dynamic / OBS slots)** | `v1` with `G:game,Game,i`, `G:chat,Chat,i`, `G:music,Music,i`, `G:pc,PC,i`, `G:mic,Microphone,i`, `G:pc-other,PC (other),c` | `PC (other)`, `Microphone`, then per-app stems titled `App: <Name>` or `Game: <Name>` (GSR patch `0002`) or exact `<Name>` (when manifest/inventory confirms app identity). Excluded stems (`App (off): <Name>`) are stripped at save; if retained on low-disk fallback they carry silence (patch `0414`). | `Game` and `Microphone` have direct controls (no dropdown). `Chat`, `Music`, and `PC` expand to child app streams **only** for streams whose group has `individual == true` (`i`) and `sources == ["app:<Name>"]`. `PC (other)` (`pc-other`, `c`) is a destructive remainder child/bus under `PC`. |
| **Legacy 0.3 Linux (4-track)** | Absent | `Game`, `Music`, `PC`, `Microphone` (or `PC`, `Game`, `Music`, `Microphone`) | Map exact titles to canonical groups (`Game`, `Music`, `PC`, `Microphone`), all destructive mixes (`c`, no children). |
| **Legacy 0.3 Linux (dynamic stems)** | Absent | `PC (other)`, `Microphone`, `Game: <Name>`, `App: <Name>`, `App (off): <Name>`, `Game (off): <Name>` | Parse prefixes (`Game: ` → `game`, `App: ` → classify via `AppAudioPreferences::classify` into `chat`/`music`/`pc`, `PC (other)` → `pc-other` destructive, `Microphone` → `mic`). `(off):` streams are excluded/silent. |
| **Legacy 0.3 Windows (OBS)** | Absent | Untitled (`SoundHandler`) or `Track 1`..`Track 6` / `PC`, `Game`, `Microphone`, app titles | Match exact canonical titles (`Game`, `Chat`, `Music`, `PC`, `Microphone`, `PC (other)`) case-insensitively; any unrecognized or untitled stream falls back to `PC` as an independent stream titled `Audio track <N>` (1-based) so the user can still mute/adjust it. |

### 3. Rules for Worker B (mixer invariants)

- **Mixer display order**: always `Game`, `Chat`, `Music`, `PC`, `Microphone` (omit groups with 0 streams).
- **Expandability rule (strict)**: a group (`Chat`, `Music`, `PC`) is expandable **if and only if** it has independent physical child streams (`individual == true` in `shadowless_audio_layout`, or distinct per-app streams parsed from legacy `App:`/`Game:` titles). A `v2` or `c` (combined) group is **always** a destructive mix — never render per-app sliders for its `sources` list (at most show contributing app names as read-only metadata/tooltip if desired).
- **Direct-control groups**: `Game` and `Microphone` never render dropdowns even if multiple streams exist; their single slider/mute controls their stream(s).
- **Non-destructive group controls**: adjusting a group's volume/mute multiplies/gates its children at playback/export without overwriting each child's saved preference.
- **Route-unavailable warning**: if a replay was saved with a per-app `route-unavailable` warning (0.4.1 fix), the affected app's physical stream is still present in the file (silent for the uncovered span) and appears normally in the layout; no special stream schema is required.

## Client events

When a replay save succeeds with one or more non-fatal per-application route warnings (patch `0419`), Core keeps and publishes the clip (`event clip <path>`) and forwards an `audio-degraded` event to all `Control` (`subscribe`) and `audio` (`subscribe-audio`) clients (and records it in `audio-effective`'s `degradation.recent`):

- **Event name**: `event audio-degraded <json>`
- **Payload shape**:
  ```json
  {
    "reason": "ReplayAudioRouteUnavailable",
    "path": "/absolute/path/to/Replay.mkv",
    "sources": [
      { "name": "Zen", "reason": "route-unavailable" }
    ]
  }
  ```
  - `reason`: `"ReplayAudioRouteUnavailable"` (stable string constant).
  - `path`: absolute saved clip path string (or `null` if unavailable).
  - `sources`: non-empty array of `{ "name": string, "reason": string }` for each affected application whose stream was silent/uncovered during part of the replay window.
- Core also emits an overlay notice toast (`kind: "device"`, title `"Replay saved with audio warning"`). Clients should treat `ReplayAudioRouteUnavailable` as a non-fatal warning attached to the saved clip, not a save failure.
