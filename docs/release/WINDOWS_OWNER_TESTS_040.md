# Windows 0.4.0 — native validation (owner or a tester, on real Windows)

Nothing on Windows has ever run outside CI. Everything below is the minimum native evidence required before any
Windows 0.4.0 asset is attached to a release: 0.3 clients would update to it automatically
(`docs/release/RELEASE_CHECKLIST_040.md` §Upgrade). Detailed steps live in the linked documents; this is the order.

## 0. Get a build (needs owner authorisation)
No Windows SDK exists on the Linux host, so binaries only come from Windows CI: authorise `tools/ci/push-ci.sh`
(sanitized mirror, audit gate) and dispatch Unified CI with `release_package` (job added by duo/winpkg-codex). Output:
`Shadowless-0.4.0-Setup-win-x64.exe`, `Shadowless-0.4.0-Portable-win-x64.zip`, `SHA256SUMS.txt`
(`docs/release/WINDOWS_PACKAGING_040.md`). Verify hashes with `Get-FileHash`.

## 1. Upgrade from 0.3.3 (≈15 min, a PC or VM with 0.3.3 installed and a few clips)
1. In 0.3.3 change one setting (e.g. FPS) and note shortcuts, audio routes, output folder.
2. Quit 0.3.3, run the 0.4.0 Setup. Start Shadowless. Expect: settings, shortcuts, audio choices and the clip folder
   carried over; clips listed; `%APPDATA%\Shadowless\config.json` byte-identical (compare hash before/after).
3. Run `Shadowless.exe --background` twice: one Core (`tasklist | findstr shadowless-core`).
4. With 0.3.3 still running (second test PC or reinstall), start 0.4: it must refuse with "previous version is still
   running"; `Shadowless.exe --quit` closes 0.3.
5. Uninstall via Apps & features: `%APPDATA%\Shadowless\config.json` and `core-settings` still exist.
6. Rollback: reinstall the 0.3.3 Setup; it starts with its old settings.

## 2. Capture (black-frame fix, W4) — single-GPU desktop + (if available) a hybrid laptop
Follow `docs/design/WINDOWS_CAPTURE_READINESS.md` "Windows owner validation". For every saved clip run
`python .\tools\windows-kit\verify-clip.py <clip>`: PASS needs changing, non-black frames. Record Automatic, explicit
DXGI, explicit WGC; on the hybrid laptop select the iGPU display with the dGPU as capture GPU.

## 3. Daily features (≈15 min)
Tray icon and menu; global shortcuts (save replay, toggle dashboard, record, pause); dashboard opens and fits at
100/125/150 % scaling; in-game indicator and saved toast + sound over a borderless game; Instant Replay save; recording
with pause; clip library; Media Player plays with sound; Quick Editor trim + export; settings survive a restart;
log out/in with launch-at-login on → exactly one instance; tray Quit leaves no `shadowless-*` process.

## 4. Audio (Win10 19045 and Win11)
`docs/migration/WINDOWS_AUDIO_PARITY_040.md` (written by duo/winaudio-codex): system, microphone, per-app tracks,
device switch, mic unplug/replug, the Windows 10 mixed-audio notice, track titles via
`ffprobe -show_entries stream_tags=title <clip>`.

### 4a. Audio modes and exclusions (0.4.0 final)
Settings -> Audio. For each mode save one replay while a game, Discord (or a browser call), a music player and the
microphone all make sound, then run the collector with that clip (below). Expected tracks:

| Mode | Windows 11 (build >= 20348) | Windows 10 |
|---|---|---|
| Single track | 1 track: everything, microphone included | same |
| Dual track | PC, Microphone | same |
| Groups | PC first, then Game / Chat / Music / Microphone for each category left separate; a category turned off is heard on PC, never muted | PC + Microphone, with a notice before recording |
| Individual tracks | PC, then one track per application (OBS limit shown in Settings), Microphone | Dual, with a notice |

Exclusions (Settings -> Audio -> Excluded applications): exclude the music player, save a replay in every mode:
its sound must be on **no** track (Windows 11). Play a clip in Shadowless's own player while recording: its sound must
be on no track. On Windows 10 the section is disabled and says excluded apps are still recorded.

## Diagnostic collector
`powershell -ExecutionPolicy Bypass -File tools\windows-kit\Collect-Diagnostics.ps1 -Clip <clip.mp4>` (read-only;
writes a folder and zip on the Desktop: Windows build, per-app capture support, GPU/driver, VC++ runtime versions,
install hashes, Shadowless processes, audio devices, settings, recent logs, and each clip's track titles and
loudness). Never executed yet: report any script error together with the results.

## Report
Windows build number, GPU(s) + driver, each step PASS/FAIL, the collector zip, failing clips.
