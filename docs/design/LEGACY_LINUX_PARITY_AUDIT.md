# Legacy Linux parity audit (2026-12-09)

**Reference:** git `023bb25` = `dev/linux-0.3.8` (Qt 6 / C++ under `linux/linux/`), superset of release `linux-v0.3.7` (`87c207f`) with 33 more commits (hotplug, input access, AppImage). Read-only worktree: `~/.local/share/dev-artifacts/shadowless/legacy-linux-023bb25`. Legacy branch untouched.
**Method:** this audit is Claude's own static trace (UI -> persistence -> protocol -> Core -> adapter) with file refs. The three Codex read-only reviews (`duo review par`) only received the scratch diff and returned nothing useful; they were not retried (quota policy). Nothing here was run against a live session; "verified" means a unit test or code trace exists.

## 1. Overlay / window lifecycle (owner point 1)
| | Legacy (Qt) | Unified 0.4.0 |
|---|---|---|
| Surface | Dashboard is a wlr-layer-shell surface: layer Overlay, anchored on 4 edges, exclusive keyboard, scope `shadowless-overlay`, no decorations (`platform/hyprland/overlay_surface.cpp:9-31`) | Main app is a plain winit/Slint window (`apps/shadowless-app/Cargo.toml:25`, `backend-winit-wayland`): decorated, tiled/floating by the compositor |
| Placement | Shown on the screen under the cursor (`overlay_surface.cpp:38-43`) | Compositor decides |
| Open/close | Hotkey / `--toggle` -> `Controller::command` toggles `show()/hide()` (`app/controller.cpp:302`); Esc hides; hiding releases exclusive keyboard so focus returns to the game | Hotkey `toggle-overlay` only flips `interactive` and shows the small layer menu from `overlay-layer` (`crates/core/src/ipc/core.rs:471`). Nothing opens the app window; app is started manually (`shadowless-dev.sh ui`) |
| Edit on a clip | In-overlay editor inside the same layer surface | Menu actions `open-gallery/open-settings/open-editor` emit `event overlay-action open-editor` (`core.rs:641`), **no consumer exists** in `apps/shadowless-app/src` or `crates/client` |
**Root cause (confirmed by code):** the redesigned Quick Editor lives in the winit window, the overlay menu lives in the layer process, and the hand-over between them (launch/raise app, close menu) is not implemented. Status: **REGRESSED** (window behaviour), **MISSING** (open-editor hand-over, focus return).
**Adaptation plan (no redesign):** (a) resident `overlay-layer` (or Core) owns the lifecycle; hotkey -> Core `toggle-overlay` -> layer process shows the *app content* in a layer-shell surface: simplest is to give `shadowless-app` an optional layer-shell mode (Slint winit backend cannot do layer-shell; use the existing smithay-client-toolkit + software renderer path in `overlay-layer` to host the same `.slint` main window) ; (b) interim, cheaper: on `open-*` the app/launcher raises or spawns the app window with a Hyprland window rule (`float, fullscreen/size, stayfocused`, class `io.github.zefth051.ShadowlessDev`) and Esc/close returns focus via `hyprctl dispatch focuscurrentorlast`. Decision needed from owner: (a) is the faithful behaviour, (b) is a stop-gap. Test in headless sway (layer-shell supported by sway) never in the real Hyprland session.

## 2. Audio (owner point 4)
Legacy flow: `gpu-screen-recorder --list-audio-devices/--list-application-audio` (`capture/audio.cpp:28-60`) -> combos for output/input, per-application table with Track column, modes Automatic/Selected applications/Four tracks (PC/Game/Music/Mic) (`ui/settings_page.cpp:165-262`), mic boost 0-20 dB, mic/PC tracks 1-6, codec AAC/Opus, bitrate, Refresh button, mic **hotplug** via virtual null-sink + loopback re-pointed every 1.5 s (`audio.cpp:90-140`), per-source volume/mute levels file.
Unified flow: same GSR discovery in Core (`crates/core/src/audio_devices.rs:48-80`), exposed by client (`crates/client/src/audio.rs`), worker `publish_audio` (`worker.rs:304`), combos populated (`main.rs:440-470`), `-a device:/app:` args **unit-tested** (`crates/core/src/serve_unix_tests.rs:139,295-303`).
| Item | Status |
|---|---|
| Output/input device selection from detected list | EQUIVALENT-VERIFIED for args (tests); UI path IMPLEMENTED-UNVERIFIED end to end |
| Application capture selection | **PARTIAL/REGRESSED:** typed free text `Game+Chat, Music` (`ui/pages/settings/audio.slint:52-60`, `main.rs:480-492`); detected apps appear only as a comma hint (`main.rs:464`). Legacy: per-app table with Track picker. Core has the catalog entries (`AudioEntryKind::Application`) and `audio_routes`/`app_audio_disabled` keys (`settings/audio.rs:27-29`) that the UI never uses |
| Boost, tracks mode, audio codec | **Not connected in UI:** `enabled:false` placeholders (`audio.slint:42,48,73`) although Core implements `mic_boost_db`, `audio_codec`, `audio_bitrate_kbps` (`settings/audio.rs:34-45`) |
| Separate tracks / Four-track mode / mic & PC track numbers | MISSING in Core+UI (0 hits for four_track/mic_track) ; Core has role-based `audio_routes` instead (INTENTIONALLY-REPLACED candidate: confirm) |
| Volume/mute levels | Core `system_gain/mic_gain/*_mute` exist (levels file in `crates/gsr-adapter/src/audio.rs`); UI sliders in app not verified |
| Refresh button / hotplug | MISSING in UI (devices read at start/refresh only); legacy mic hotplug loopback MISSING in adapter |
**Design (platform discovery stays behind the adapter):** the `Backend` trait already has `audio_catalog()` (`gsr-adapter/src/backend.rs:261`); add (1) a protocol event `audio-catalog-changed` emitted by the adapter on a bounded poll (PipeWire/`pactl subscribe` stays Linux-adapter-only), (2) UI: replace the text field by a checklist of catalog applications with a track selector writing `audio_routes`, plus Refresh, (3) enable boost/codec controls wired to existing keys. Verify in isolation with a private PipeWire/null-sink session and the mock backend; never the owner's session.

