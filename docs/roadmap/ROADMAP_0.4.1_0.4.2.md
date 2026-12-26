# Shadowless roadmap after 0.4.0 (owner decisions, 2026-12-13)

Document only. None of this is implemented during 0.4.0.

## 0.4.0: frozen scope
- Reliable Instant Replay, continuous recording with pause/resume, and PC + Microphone on two independent tracks (device capture).
- Functional Capture Overlays: an image or animated GIF appears in clips and stays invisible during gameplay. Recover the legacy implementation; no new composition engine.
- Comfortable playback, and Quick Editor trim and export.
- Legacy and RC9 settings migration, including custom hotkeys.
- Correct portal and overlay lifecycle.
- Input Overlay disabled.
- Gates: `contracts::ADVANCED_APP_AUDIO=false` and `contracts::INPUT_OVERLAY=false`. The deferred code and preferences are kept.

## 0.4.1: game and application detection (primary requirement)
- Inspect the real legacy detection first. It missed Sober, Friday Night Funkin' and others.
- One shared identification service for both platforms. Signals:
  - native executable identity;
  - window identity and the active application;
  - Flatpak app IDs and Steam AppIDs;
  - Wine and Proton processes;
  - supported launcher metadata;
  - independent games and custom executables;
  - user-defined rules as a fallback.
- Sober maps to Roblox where appropriate. Never report a launcher as the active game.
- Keep the gameplay context across a brief Alt+Tab, so a replay saved from another window is still classified correctly.
- Store reliable game and application metadata with clips.
- Event-driven where supported; no aggressive process polling.
- One service feeds:
  - clip metadata and advanced audio classification;
  - Gallery organization;
  - Discord Rich Presence;
  - Input Overlay presets;
  - future live HUD profiles.
- Evaluate Adsum, arRPC and gamewatch: their real implementation, maintenance, licences and data-source restrictions. Take only identification logic, never a whole external service.

## 0.4.1: advanced audio (architecture still undecided)
- Reconsider individual app tracks vs grouped recording and grouped exports.
- Requirements:
  - reliable recording;
  - no whole-clip rejection when one app route fails;
  - no unintended duplication;
  - explicit exclusion safety;
  - reasonable storage;
  - compatibility with external editors;
  - consistent behaviour across platforms.
- Preserve the existing advanced work and the Zen `route-unavailable` investigation on branch `duo/replaysave-codex` @ cbcc696:
  - The engine rejects a dynamic replay on any route coverage omission.
  - Patch 0417 reports the reason, with fixture tests and a Details control.
  - Open: why the route fails, and falling back to PC instead of rejecting.
- Mixer order: Game, Chat, Music, PC, Microphone.
  - Chat, Music and PC expand to their individual app tracks, only when those tracks really exist independently.
  - Game and Microphone have direct controls without dropdowns.
  - Volume and mute for every group and every independent app.
  - Group controls affect their children without destroying the children's own preferences.
  - Never show adjustable app tracks for a destructively mixed group.
  - The same mixer component serves the main player and the Quick Editor.

## 0.4.1: main player
- Restore the legacy player's visual direction, using both legacy branches' real implementation as the reference. This applies to the main player only.
- Large preview, comfortable controls, seeking and navigation, the shared mixer, direct access to the Quick Editor, and consistent styling.

## 0.4.1: logo and dynamic system tray
- Replace the moon logo with the CURRENT dashboard recording-status indicator. Reuse its exact geometry, colours, proportions and rotating animation. Do not invent a new circle, and do not copy the ChatGPT mockup.
- Add an Inactive variant.
- States: Inactive, Instant Replay, Recording, Paused, Saving/finalizing, Warning/Error. Recording and Replay together use the existing state semantics.
- The tray icon mirrors the same Core state as the dashboard and rotates where supported.
  - One authoritative capture-state model, with shared assets or rendering and a shared animation phase. No unsynchronized controllers.
  - No extra overlay window, and no rendering while the icon is inactive.
  - Cached frames, throttled D-Bus and Windows shell updates, and legibility at small sizes.
  - A static per-state fallback where animated tray updates are inefficient.
  - Measure the actual performance cost.
- Linux and Windows get separate tray adapters with the same resources and semantics.
- The application icon and launcher use the new mark. Animated launcher icons are not assumed to be possible.

## 0.4.1: Discord Rich Presence
- Update the existing RPC with the new identity and the new logo asset; the asset is not assumed to animate.
- Activity states: Replay enabled, Recording gameplay, Editing a clip, Browsing the library.
- Recognized game metadata, optional game info and elapsed time, and privacy controls.
- No window titles, paths or clip names by default.
- Graceful reconnection and support for client variants.
- Rate-limited updates.

## 0.4.1 / 0.4.2: Quick Editor (direction approved)
- Shadowless Settings visual language with a simplified CapCut layout. Fast and comfortable, not a professional editor.
- Layout:
  - a large preview dominates;
  - a compact, independently scrolling mixer on the right;
  - a full-width trim timeline below;
  - Trim mode by default, with an optional Compose mode.
