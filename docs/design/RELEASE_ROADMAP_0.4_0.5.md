# Release roadmap 0.1.0 → 0.4.0 (product direction, updated 2026-12-26)

Guides architecture decisions; it is not a commitment to ship dates.

Release sequence (owner decision, 2026-12-26 — public launch renumbered to 0.1.0 on a clean repository):
- **0.1.0** — Initial Public Release: Unified Foundation, Reliability & UI/UX Polish (consolidating prior internal 0.4.0 + 0.4.1 work)
- **0.2.0** — Performance, Resource Efficiency & Non-Destructive Input Overlay (formerly 0.4.2)
- **0.3.0** — Smart Capture, Automatic Audio Groups & Storage (formerly 0.4.3)
- **0.4.0** — Identity, Customization & Modularity / Shadowless Studio (formerly 0.5.0)

## 0.1.0 — Initial Public Release (current)
Unified Rust Core + Slint UI + platform adapters (GSR on Linux, OBS host on Windows). Real overlay; reliable full-display capture and monitor selection; GPU selection only where the backend supports it; Windows hybrid-GPU compatibility and capture health diagnostics; hierarchical Quick Editor (gain, mute, Trim/Compose, grouped export); safe Recovery Store; **editing session survives Alt+Z and exports finish while the overlay is hidden**; physical validation; reliable Linux and Windows builds.
- **Keep `INPUT_OVERLAY = false` and `ADVANCED_APP_AUDIO = false`** in 0.1.0.
- **Stabilization included (formerly 0.4.1):**
  - `PerMonitorV2` DPI awareness in `Shadowless.EngineHost` (native 1080p capture, no 6.2 s DXGI fallback on same-GPU displays).
  - WinRT `AppCapabilityAccessStatus.Allowed = 4` mapping in `WgcBorderlessAccess.cs`.
  - Persistent OBS/EngineHost log file (`%LOCALAPPDATA%\Shadowless\state\logs\enginehost.log`).
  - Auto-create `Videos\Shadowless` before EngineHost start; clean empty state in `Recent replays`.
  - `RestartReplayWindow` async `"stop"` callback race fix + immediate Core/UI fault resync + EN/ES translations.
  - SVG chevrons replacing missing Unicode glyphs (`▾`/`▴`); `rcWork` safe overlay geometry with property-based tests; `Alt+F9` no-op/brief toast when `NotRunning`; startup logs; clean staging.
- **Final 0.1.0 UI/UX polish pass (2026-12-26):**
  - Fixed silent audio in Quick Editor by applying the shared mixer route through `Mpv::apply_audio` when a clip loads.
  - Restored compact Dashboard tiles (`Instant Clip` / `Recording`), clean footer (`codec · fps` + folder path, no gray box / redundant `Save clip` button), and fixed volume popover anchoring directly below its chip.
  - Removed Microphone toggle from Settings → Audio (mute is managed from the main overlay and hotkey).
  - Contextual top-right `×` and `Esc`: subviews return to the previous view / Dashboard; only Dashboard hides the overlay.
  - Unified solid bottom Transport across Player and Quick Editor (truly centered playback cluster in Player, removed redundant `Audio groups ⌄` in Quick Editor, clearly visible interactive `+ Add audio` on empty Compose lane, 100% fullscreen with no top bar and auto-hiding bottom controls).
- **Pre-release gates:** smoke test on Windows 11 (`laptop-win`) and real Wayland visual/audio verification via `agent-gui` on Linux.
- **Existing audit inputs preserved:** symlinked-ancestor spool failure, replay route-outage contract, abrupt app termination, managed-microphone overruns, GlobalShortcuts portal auto-rebind.

## 0.2.0 — Performance, Resource Efficiency & Non-Destructive Input Overlay
Measured, not speculative: CPU/RAM/GPU overhead, idle wakeups, resident overlay, replay buffer, IPC, worker scheduling, media jobs, thumbnail/waveform caches, startup/shutdown, dependency and build size, long-session stability, comparable Linux/Windows benchmarks. Builds on 0.1.0 stability baselines.
- **Enable non-destructive Input Overlay (`INPUT_OVERLAY = true`) on Linux + Windows:**
  - Extract a platform-independent `InputSource` trait in `crates/input` (Linux reuses existing `evdev.rs` + `access.rs`; Windows adds passive `RawInputSource` via `WM_INPUT` / `RIDEV_INPUTSINK`, safe against anti-cheats).
  - Reuse `<clip>.inputs.json` (schema 1) sidecar + `InputTimeline` + `InputHud` (already in Player; add toggleable HUD in Quick Editor).
  - Trim preserves and retimes `<clip>.inputs.json` (keeps stream-copy fast and non-destructive; **no burn-in in 0.2.0**).
  - Event-driven capture with bounded coalescing; disabled functionality opens no input readers and adds zero recording overhead.
  - Approved look (owner, 2026-12-11): `docs/design/input-overlay/approved-hud.png` (`approved-qwerty-layout.json`).

