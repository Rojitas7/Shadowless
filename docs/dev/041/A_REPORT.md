# Worker A Report — Advanced Audio 0.4.1 (`aud041`)

## 1. Reused code
- `duo/replaysave-codex` @ `cbcc696`: ported deferred `save-replay` IPC failure reason reporting (its patch 0417 -> our `0419`), `test_audio_stab.py` IPC fixture, `fake_gsr.rs` `REPLAY_ERROR`, and `crates/core/src/ipc/tests.rs` `replay_shortcut_reports_the_recorder_failure_to_the_dashboard`.
- Existing GSR patch series (`engines/gsr/patches/0402..0418`), `crates/contracts/src/lib.rs` (`TerminalInventory::confirms`), `crates/core/src/ipc/audio_layout.rs` (`RecordedAudio`, `ObservedLayout`, `AudioNotices`), `crates/media/src/audio_layout.rs` (`AudioLayout` v1/v2 tag format).
- No new dependencies added. Feature gates (`ADVANCED_APP_AUDIO`, `INPUT_OVERLAY`) left untouched.

## 2. Root cause findings (RC15 L2 replay save failure)
- **Timeline (`.duo-inputs/rc15-L2-fail/core.log:49-67`)**:
  - `20:10:30.658Z` `engine-audio ready mode=Both`; `mpv`, `Discord`, `Spotify`, `microphone` registered cleanly.
  - `20:10:31.085Z` `engine-audio app name="Zen" game=false` (line 58).
  - `20:10:32.363Z` (+1.278 s) `engine-audio app-failed name="Zen" reason="route-unavailable"` (line 59).
  - `20:10:48.716Z` and `20:11:00.619Z`: both `save-replay` attempts failed with `gsr error: Failed to save replay` (lines 62, 67).
- **Why Zen became `route-unavailable`**:
  - In `src/pipewire_audio.c` (patches `0410`–`0413`), `reconcile_owned_route` requires every matching `Stream/Output/Audio` node of an app to have `count > 0` output ports, all owned links in `bound && established && !rejected` (`PW_LINK_STATE_PAUSED` or higher), and stereo coverage when `declared_channels == 2`. If not ready within `route_failure_debounce = 0.5 s`, `check_route_setup_timeout` opens `missing_route_since` and `dynamic_route_status` logs `route-unavailable` after 0.5 s (`0410:33-55`).
  - **Hypotheses for Zen specifically** (core.log does not capture PipeWire node/port states): (1) *Most likely*: Gecko/Cubeb creates an idle/paused/corked `Stream/Output/Audio` node for a background tab with 0 active ports or links stuck in `INIT`/`NEGOTIATING` (< `PAUSED`); (2) transient browser stream teardown/recreation surviving `pw_core_sync` across the 0.5 s debounce; (3) mono/stereo `declared_channels` mismatch failing `first_layout` `stereo_ready` (`0413:131-132`).
- **Why one route failure rejected the entire replay**:
  - `replay_save_thread` (`src/recorder/replay_save.c`, patch `0407:326-329`) called `collect_route_omissions`, which recorded Zen's outage into `inventory->omitted`, then gated publication on `!gsr_audio_inventory_has_omissions(self->inventory)` — deleting the staged file (`replay_remove_stage`) despite valid video and healthy `mpv`/`Discord`/`Spotify`/`Mic`/`PC (other)` tracks.
  - Because `replay_route_failures` retains closed outages until they age out of the replay buffer, both saves (+16 s, +28 s) overlapped Zen's +2 s outage and were discarded. `TerminalInventory::confirms` (`crates/contracts/src/lib.rs:290`) also rejected any non-empty `omitted`.
- **Other lifecycle cases**:
  - *App close/restart*: clean close uses `pw_core_sync` (`route_loss_sync`, `0411`) to avoid false outages unless teardown exceeds 0.5 s or errors; restart gets a fresh 0.5 s setup grace.
  - *Device change*: WirePlumber link renegotiation on surviving nodes triggers `note_owned_link_loss` backdated to `route_verified_at` (`0412:278-280`).
  - *Browser multi-stream churn*: multiple `Stream/Output/Audio` nodes share `application.name="Zen"`; one idle tab marks `"Zen"` `route-unavailable` even if another tab plays fine.
  - *Late-start routes*: 0.5 s setup grace (`0410`); in-flight discovery at save emits `discovery-pending-at-save` (still fatal).

