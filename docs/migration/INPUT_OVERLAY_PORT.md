# Input overlay and input authorization port (LEGACY_PARITY H2, H3)

The legacy branches (`duo/inacc-*`, `duo/vinput-rv-*`, input-overlay phase 1) are already ancestors of
`dev/0.4.0-unified`, so there is nothing to git-merge: the work is porting the C++/Qt modules under
`linux/overlays/input` and `linux/helper/input_setup` to the Rust Core and Slint app **without redesigning
formats**. Layout JSON, the `<clip>.inputs.json` schema 1 sidecar, the udev rule and the pkexec helper are kept.

## Done: `crates/input` (platform independent library, `shadowless-input`)
| Module | Legacy source | Tests |
|---|---|---|
| `layout`, `types`, `timeline` | `core/layout.cpp`, `input_types.h`, `input_timeline.cpp` | `tests/sidecar.rs` (strict reader, allowlist, malformed files, windows) |
| `recorder`, `session` | `source/input_recorder.cpp`, `input_sidecar_session.cpp` | `tests/sidecar.rs` (round trip, retention, pause rule, layout change, atomic write) |
| `keymap` (closed evdev table + device-state `Aggregator`) | `source/evdev_keymap.cpp`, state half of `evdev_source.cpp` | `tests/evdev_state.rs` (multi-device counts, hats, triggers, SYN_DROPPED) |
| `evdev` (Linux source thread: scan, inotify hotplug, retry backoff, stuck-key release, user retry) | `source/evdev_source.cpp` | `tests/evdev_source.rs` (pipe-backed fake backend) |
| `access` (sysfs enumeration, grouping, triples, pkexec grant/revoke with sha256-staged helper, exit-code mapping) | `access/input_access.cpp` | `tests/access.rs` (classification, injection, tamper, staging, outcomes) |

Windows builds the crate without `evdev`/`access` (cfg-gated); the model, sidecar and layouts are shared with the
future low-level-hook source. Privacy rules are unchanged: only allowlisted ids leave a source, no text, scan codes,
device names or wall-clock times.

## Integration status (2026-12-10)
Done and automated-verified: Core settings/service/verbs (3687527); live HUD in the overlay process, fed by the overlay
`config` frame (`hud`, `hcorner`, `hscale`, `hopacity`, `hw`/`hh` in hundredths, `hkeys` = `Layout::compact()`) and the
existing `{"ev":"input"}` edges, shown only while replay/recording runs (fe41cfa); Settings → Input with consent card,
device selection, grant/revoke/retry and the polkit outcome event (844f3e8); Media Player playback of `<clip>.inputs.json`
with a show/hide toggle (32ac4bb); helper shipped next to the Core binary in the dev bundle (ef2e465).
Evidence: unit tests (`system_page`, `input_playback`, `compact_layout_geometry_round_trips_for_every_builtin`,
`overlay_config_carries_the_input_hud_only_when_a_layout_is_chosen`) and private-compositor screenshots with synthetic
sidecars/edges. No real device was read, the pkexec dialog was never invoked.

Still open: Quick Editor sidecar view, and exports: a trimmed/exported clip gets no input sidecar (the original keeps its own), live presses in the Settings
preview (it shows the layout at the chosen size/opacity, static), Windows low-level hook source (item 6), physical validation (item 7: real keyboard/mouse/DualSense
hotplug, sidecar timing against video, pkexec with the owner's polkit agent), translations of the new strings.

## Original wiring plan

1. **Core settings** (`crates/core/src/settings`): keys `input_layout` (`none` or a built-in id), `input_sidecar`,
   `input_corner`, `input_scale` (50..200), `input_opacity` (20..100); defaults off, same sanitising as the legacy
   `InputOverlaySettings`.
2. **Core service** (`ipc/input.rs`, Linux): owns one `EvdevSource` (started only while the overlay or the sidecar
   needs it) feeding a shared `SidecarSession`; capture hooks call `capture_started`, `recording_started/paused/
   stop_requested`, `replay_save_requested`, and `write_clip` before the clip is published (`publish_saved_clip`).
   A failed write never affects the clip.
3. **IPC verbs**: `input status`, `input devices` (grouped, with readable flag and alternatives), `input grant
   <triple...>`, `input revoke`, `input retry`. `grant/revoke` block on the polkit dialog: run on a worker thread and
   reply through a new `Message::InputAccessDone`. Events: `event input-status`, live edges for the HUD feed.
4. **App**: Settings page (layout dropdown, sidecar opt-in with the typing-keys warning for `scope=full`, corner/
   scale/opacity, consent card with per-device grouping, revoke) and the live overlay in `overlay-layer`; player
   renders `InputTimeline::state_at` over the clip (`player.rs`, `player.slint`) and Quick Editor shows the sidecar.
5. **Packaging**: ship `shadowless-input-setup` (C++ helper, unchanged) under `usr/libexec/shadowless/` and the rule
   template; `InputAccess::discover` already searches those paths.
6. **Windows**: low-level hook source (`WH_KEYBOARD_LL` / XInput) feeding the same session; layouts already carry
   `win`/`vk` codes. Out of scope until the Linux path is validated.
7. **Physical validation (Phase F)**: real keyboard/mouse/DualSense hotplug, sidecar timing against video, pkexec
   dialog with the user's polkit agent. Legacy results: `docs/migration/FEATURE_MATRIX.md`.