## 0.3.0 — Smart Capture & Storage
- Game detection (stable identities, capture-interval context, automatic clip organisation, automatic Game audio routing), then dedicated game-only capture. Full-display capture stays as the alternative. No OBS-style scenes.
- Smart Compression and audio storage optimisation (see below). Internal timeline range removal only after approval.
- Detection research first (read-only): existing Shadowless code (legacy detection, capture-target tracking, game-aware library, Rich Presence, game folders), then replayd, RePlays, Playnite, Lutris, Gaming-Status-Agent, gamewatch, Rekaptr — verify availability, source, function and licence per file/function before any reuse. Mechanisms: Hyprland event IPC, KWin, X11/Wayland, Steam AppID/appmanifest, Proton/Wine, Lutris/Heroic, Windows foreground events/process identity, Steam/Epic/Xbox metadata, OBS capture-target info. Event-driven, cached catalogs; handle Alt+Tab, several games, launchers, child processes, Minecraft/Prism, Roblox, non-Steam. No injection, no process-memory reads. Classification uses the real capture interval and target, not the window focused at save time. Game identification stays separate from game-only video capture.
- Storage research: recover the legacy idle HEVC compression code first; reuse FFmpeg and supported hardware encoders; AAC vs Opus, VBR, mono, silent streams, per-track vs global bitrate, stream-copy, H.264/HEVC/AV1, quality-based encoding, storage profiles, selective idle compression with a minimum worthwhile saving, VMAF/SSIM/PSNR. Keep independent audio tracks, group metadata, markers, chapters. Never recompress optimised clips, never replace an original before the output is verified, no savings claim while Recovery Store still holds an equivalent original, never compete with recording/replay/gaming/higher-priority exports.

### 0.3.0 first-class requirement: automatic audio groups
In 0.1.0, advanced per-app groups remain behind `ADVANCED_APP_AUDIO = false`. 0.3.0 makes automatic classification the default:
- Categories: Game (detected game apps), Chat (communication apps), Music, Browser (optionally separate), Microphone (selected input), PC (everything left over), plus user-defined groups.
- Manual assignment always overrides the automatic class; one source lives in exactly one group (no duplicates); combined and individual modes within the backend track budget (GSR_TRACK_LIMIT); when extra groups exceed the budget the UI explains and asks, it never silently drops audio.
- Reuse: the planned game-detection service, application identities, launcher metadata, backend audio capabilities and the shared game catalog. No continuous process polling: classify on PipeWire/portal events and on game-session start.
- Research before promising: can a RUNNING GSR session take applications that start emitting audio later (likely requires a restart or the "PC" catch-all group; the Windows backend is separate)? Do not promise dynamic routing until verified. Keep the recording-time stream mapping stable (layout tag is written at start).

### 0.2.0 Input Overlay note
The non-destructive Input Overlay (`INPUT_OVERLAY = true`, Windows `RawInputSource`, Linux `evdev`, Quick Editor HUD toggle, and sidecar retiming on Trim) is consolidated in the **0.2.0** section above. Efficiency gates (zero open readers when disabled, event coalescing, bounded sidecar size) apply directly to that rollout.

## 0.4.0 — Identity, Customization & Modularity (documentation and planning only)
Simple by default, customisable on demand, lightweight always.
- Visual identity and theming (accents, configurable/reduced motion, progressive disclosure, restore defaults).
- Custom sounds per event (saved, start/stop, marker, export done, errors): per-event enable/volume/preview, silent mode, load on demand with a bounded cache, keep them out of recordings where backend routing allows (document limits).
- Custom overlays (indicators, notifications, position/size/opacity/colours/images, bounded animation, input-overlay look, presets): declarative assets, no scripts; user-only vs recorded-in-video overlays are distinct; disabled overlays do no background work.
- Optional advanced editor "Shadowless Studio": separate downloadable component and its own window; the Quick Editor stays in the base install. Candidate FilmCraft is unconfirmed: verify source, licence/attribution, architecture, performance, platform support and integration cost before adopting. Must never load into the resident recorder process.
- Component manager: versioned manifests, compatibility checks, integrity verification, safe install/removal, evaluate signing and rollback; offline-complete base install with built-in fallback language; no third-party executable extensions initially.
- Budget: negligible idle overhead for unused features, bounded cost for enabled ones, compared against the 0.2.0 baseline.