- Recorded audio stays synchronized with the video and is controlled only through the mixer: enable, volume, and expandable groups where supported. No movable timeline track per recorded app.
- Priority 1, additional audio (quick gaming memes):
  - import local sounds and music, placed below the video timeline;
  - start time, duration, trim, drag, volume, simple fades;
  - remove or replace;
  - synchronized preview;
  - no video re-encode when stream copy stays valid.
- Priority 2: images and GIFs above the timeline, with position, size and duration. No transitions, keyframes or complex effects.
- Non-destructive editing; the original clip is preserved.
- Study FilmCraft, Cove Video Editor, Splice and OpenCut selectively, checking licences first.
- Reuse the Rust, Slint, mpv and FFmpeg infrastructure. Apply the Ponytail, Emil design and UI/UX Pro Max skills.
- Independent editing of recorded tracks and multi-clip projects belong to Studio.

## 0.4.2: Gallery
- Keep the window concept:
  - a reasonable maximum height with internal scrolling;
  - a fixed header, search and filters.
- Real thumbnails, with the title below, the game or app and the date, and the duration shown on the thumbnail.
- Views:
  - All clips, with configurable ordering;
  - Games, as virtual folders with no file moves or copies;
  - Date, as chronological groups, newest or oldest first.
- Search covers title, game and app. Keep the type and game filters.
- Manual classification corrections for unidentified clips.
- Thumbnail cache, lazy loading and virtualization.
- Depends on the 0.4.1 detection service.

## 0.4.1 / 0.4.2: Input Overlay
- Separate four parts: event capture, playback visualization, export-time composition, and the optional live HUD (later).
- Never burn the overlay into the original recording by default. Authorized events go into a synchronized sidecar.
- In the player and editor:
  - turn the overlay on or off;
  - pick a compatible preset after recording, e.g. DualSense for a DualSense clip if its events were captured;
  - position, size and opacity;
  - an accurate preview;
  - export with or without the overlay.
- Complete the existing DualSense work and keep the keyboard and mouse designs.
- Presets:
  - keyboard and mouse;
  - DualSense and other controllers;
  - osu! standard 2K and osu!mania 4K;
  - Geometry Dash and click counting.
- Rhythm games: configurable keys, plus current, peak and average KPS, per-key counts and an optional graph.
  - The owner will provide a friend's Python KPS counter as a reference. No final visual design before reviewing it.
- Performance and privacy:
  - event-driven capture;
  - bounded buffers and batched writes;
  - no readers while disabled;
  - no unrestricted keylogging: only authorized controls and gameplay context;
  - accurate timestamps;
  - sidecar trim and state reconstruction on seek;
  - no re-encode when the overlay is not burned in.
- Benchmark the impact instead of claiming it.

## 0.4.3: Auto Clips on Steam achievement unlock
- Status: RESEARCH FIRST, not implemented (owner decision 2026-12-14: do not implement yet).
- Goal: trigger a save from the existing Instant Replay buffer when a Steam achievement unlocks, reusing the existing game detection service (`src/Shadowless/GameIdentity.cs`, `src/Shadowless/GameCatalog.cs`) and the replay save path (`src/Shadowless/ObsReplayEngine.cs`, `src/Shadowless.EngineHost/ObsRuntimeEngine.Replay.cs`).
- Research questions:
  - Local detection options on Linux and Windows (offline, no Steam Web API key): Steam client local files, `userdata` stats/achievement cache changes, `steam_api` overlay notifications, Proton prefixes, and Steam's local logs.
  - Detection latency and per-game reliability across native and Proton titles.
  - Privacy: strictly local, no network calls.
  - Anti-cheat safety: read-only observation, no game injection or memory reading.
  - Configuration: per-game on/off toggle, pre/post seconds around the unlock.
  - Deduplication and rate limits (bursts of multiple achievements).
  - Acceptance criteria for promoting from research to implementation.

## Later: live HUD
- Optional in-game widgets, independent of the Alt+Z dashboard: live KPS and peak for osu!, rhythm-game keys, Geometry Dash CPS, a controller display.
- Lightweight, non-focus-stealing surfaces, with position, configuration and visibility controls.
- Investigate platform capture exclusion, so a widget is not burned into the recording unintentionally.
- No game injection and no anti-cheat workarounds.

## Later: Shadowless Studio
- An optional advanced module: multi-clip projects, independently movable recorded tracks, advanced audio editing, effects and transitions, keyframes, and complex composition.
- The Quick Editor stays lightweight.

## Tooling (separate from the Shadowless release branch)
- Only after the owner explicitly confirms a Google AI Pro subscription: investigate adding the currently supported Antigravity CLI to Duo as a third provider.
- Keep:
  - Claude Code as the only interactive interface, with Opus as the persistent lead;
  - Codex and Gemini as delegated workers;
  - quota-aware routing, session continuity, isolated worktrees and bounded concurrency;
  - clear authentication and cost boundaries.
- Verify the official docs and the subscription's capabilities first. Do not assume API credits are included.
- No paid API usage and no workflow change without approval.
