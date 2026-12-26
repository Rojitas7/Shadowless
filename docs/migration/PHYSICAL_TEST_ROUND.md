# Physical test round — 0.4.0-dev bundle (owner present)

Nothing here is validated until you run it. Stable Shadowless is never touched: `physical-round.sh` refuses to start while the stable app or any `gpu-screen-recorder` runs, so close the stable app yourself first.

## Start / stop
```
tools/real-test/physical-round.sh prepare        # dev Core (real recorder) + replay + overlay + UI; opens the portal picker
tools/real-test/measure.sh ~/.local/share/shadowless-dev-test/perf.csv 1800 5 &   # RSS, CPU %, VRAM per process, no content
tools/real-test/physical-round.sh analyse        # counters, core.log (shortcuts/failures only), newest clips' tracks, overlay.log
~/.local/share/shadowless-dev-bundle-0.4.0-dev/shadowless-dev.sh down   # when finished (dev only)
```
Data (kept between rounds): `~/.local/share/shadowless-dev-test/` (clips, cfg, token, logs, perf.csv). Logs hold counters, states and error text only; no window titles, no clip contents. Look at them before sharing.
Audio under test: `tracks:1=system,2=mic,3=app:Zen` (play sound in Zen while recording).

## Tests (action → expected)
| # | Action | Expected |
|---|---|---|
| 1 | Open the dev UI | Dashboard like the original: status card, overlays toggle, Instant Clip / Recording tiles, System/Mic chips, recent replays |
| 2 | Gear → Settings | Original 460 px column, sections REPLAY → VIDEO → AUDIO → STORAGE → HOTKEYS → APPEARANCE; Cancel + Done in the header; page scrolls inside, nothing under the header |
| 3 | Change a toggle and a segment, press Cancel | Everything returns to the committed values; nothing sent to Core |
| 4 | Change the same, press Done | Page closes only if all applied; reopen: values kept; restart the UI: still kept |
| 5 | Make Core reject something (e.g. buffer length while stopped, or stop Core then Done) | Page stays, rejected change still pending, one banner, no stuck Done button |
| 6 | Language button → another language; restart UI | Whole UI translated, choice kept (dev config only) |
| 7 | Accent colour in Appearance | Palette switches live |
| 8 | Click About, language popup, tile dropdowns, volume popups | Open/close like the original, animations smooth |
| 9 | Library → open a clip | Plays with sound; progress bar, 0:00 / total update |
| 10 | Previous / Next buttons | Move through the library order; disabled at both ends |
| 11 | Speed button | Cycles 1.25x, 1.5x, 2x, then wraps 0.25x, 0.5x, 0.75x, 1x; the badge shows for ~1 s |
| 12 | Volume slider, mute, track chips | Level changes, mute silences, each chip adds/removes that track; overlap warning when "all audio" + app tracks |
| 13 | Video fills the area between header and transport | No video under the header/transport; resize the window: margins stay correct |
| 14 | Settings → Application audio shows a status line while capturing | "Recording: Zen." only if Zen really is a track; "Trying to record" if the recorder cannot confirm; "Not recorded: …" if unavailable. Nothing claims a track that is not captured |
| 15 | Alt+F10 | Toggle capture; indicator changes |
| 16 | Ctrl+Shift+F10 | Clip saved: indicator saving → saved, toast and sound |
| 17 | Alt+Z | Overlay V3 menu (arrows/Enter/Esc), also over a fullscreen game |
| 18 | Start Recording while Replay runs; stop one | Both work simultaneously; stopping one leaves the other running |
| 19 | Alt+F9 while recording | Pause/resume; while replay only: "not available in the current capture mode" |
| 20 | Close the UI window, keep playing; press the save hotkey | Core + overlay keep replaying; clip still saved |
| 21 | Reopen the UI | Reconnects, shows current state |
| 22 | Stop and start Core | Capture restores without the portal picker (portal restore token) |
| 23 | Saved clip, `analyse` | Tracks: "Track 1 (all audio)", "Track 2" (mic), "Track 3 (app)" |

## Resources (perf.csv)
Take a note at four moments: idle replay, while playing a clip in the UI, right after closing the UI, 5 min later. Compare `shadowless-app` (must disappear after closing; mpv memory freed), `shadowless-core`, `shadowless-overlay`, `gpu-screen-recorder` RSS / CPU % / VRAM. Report anything where the core or recorder grows after the UI closes.

## Not covered
Windows runtime, real multi-monitor overlay, WPF/Qt side-by-side (no Windows here).

## Exact commands
Start (close the stable Shadowless yourself first; this never touches it):
```
cd ~/.local/share/duo-worktrees/windows-a270f9/unified && tools/real-test/physical-round.sh prepare && (nohup tools/real-test/measure.sh ~/.local/share/shadowless-dev-test/perf-$(date +%H%M).csv 3600 5 >/dev/null 2>&1 &)
```
Finish (measure.sh also ends by itself after 3600 s; `[m]` keeps pkill from matching its own command line):
```
pkill -f "[m]easure.sh"; cd ~/.local/share/duo-worktrees/windows-a270f9/unified && tools/real-test/physical-round.sh analyse; ~/.local/share/shadowless-dev-bundle-0.4.0-dev/shadowless-dev.sh down
```
`down` only stops the dev Core and overlay recorded in the dev pid files; close the dev UI window yourself.
