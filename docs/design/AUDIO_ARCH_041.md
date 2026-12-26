# Advanced audio architecture comparison (0.4.1)

Decision document for Shadowless 0.4.1 advanced audio. Compares three recording architectures across storage, CPU, replay save latency, track limits, external editor compatibility, A/V sync, failure recovery, and Windows vs Linux parity.

> **Labeling convention:** Every number below is tagged **[Measured]** (benchmarked in-tree), **[Calculated]** (derived from actual engine codec/bitrate constants in source), or **[Estimated]** (engineering judgment where no physical benchmark exists).

---

## 1. Options compared

- **(A) Independent app stems (Individual):** Capture `PC (other)`, optional `Microphone`, and one independent encoded audio stream per active application (`GSR Dynamic` on Linux; fixed app slots on Windows OBS).
- **(B) Record straight into logical groups (`Game`, `Chat`, `Music`, `PC`, `Microphone`):** Mix each app directly into one of at most 5 fixed category buses inside the recorder before encoding (native GSR category buses on Linux; OBS mixer bitmasks on Windows). No per-app streams in the recorded file.
- **(C) Hybrid (capture stems where useful + grouped recording/export):** Keep per-app stems during capture on Linux (reusing current GSR Dynamic) and mix into logical groups either at save time (`Groups` mode, already implemented in `MediaService::mix_recording_categories_with_progress`) or at export time (Quick Editor `AudioExportMode::Grouped`), while offering `Individual` when per-app control is explicitly requested; on Windows, use OBS's 5-bus mixer directly for `Groups` and bounded 4–5 app slots for `Individual`.

---

## 2. Verified engine constants (in-tree evidence)

- **Linux GSR audio codec defaults** (`src/recorder/audio_codec.c:86-95`): AAC `160 kbps` (`1.20 MB/min`/track), Opus `128 kbps` (`0.96 MB/min`/track), MP3 `192 kbps` (`1.44 MB/min`/track).
- **Linux GSR track limit** (`include/recorder/dynamic_audio.h:10-12`): `GSR_MAX_DYNAMIC_AUDIO_APPS = 64`, `GSR_MAX_DYNAMIC_AUDIO_TRACKS = 66` (64 apps + `PC (other)` + `Microphone`).
- **Windows OBS audio codec** (`src/Shadowless/ObsReplayEngine.cs:1937-1946`): `ffmpeg_aac` at `_config.AudioBitrateKbps` (default `160 kbps`).
- **Windows OBS track limit** (`src/Shadowless/ObsReplayEngine.cs:2545,2646,2958`, `src/Shadowless.EngineHost/Program.cs:35`): **6 physical audio tracks per output** (libobs `MAX_AUDIO_MIXES = 6`, verified in-tree via `ObsReplayEngine.cs` bounds `1..=6` and `channel < 6`).

---

## 3. Comparison matrix

