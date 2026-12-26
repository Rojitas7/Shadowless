# Shared Game & Application Detection (0.4.1 Design)

## 1. Repo Audit
- **Legacy Windows C#** (`src/Shadowless/GameIdentity.cs`, `src/Shadowless/GameCatalog.cs`, `src/Shadowless/Assets/GameCatalog.json` ~567 KB):
  - *Works*: Exact `.exe` lookup from embedded catalog (`discord-quest-completer` snapshot) plus collision disambiguation via Windows install paths (`steamapps\common`, `Epic Games`, `GOG Games`, `XboxGames`) and PE `productName`.
  - *Gaps*: Windows-only drive-path parsing; no Steam AppID, Proton/Wine, Flatpak, or native Linux support; no process-tree awareness (launchers/wrappers); no confidence/provenance; no Alt+Tab stability or manual overrides.
- **Unified Rust** (`crates/core/src/game_folders.rs`, `crates/contracts/src/audio.rs`, `crates/gsr-adapter/src/{wire.rs,process.rs,backend.rs}`, `apps/shadowless-app/src/{main.rs,library_view.rs}`):
  - *Works*: `game_folders.rs` sanitizes raw `game: &str` into safe clip folders; Gallery groups by folder (`""` -> `"Desktop / Unsorted"`); GSR wire protocol emits `DynamicAudioEvent::App { name, game: bool }` and honors `SHADOWLESS_GAME_AUDIO_APP` / `selected_game`.
  - *Gaps*: No shared Rust detection crate. Gallery has no structured `GameIdentity` (no stable ID or Steam AppID). Game audio classification relies on GSR string heuristics and manual `selected_game` matching, conflating or disconnecting active-app and audio-emitting-app identity.

## 2. External Prior Art (Verified from `.duo-input/refs/`)
| Repo | Implementation | Capabilities | Licence | Maintenance (`META.txt`) | Usage Policy |
|---|---|---|---|---|---|
| `yiesko/Adsum` | Rust workspace (`adsum-steam`, `adsum-detect`, `adsum-proc-events`) | Linux `/proc` + proc events, Steam VDF/ACF, Wine/Proton/Heroic, cache/generations | MIT (`LICENSE`) | Active (`2026-12-07`, 5 stars) | Architecture ref; MIT adaptable w/ NOTICE (none copied) |
| `OpenAsar/arrpc` | Node.js (`src/process/`) | Cross-platform process polling + Discord `detectable.json` exe matching | MIT (`LICENSE`) | Active (`2026-04-08`, 786 stars) | Architecture ref; MIT adaptable w/ NOTICE (none copied) |
| `drone540/gamewatch` | Go (`detector.go`, `steam.go`, `vdf.go`, `process_windows.go`) | Windows process/window hooks, Steam VDF/ACF, launcher/provider rules | None (`null`, no LICENSE) | Active (`2026-10-30`, 0 stars) | Architecture ref only (unlicensed; never copy) |
| `Vencord/GameDetection` | C++ Node addon (`process_linux.cc`, `process_win.cc`, `matcher.cc`) | Native OS process enumeration + exe/cmdline matching | GPL-3.0 (`LICENCE`) | Active (`2026-11-02`, 4 stars) | Architecture ref only (GPL-3.0; never copy) |

`crates/game-identity` is implemented from scratch in zero-dependency `std` Rust; no third-party code was copied.

## 3. Core Data Model
```text
GameIdentity {
  id: String,                    // stable canonical key: "steam:730", "flatpak:org.vinegarhq.Sober", "native:fnf-psych", "unknown:desktop"
  display_name: String,          // user-facing title: "Counter-Strike 2", "Roblox", "Friday Night Funkin' (Psych Engine)"
  steam_app_id: Option<u32>,     // canonical Steam AppID when known
  confidence: Confidence,        // ManualOverride > High > Medium > Low > Unknown
  provenance: Provenance,        // ManualOverride | SteamEnv | SteamCompatdata | FlatpakId | KnownRule | ProcessTree | WindowSignal | Fallback
  capture_context: CaptureContext {
    pid: Option<u32>,
    exe_name: Option<String>,
    runtime: RuntimeKind,        // Native | Proton | Wine | Flatpak | Unknown
    active_window: bool,
  }
}
```

### Active-App vs. Audio-Emitting-App Identity
Detection exposes **two distinct slots** so audio routing never corrupts gallery/overlay identity:
- `active_app: GameIdentity` — foreground/captured game or desktop session (drives Gallery folders, Discord RPC, Input Overlay presets).
- `audio_emitting_apps: Vec<AudioAppIdentity>` — per-PID/PipeWire-node identities mapped through the same resolver (drives Game Audio vs. Chat/Music routing, e.g. Wine `wine64-preloader` audio node resolved to its Steam/Proton `GameIdentity`).