## 3. What changed
- `engines/gsr/patches/0419-Report-replay-save-reason-and-allow-app-route-warnings.patch` (new): ports `0417` deferred IPC failure-reason reporting from `duo/replaysave-codex`; adds `gsr_audio_inventory_omission_is_app_route_warning` / `gsr_audio_inventory_has_fatal_omissions` so per-app `route-unavailable` on replay saves publishes the clip with a warning in `omitted` (app stem stays silent for uncovered span; NO fallback to whole-PC capture -> zero exclusion leak, zero duplication), while `router-disconnected`, `route-fence-failed`, `PipeWire route history`, `audio-thread-failed`, `discovery-pending-at-save`, `additional_omissions`, and packet validation errors remain fatal.
- `engines/gsr/ENGINE_CONTRACT.md`: documented deferred `save-replay` failure reason in `data` and non-fatal per-app `route-unavailable` warnings on replay saves.
- `crates/contracts/src/lib.rs`: added `TerminalInventory::{is_app_route_warning, has_route_warnings}`; updated `TerminalInventory::confirms` to accept per-app `route-unavailable` warnings on `TerminalKind::Replay` while keeping all other omissions and `TerminalKind::Recording` strict.
- `crates/gsr-adapter/src/lib.rs`: updated comment for per-app route warnings.
- `crates/core/src/ipc/audio_layout.rs`: `RecordedAudio::event(DynamicAudioEvent::Terminal)` emits `event audio-degraded {"reason":"ReplayAudioRouteUnavailable","sources":[...]}` and records it in `details` when a replay succeeds with route warnings, while keeping the inventory for clip verification.
- Tests updated/added: `engines/gsr/tests/test_audio_fix3.py`, `engines/gsr/tests/test_audio_stab.py`, `crates/gsr-adapter/tests/support/fake_gsr.rs`, `crates/gsr-adapter/src/tests.rs`, `crates/core/src/ipc/tests.rs`, `crates/core/src/ipc/audio_layout.rs`.
- Design docs: `docs/design/MIXER_INTERFACE_041.md` ("Recorded audio layout" section), `docs/design/AUDIO_ARCH_041.md` (architecture comparison + recommendation).

## 4. Tests run and results
- `./engines/gsr/build.sh --no-build --work /tmp/shadowless-gsr-aud041-verify`: **PASS** (all patches `0001..0419` applied cleanly to GSR 6.2.1, tree `bdfde8aa141edf95ab8d6877234565e740569a3f`).
- `SHADOWLESS_GSR_SRC=/tmp/shadowless-gsr-aud041/src python3 -m unittest discover -s engines/gsr/tests -p <pattern>`:
  - `test_audio_fix3.py`: **13/13 PASS** (includes `route` warning publish, `route-fatal` reject, `route-history` reject, `early` error reason)
  - `test_audio_stab.py`: **10/10 PASS** (includes `test_deferred_replay_error_keeps_the_recorder_reason`)
  - `test_route_*.py`: **10/10 PASS**
  - `test_audio_tags.py`: **3/3 PASS**; `test_audio_fix4.py`: **6/6 PASS**; `test_rc9_routes.py`: **21/21 PASS**
- `cargo +stable test --manifest-path crates/contracts/Cargo.toml --lib`: **16/16 PASS**
- `cargo +stable test --manifest-path crates/gsr-adapter/Cargo.toml --lib`: **54/54 PASS**
- `cargo +stable test --manifest-path crates/core/Cargo.toml --lib audio_layout`: **12/12 PASS** (includes `replay_route_warning_emits_degraded_notice_and_keeps_exclusion_safety`)
- `cargo +stable test --manifest-path crates/core/Cargo.toml --lib replay_shortcut_reports_the_recorder_failure_to_the_dashboard`: **1/1 PASS**
- `cargo +stable build --workspace`: **PASS**
- Not run (require live host/PipeWire/binary rebuild): live PipeWire capture with Zen browser, rebuilt `gpu-screen-recorder` binary end-to-end test.

## 5. Measured vs calculated vs estimated numbers
- **Measured** (from `docs/release/AUDIO_MODES_040.md:116-129`, 12-thread NVMe/Btrfs): save-time `amix` adds 2.0–4.1 s for 2-min 623 MB replay, 42.4 s for 30-min 9.35 GB recording, ~0.7–1.0 CPU core, 74–84 MB RSS, temp disk = clip size, +0 ms/+21 ms A/V offset, bit-identical video.
- **Calculated** (from `src/recorder/audio_codec.c:86-95`, `ObsReplayEngine.cs:1937-1946`): AAC 160 kbps = `1.20 MB/min`/track (5 tracks = `6.00 MB/min`, 7 tracks = `8.40 MB/min`, 12 tracks = `14.4 MB/min`); Opus 128 kbps = `0.96 MB/min`/track (5 tracks = `4.80 MB/min`, 7 tracks = `6.72 MB/min`).
- **Verified constants**: GSR dynamic cap = `64` apps / `66` tracks (`dynamic_audio.h:10-12`); Windows OBS cap = `6` tracks (`ObsReplayEngine.cs:2545,2646,2958`, `Program.cs:35`).
- **Estimated**: external NLE track UX, live per-app encoder CPU scaling, 2 h save-time mix extrapolation (~170 s).

## 6. Open decisions & requests to Worker B / Opus
- **Owner decisions** (detailed in `docs/design/AUDIO_ARCH_041.md`): confirm Hybrid (C) with `Groups` as default advanced mode, deferring direct GSR group mixing, and whether to do source-level exclusion in 0.4.1.
- **Request to Opus**: when integrating, rebuild/package the GSR engine binary with patch `0419` so live Linux sessions get both deferred error reasons and non-fatal per-app `route-unavailable` saves; optionally port the `apps/shadowless-app` "Details" control from `duo/replaysave-codex` (not owned by Worker A) and surface `ReplayAudioRouteUnavailable` toast/notice in the UI.
- **Request to Worker B**: read `docs/design/MIXER_INTERFACE_041.md` ("Recorded audio layout") and ensure `v2` / `c` (destructive mix) groups never render expandable per-app sliders.