| Dimension | (A) Independent app stems | (B) Direct logical groups (≤5 buses) | (C) Hybrid (stems + grouped save/export) |
|---|---|---|---|
| **Storage / min (audio only)** **[Calculated]** | At 160 kbps AAC (`1.20 MB/min`/track): 5 apps + PC + Mic = **7 tracks → 8.40 MB/min** (~2.8% of 40 Mbps video = 300 MB/min); 10 apps = **12 tracks → 14.4 MB/min**. At 128 kbps Opus: 7 tracks = **6.72 MB/min**; 12 tracks = **11.52 MB/min**. | Fixed **2–5 tracks**: 5 tracks @ 160 kbps AAC = **6.00 MB/min** (4.80 MB/min Opus). Bounded regardless of open app count. | Same as (B) in `Groups` mode (**≤6.00 MB/min** AAC after save-time mix) and same as (A) in `Individual` mode. During save-time mix, requires temporary disk = full clip size **[Measured]** (`docs/release/AUDIO_MODES_040.md:122-125`). |
| **Live capture CPU** | One audio encoder + resampler per active app stem (N+2 encoders). Moderate at 5–8 apps; grows linearly with open browser/desktop audio apps **[Estimated]**. | Fixed ≤5 encoders regardless of app count; lightweight PCM summation in router **[Estimated]**. | Same as (A) during capture on Linux; +~0.7–1.0 CPU core during save-time `amix` finalize **[Measured]** (`AUDIO_MODES_040.md:122-125`). On Windows, same as (B) for Groups. |
| **Replay save latency** | **Immediate** (stream-copy mux from replay ring buffer; <1 s for 2-min replay) **[Estimated]**. | **Immediate** (stream-copy mux, ≤5 tracks, no post-process) **[Estimated]**. | `Individual`: immediate. `Groups` (save-time mix): **+2.0–4.1 s** for 2-min 623 MB replay; **+42.4 s** for 30-min 9.35 GB recording; **~170 s** extrapolated for 2 h **[Measured]** (`AUDIO_MODES_040.md:122-125`). |
| **Track limits** | Linux GSR: **66** (64 apps + PC + Mic). Windows OBS: **6** (`PC (other)` + Mic + **only 4 apps**; 5 without mic) — severe parity gap! | **≤5 tracks** (`PC`, `Game`, `Chat`, `Music`, `Microphone`). Fits inside **both** GSR (66) and Windows OBS (6) with room to spare. | `Groups` fits both platforms (≤5). `Individual` still hits OBS's 6-track ceiling (4–5 apps) on Windows unless OBS is replaced/augmented. |
| **External editor compatibility** | **Poor to fair** at high track counts: Premiere Pro, DaVinci Resolve, and Shotcut import multi-track MKV/MP4, but 8–15 tracks (many mostly silent, with dynamic `App:` titles that MP4 `handler_name` may truncate/ignore in some editors) clutter timelines; MP4 has limited Opus support in older Premiere builds **[Estimated]**. | **Best**: 2–5 predictable, consistently named tracks (`PC`, `Game`, `Chat`, `Music`, `Microphone`) in AAC/MP4 or MKV map cleanly to standard NLE audio lanes **[Estimated]**. | `Groups` clips match (B) (clean 2–5 tracks). `Individual` clips match (A), and Quick Editor can export a grouped/flattened clip for external NLEs. |
| **A/V sync** | Each late-joining stem has its own start offset (`expected_start_us`), requiring accurate PTS anchoring and coverage validation (`replay_save.c`). | All ≤5 buses start at `t=0` on the capture clock; zero late-stream offset issues. | Same as (A) during capture; save-time mix preserves **+0 ms start / +21 ms end** AAC frame padding and bit-identical video packets **[Measured]** (`AUDIO_MODES_040.md:127`). |
| **Failure recovery & late classification** | **Best for late game detection**: if the game is detected 5 s after launch, save/playback classification still assigns the entire clip's stem to `Game`. With our 0.4.1 route-warning fix, one disconnected app leaves only that stem silent without failing the clip. | **Weak for late game detection**: audio captured before the 0.4.1 detection service identifies the game lands destructively in `PC` and cannot be moved to `Game` retroactively. Needs new C routing/reassignment logic in the 34-patch GSR fork. | **Best of both**: late game detection classifies the whole clip accurately at save time; if save-time mix fails or disk is low, the per-app clip is preserved atomically (with excluded apps still zeroed by patch `0414`) **[Measured]** (`AUDIO_MODES_040.md:129`). |
| **Windows vs Linux parity** | **Broken parity**: Linux supports 64 apps, Windows OBS hard-caps at 4–5 apps (no slot reclamation mid-session). | **Full parity**: identical 5-bus model (`Game`, `Chat`, `Music`, `PC`, `Microphone`) on both Linux and Windows 11. | **Full parity in `Groups` (default advanced mode)**; honest documented 4–5 app cap for `Individual` on Windows. |

---

## 4. Recommendation

**Adopt (C) Hybrid as the 0.4.1 default architecture, with `Groups` (5 logical buses) as the primary advanced mode and `Individual` as an opt-in mode — and defer (B) direct in-recorder group mixing on Linux until long Groups recordings prove to be a real bottleneck.**