## 4. Signal Sources & Resolution Priority
1. **Manual override**: User-pinned override keyed by `(exe_name | flatpak_id | steam_app_id)` or active session; always wins (`Confidence::ManualOverride`).
2. **Steam (Native / Proton / Wine)**:
   - `SteamAppId` / `SteamGameId` environment variables on target process or ancestor (`Confidence::High`).
   - `compatdata/<appid>` or `steamapps/common/<folder>` in exe/cwd/cmdline (`Confidence::High`/`Medium`).
   - Ancestor walk across `reaper`, `pressure-vessel`, `proton`, `wine64-preloader`, `wineserver` to recover `SteamAppId` when child stripped it.
3. **Flatpak & Known Wrappers**:
   - `FLATPAK_ID` env or `/proc/<pid>/root/.flatpak-info` (`Confidence::High`).
   - **Sober -> Roblox**: `org.vinegarhq.Sober` or `sober` binary resolves to `id: "roblox:sober"`, `display_name: "Roblox"`.
   - **FNF variants**: Psych Engine, Codename Engine, V-Slice, Kade Engine matched via exe/folder/cmdline tokens to stable FNF variant IDs.
4. **Launchers (Deprioritized / Filtered)**:
   - Steam client, Lutris, Heroic, Prism Launcher, Epic Games Launcher, EA App, Riot Client are tagged `Launcher` and never promoted as the active game when a child game exists or as a standalone game.
5. **Native Games & Platform Window Signals**:
   - Wayland (compositor-specific active-window protocol where available) / X11 (`_NET_ACTIVE_WINDOW` -> `_NET_WM_PID` -> `WM_CLASS`) / Windows (`GetForegroundWindow` -> `GetWindowThreadProcessId` -> `QueryFullProcessImageNameW`).
   - Window titles are optional local-only disambiguation hints when exe is generic (e.g. `java`, `electron`).
6. **Unknown / Desktop Fallback**:
   - Unrecognized desktop/shell or empty foreground resolves to `id: "unknown:desktop"`, `display_name: "Desktop"`, `Confidence::Unknown`.

## 5. Stability, Lifecycle & Performance
- **Active-window adapter (`window.rs`)**: `ActiveWindowAdapter` trait with `HyprlandAdapter` (`.socket2.sock` `activewindowv2` events -> `.socket.sock` `j/activewindow`/`j/clients` PID resolution + bounded fallback polling). Unimplemented stubs mark boundaries for generic Wayland, X11, and Windows.
- **Caching (`cache.rs`)**: Bounded `IdentityCache` keyed by `(pid, start_time)` (from `/proc/<pid>/stat` field 22) with TTL and automatic PID-reuse invalidation.
- **Service boundary (`service.rs`)**: `DetectionService` produces `service::CaptureContext { capture_identity, active_app, audio_emitting_apps }`. During recording, `capture_identity` is latched: ordinary Alt+Tab to non-game apps does not relabel; switching to another recognised game updates after hysteresis (`switch_hysteresis_ms`); `Unknown` stays `Unknown`.
- **Steam library (`steam.rs`)**: Local read-only `libraryfolders.vdf` + `appmanifest_*.acf` parsing with native (`~/.steam/steam`, `~/.local/share/Steam`) and Flatpak Steam root discovery.
- **Overhead budget**: Only inspect the focused PID + bounded ancestor chain (default max depth 12) and audio-emitting PIDs — **no full `/proc` enumeration** per tick. Target < 0.5 ms CPU/tick and < 256 KB resident cache.

## 6. Privacy Guarantees
- **No injection** (no DLL/LD_PRELOAD/ptrace), **no process memory reads**, **no invasive filesystem scanning**.
- **Window titles are never uploaded** or persisted to telemetry; only canonical `id`/`display_name` are stored locally for clip metadata.

## 7. Consumers Plan (Not Yet Implemented)
- **Gallery (0.4.1)**: Persist `GameIdentity` (`id`, `display_name`, `steam_app_id`) in clip metadata; derive folder name from `display_name` with manual recategorization override.
- **Game Audio Classification (0.4.1)**: Resolve audio-emitting PIDs to `AudioAppIdentity` and match against `active_app.id` to auto-assign the Game track without brittle string matching.
- **Discord RPC (0.4.x)**: Publish `active_app.display_name` / `steam_app_id` only when `confidence >= Medium` and user enabled RPC.
- **Input Overlay Presets (0.4.x)**: Bind per-game layout presets to `active_app.id`.
- **Auto Clips (tentative 0.4.3 — research only)**: Read-only Steam achievement event observation (local stats/log/IPC), strict event deduplication by `(steam_app_id, achievement_id)`, and real-world unlock-latency validation before any automatic trigger ships.