## 3. Settings wired in Core but disabled in UI (confirmed differences)
| UI control (disabled) | Core key already implemented | File |
|---|---|---|
| Source Desktop/Game | `capture_source` | `video.slint:18` / `settings.rs:182` |
| Bitrate | `video_bitrate_kbps` | `video.slint:35` / `settings.rs:185` |
| Recording resolution | `resolution` | `video.slint:41` / `settings.rs:189` |
| Start Instant Clip when opened | `replay_on_launch` | `replay.slint:57` / `settings.rs:200` |
| Replay folder "Change..." | `output_root` | `storage.slint:20` / `settings.rs:201` |
| Audio codec / boost | `audio_codec`, `mic_boost_db` | `audio.slint:42,73` |
| Container | `container` | no UI row at all |
Also: label "Start with Windows" shown on Linux (`replay.slint:56`). Recording GPU: Windows-only (PLATFORM-SPECIFIC).

## 4. Feature matrix (non-audio)
| Legacy feature | Unified status |
|---|---|
| Replay buffer / continuous recording / pause / marker | IMPLEMENTED-UNVERIFIED on real GSR (mock + adapter tests); real GSR run is an owner gate |
| Codec, fps | Wired + enabled (codec, 30/60); fps beyond 60 not offered (Core allows 24-240) PARTIAL |
| Monitor / capture-target selection | Core `capture_source` + adapter (23 hits); no monitor picker UI: PARTIAL |
| Global hotkeys | Core shortcuts (portal) EQUIVALENT-VERIFIED by tests; Hyprland temporary bindings: IMPLEMENTED-UNVERIFIED |
| Overlay indicator / notifications / sound | Implemented in `overlay-layer` (layer-shell); position/style settings wired |
| Capture overlays (composited layers, live preview) | UI page exists; Core/adapter composition path: 1 hit in Core, 0 in adapter -> **MISSING/unconnected** pending check |
| Idle HEVC compression (`app/idle_compressor.*`) | **MISSING** (0 hits) |
| Discord Rich Presence | Core `presence.rs` implemented; toggle in UI; IMPLEMENTED-UNVERIFIED |
| Game detection / per-game folders | Core `game_folders.rs`, UI toggle: IMPLEMENTED-UNVERIFIED |
| Library, trash delete, merge, trim, track selection | Implemented (Quick Editor, Core media); trash Linux same-fs only: PARTIAL |
| Recovery history | NEW in 0.4.0 (not in legacy) |
| Input overlay (`overlays/input`, `helper/input_setup`) | separate unmerged branch; MISSING in unified |
| Camera sources (`capture/camera`) | MISSING |
| Self-updater, desktop entry, AppImage | PLATFORM-SPECIFIC / INTENTIONALLY-REPLACED (dev bundle); not in scope |
| Localization | i18n scaffold (en/es .po); Rust-composed strings untranslated: PARTIAL |

## 5. Priorities (confirmed differences only)
1. Overlay lifecycle: open-editor hand-over + focus return (owner decides (a) layer-hosted vs (b) window-rule stop-gap). Biggest workflow regression.
2. Audio: application checklist with track picker + Refresh + enable boost/codec (all Core-backed). Then mic hotplug in the adapter.
3. Enable disabled Video/Storage/Replay controls that Core already implements (bitrate, resolution, source, replay_on_launch, output folder, container); fix "Start with Windows" label.
4. Verify capture overlay composition path; decide on idle compression.
5. Input overlay / camera: owner scope decision (not regressions of the Quick Editor).

## 6. Proposed ownership
- Claude: lifecycle (overlay-layer/Core/app), audio UI + protocol event, settings enablement (all in `apps/` + `crates/core`), integration and headless-sway verification.
- Codex (only if quota >=50% or owner OK; never `--critical`): adapter-side audio hotplug watcher (`crates/gsr-adapter/src/audio.rs`), and a focused review of the lifecycle change. One slug per part, disjoint files.

## Update 2026-12-09: audio redesign
Section 2's four-track selector is superseded by `AUDIO_GROUPS_DESIGN.md` (groups: Game, Chat, Music, Mic, PC; per-backend track limits; export gain). Model, Core setting, GSR naming and media gain are implemented and tested; the audio settings page, editor panel, hotplug watcher and the real-GSR checks (late-starting apps, mp4 track titles) remain open. Overlay lifecycle restoration (section 1) is still pending and unchanged.