Why (C) wins under Shadowless's product philosophy and Ponytail discipline:
1. **Windows/Linux parity without fighting OBS's 6-track wall:** `Groups` needs at most 5 tracks, which works identically on Windows 11 OBS and Linux GSR.
2. **Zero new GSR fork surface for group mixing:** Reuses the already-measured save-time `amix` path (`+2–4 s` for 2-min replays, bit-identical video, safe fallback on low disk/kill) and keeps late game classification (critical for the 0.4.1 game detection service) accurate across the entire clip.
3. **Resilient replay saves:** Paired with our 0.4.1 patch `0419` (per-app `route-unavailable` becomes a warning, never discarding valid video/audio, with zero exclusion leak and zero duplication), dynamic capture is safe for everyday use.
4. **Clear upgrade path to (B):** If user telemetry/feedback shows multi-hour `Groups` recordings hitting the temporary-disk or finalize-time cost (~42 s / 30 min), direct category-bus mixing inside GSR can be added later without changing the clip layout (`shadowless_audio_layout` `v2`) or the mixer UI.

### What needs owner approval before implementation beyond 0.4.1 foundations
1. **Confirm `Groups` as the default advanced mode** (when `contracts::ADVANCED_APP_AUDIO` is eventually enabled) and confirm whether `Individual` remains an opt-in mode with the documented 4–5 app cap on Windows.
2. **Approve whether to pursue source-level exclusion** in GSR (never linking excluded PipeWire nodes instead of encoding silence via patch `0414`) in 0.4.1 vs keeping patch `0414` + `0415`.
3. **Approve whether to defer direct in-recorder group mixing** on Linux (accepting the +2–4 s replay finalize and temp-disk check for long recordings) vs investing in a new GSR fork patch for native category buses.
4. **Confirm mixer behavior for `Groups` clips:** verify that showing contributing app names as read-only metadata (never expandable sliders on destructive mixes) matches the owner's expectation.

---

## 5. Direct in-GSR group mixing vs save-time mixing (M3 estimate)

*Estimate and recommendation only (no implementation).*

### Where direct in-GSR group mixing would live
1. `src/recorder/recorder.c` (`recorder_setup_audio`, `recorder_refresh_app_choices`): allocate up to 5 fixed category sinks (`PC`, `Game`, `Chat`, `Music`, `Microphone`) at startup instead of spawning dynamic per-app stems in `recorder_discover_audio`; extend the `SHADOWLESS_AUDIO_APPS_FILE` JSON schema with each app's resolved category (`game|chat|music|pc`).
2. `src/pipewire_audio.c` (`gsr_pipewire_audio_should_link`, `reconcile_owned_route`): route every eligible `Stream/Output/Audio` node directly to its category sink, and handle live bus migration (detaching from `PC` and linking to `Game` when late game detection fires, without double-linking or false `route-unavailable` outages).

### Cost / benefit comparison (grounded in M2 measurements)

| Factor | Save-time mixing (current Hybrid C) | Direct in-GSR group mixing (estimated) |
|---|---|---|
| **2-min replay finalize** | **2.0–4.1 s**, 623 MB temp disk **[Measured]** (`AUDIO_MODES_040.md:122`) | **~0 s** extra, **0 MB** temp disk **[Estimated]** |
| **30-min / 60-min audio `amix` work** | **16.56 s** (30 min) / **37.96 s** (60 min) audio-only **[Measured]** (`bench-amix-finalize.sh`); **42.4 s** / **9.28 GB** temp disk at 40 Mbps NVMe (30 min) **[Measured]** (`AUDIO_MODES_040.md:124`); ~80–90 s / ~18.5 GB at 60 min **[Estimated]** | **~0 s** finalize, **0 GB** temp disk **[Estimated]** |
| **Live capture encoders** | `N + 2` AAC encoders (7 at 5 apps) | Fixed `≤ 5` AAC encoders regardless of open apps |
| **Late game detection** | **Exact for whole clip** (classified at save time) | **Lossy**: pre-detection audio stays destructively in `PC` |
| **Fork & maintenance cost** | Zero new GSR C code; reuses `MediaService::mix_recording_categories_with_progress` | High: new C patch on a 35-patch GSR fork (`pipewire_audio.c` bus handoff, choices schema, new C fixtures, rebuild) |

### Recommendation
**Do not implement direct in-GSR group mixing in 0.4.1.** Save-time mixing adds only 2–4 s to 2-minute replays, keeps late game detection accurate across the entire clip, and fails safely (preserving the original per-app clip if disk is low or finalize is interrupted). Revisit direct mixing only if host GPU lab runs (`bench-replay-lab.sh` at 5–10 min) or real multi-hour recording usage show finalize time or temporary disk space is a genuine user bottleneck.