### 0.4.0 / Shadowless Studio: Input Overlay
- Consider custom overlay layouts, downloadable presets and an optional baked-in overlay export (video re-encode).
- The original video stays unchanged unless the user explicitly requests a rendered export.

### Input Overlay privacy (applies from 0.1.0 onward)
- No unrestricted global keyboard logging. Investigate reliable game-context restrictions, sensitive-input
  handling (e.g. password fields, other apps) and bounded event retention.
- Never expand device permissions silently; any wider access goes through an explicit user grant.
- Document the limitation: with portal-based desktop capture, a live on-screen HUD cannot be excluded from the
  recording (recording-only visualization = sidecar + playback HUD).

## 0.4.0 theme direction (recorded; nothing below is implemented)
Semantic tokens in `ui/theme.slint` (surface-panel/nav/group/field, state-hover/selected, radii, spacing, backdrop opacity dashboard 0.80 / secondary 0.90) are prepared so 0.4.0 swaps values, not components.
Planned theme modes: Shadowless Default, Follow system, Custom imported theme.
- **Custom accent colour (HEX) is a 0.4.0 customisation requirement:** validated `#RRGGBB`, contrast-checked against the semantic tokens, live preview, reset to default. Not implemented in 0.1.0.
- Linux: consume an existing generated palette (DMS / Matugen) instead of analysing wallpapers; event-driven (file watch / portal setting-changed), no polling, no resident analyser; fully functional without DMS or Matugen.
- Windows: native accent/appearance APIs behind the same semantic model.
- Later customisation (declarative, bounded assets, no remote code): colours, theme packs, component shapes, dashboard layouts, icon packs, configurable opacity, animations, sound packs, custom recording overlays.
- Not in 0.1.0–0.3.x: no visible controls for any of this, no downloadable packs.

## 0.4.0 interface direction (design directions, not requirements; nothing implemented)
We will explore several visual concepts before committing to a redesign. 0.1.0 keeps its current unified interface.
- **Starting point.** The owner prefers the compact Alt+Z quick-menu layout over the current Linux app dashboard:
  - four large tiles (Instant Replay, Recording, Gallery, Capture Overlays);
  - a quiet header with the capture state;
  - a row of secondary actions (Audio, Microphone, Folder, Settings).
  This layout is a strong candidate structure for the unified interface. It is a starting point, not the final
  design.
- **References, kept as they are:**
  - `docs/design/references/0.5.0/quick-menu-0.4.0-software-renderer.png`, rendered by `tools/dev/o5-shots`;
  - `MenuView` in `apps/overlay-layer/ui/overlay.slint`, with its `BigEntry` and `LineIcon` components and the
    `C` palette;
  - `menu_fit` in `apps/overlay-layer/src/main.rs`;
  - for comparison, the current app dashboard `apps/shadowless-app/ui/pages/dashboard.slint`.
- **Distinctive identity.** One shared visual identity on Linux and Windows. It should not resemble other gaming
  capture applications. Shadowless gets its own iconography and visual language.
- **Colour roles.** Purple is the primary brand accent. Red is reserved for active capture states.
- **Motion.** Meaningful animations and polished microinteractions that explain state, never decoration that costs
  frames.
- **Space.** Better use of the available space without giving up minimalism.
- **Two surfaces:**
  - a compact Alt+Z dashboard for use during gameplay;
  - a larger workspace for the gallery, playback, editing and advanced settings.
- **Modularity.** Modular customization, themes and optional components. This builds on the token, theme and
  component-manager plans above.
- **Consistency.** The same behaviour across platforms and renderers: femtovg and the software renderer.
  - Lesson from O5: never rely on `transform-scale` or `transform-rotation`; drive size and shape from geometry or the
    window scale factor.
  - Check every concept with a multi-frame software-renderer run, as `tools/dev/o5-shots` does.
- **Performance.** Minimal overhead during gameplay. The overlay renders only while it is visible or animating, and
  it is measured against the 0.4.2 baseline.
