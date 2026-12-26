# Shadowless 0.4.0: guided physical acceptance (Linux + Windows)

This is the only sheet you need. Work down each table. Write **P** (pass), **F** (fail) or **B** (blocked, meaning it could not be tried, for example the device was missing) in the box, then go on.
- **F**: note the step id and what you saw, and continue. Each step names its component, so a failure is fixed and retested on its own. Repeat only that step and the **ALWAYS** rows.
- **B**: it is not a failure. That item stays open for sign-off.

**Platform PASS:** every row is P, or B with your written acceptance of the gap. **FAIL:** any F.

<!-- CANDIDATES:BEGIN -->
| Platform | File (in `~/.local/share/dev-artifacts/shadowless/release-staging/0.4.0/`) | SHA-256 | Built from |
|---|---|---|---|
| Linux | `linux/Shadowless-0.4.0-linux-x86_64.AppImage` | `fc65233cc7b3a3a7033f025b00207af82420011e8864b9bb9458f809a6db0851` | `ef86337` (RC14), engine 0001–0416 |
| Windows | `windows/Shadowless-0.4.0-Setup-win-x64.exe` | `55a90fad2b5380dc50180505d53f40636e4b33c591afac56335302dc8d6ead65` | mirror `7dabf52` of `96c261a` (CI run 49093747705; binary sources identical to `ef86337`) |
| Windows | `windows/Shadowless-0.4.0-Portable-win-x64.zip` | `24956fe9fd7ca8e9ee09d98dc992da8f6950aa7b0dbc2a42291dd476dd051f99` | same |
| Windows | `windows/Collect-Diagnostics.ps1` | `34f06d0ad4ad6e59d9cab7c922b5e287953dc2719d5121c53e4e22be2ba4a778` | `96c261a` |
<!-- CANDIDATES:END -->

**Already proven automatically; do not retest:**
- unit tests;
- package contents and notices;
- cold start, single instance, quit and socket cleanup on Linux;
- 0.3 → 0.4 settings migration with the 0.3 file left unchanged;
- synthetic capture lab on Linux (real engine, NVENC, private PipeWire): replay, continuous, all four modes, exclusions incl. low-disk fallback;
- Windows CI: Setup over a simulated 0.3 layout, cleanup, migration, uninstall keeping clips, VC++ signature check, Core↔EngineHost recording/pause/replay on windows-2022/2025, start without a Vulkan loader.

**Only you can prove these:**
- real screen and game capture;
- hardware encoding and no black frames;
- real audio devices (Discord, MCHOSE and YU7 switching, mic);
- overlay over a real game;
- the real 0.3.3 upgrade;
- device Dual capture on Windows 10.

---

## Two-phase plan for today (RC14 now, RC15 targeted)

Two fixes are in progress: hotkey capture and labels, and Windows Quick Editor video re-encoding. Neither touches capture, audio routing or the engine. Results on the current candidates carry over to RC15 once the RC15 diff is confirmed to leave those paths unchanged.

| Phase | Linux (current: RC14) | Windows (current: run 49093747705) |
|---|---|---|
| **Now** | L1, L10-L15, L17, L18 and D1. Wait until Opus says the builds are idle, because capture measurements must not overlap builds. | W1-W7, W10, W12, W14, W17-W19 and D1 |
| **RC15 / new Windows run** | L2, L16, L19, L20, **H1**. ALWAYS rows again: L13, L15, L18 (quick) | W4, W6, W7, W11, W13, W15, W16, **H1** |

> **Owner decision (2026-12-13): legacy 0.3 → 0.4 hotkey migration is NOT release-blocking.**
> - The shortcut system changed and the Linux user base is small. The existing migration improvements stay (including the swapped/shifted fix 0b62101), but legacy hotkey edge cases get no more work.
> - **Mandatory instead:** custom shortcuts must survive every future 0.4.x → 0.4.x upgrade. Check H1, then upgrade to the next candidate and confirm the F8/Ctrl+F8 binding is still assigned and working.


| # | Do | Expect | Covers | Result |
|---|---|---|---|---|
| H1 **ALWAYS** | Settings → Hotkeys. Click each shortcut once: every label is different. Click "Save replay" and press **F8**. Then rebind it to **Ctrl+F8**, and press Esc during a third rebind. Click it again and press the shortcut used by "Toggle overlay". Finally press F8 / Ctrl+F8 in a game. | Each capture ends right after the keypress. F8 and Ctrl+F8 are shown and saved; Esc keeps the previous key; the conflict is reported and nothing changes. No shortcut fires while rebinding. Pressing the saved key in the game saves a replay. | Hotkey capture / registration | |

## D1 — Device Dual on Linux and Windows

Use the default output and enable the mic. Play a steady PC tone, speak, mute only the mic for several seconds, unmute, and switch the OS default output while replay is running. Save the same window. Expect exactly two tracks titled **PC** and **Microphone**, continuous PC audio through the switch, silence only on the mic during mute, and A/V sync. Disconnect the mic and save again. The clip should still publish and Shadowless should show a mic notice.

With a migrated explicit exclusion, verify the app is listed before capture, confirmation is remembered across restart, and changing the list prompts again. The named app is heard on PC after confirmation.

## Linux (about 45 minutes)

Your RC9 install and `~/.config/Shadowless` are never written. The runner uses a private home, a *copy* of your 0.3 settings and its own clip folder. It shares only the compositor, PipeWire and the screencast portal, because those are under test.

### Preparation (in Bash, from the root of the worktree containing this sheet)

Quit RC9 from its tray before running this block.

```bash
cd tools/dev/physical-test
STAGE=~/.local/share/dev-artifacts/shadowless/release-staging/0.4.0/linux
PROFILE_HASHES="$(mktemp)" &&
find ~/.config/Shadowless -type f -exec sha256sum -- {} + > "$PROFILE_HASHES" &&
(cd "$STAGE" && sha256sum -c SHA256SUMS.txt) &&                # must print: ...AppImage: OK
TEST_DIR="$(mktemp -d)" &&
TEST_IMAGE="$TEST_DIR/Shadowless-0.4.0-linux-x86_64.AppImage" &&
cp -- "$STAGE/Shadowless-0.4.0-linux-x86_64.AppImage" "$TEST_IMAGE" &&
./session.sh prepare "$TEST_IMAGE" --legacy-config ~/.config/Shadowless/Shadowless.conf --acceptance-040 &&
./session.sh start
```

Have ready:
- a game (fullscreen capable);
- a Discord test call partner;
- a music player;
- the MCHOSE and YU7 devices;
- the microphone.

Choose a screen without private content in the portal dialog.

Where a row says `mark <id>`, run `./session.sh mark <id>`. The marks and clip lists are in `runs/current/evidence/marks.jsonl`; the corresponding PipeWire graph and log tails are in `runs/current/evidence/mark-*/`.

### Steps

| id | Do | Expect | Component if it fails | ☐ |
|---|---|---|---|---|
| L1 | Look at the dashboard before changing anything | Frame rate, replay length and audio choices match your 0.3/RC9 settings | Core migration | |
| L2 **ALWAYS** | Turn Instant Replay on and pick the screen. Play the game, music and browser audio, and speak. Save with the shortcut. `mark save-auto` | Clip plays: moving, not black, sound. Game, Discord, music and browser are heard on PC. Voice is heard on Microphone | Capture (portal/GSR), device audio | |
| L3 — deferred to 0.4.1 | Settings → Audio → **Single track**. Save. `mark mode-single` | 1 audio track containing everything, mic included | Audio modes | |
| L4 — deferred to 0.4.1 | **Dual track**. Save. `mark mode-dual` | 2 tracks: PC, Microphone | Audio modes | |
| L5 — deferred to 0.4.1 | **Groups** (default categories). Save. `mark mode-groups` | Tracks Game, Chat, Music, Microphone, PC, each with its own sound. **PC must carry the browser audio** | Audio modes / engine save-time mix | |
| L6 — deferred to 0.4.1 | Groups: turn **Music** separation off. Save. `mark merge-music` | No Music track; the music is heard **on PC** (not lost, not doubled) | Merge-into-PC | |
| L7 — deferred to 0.4.1 | **Individual tracks**. Save. `mark mode-individual` | PC, one track per app (named), Microphone. PC is not silent when an unnamed sound (for example a system notification) plays: that is the remainder 0416 fixed | Engine per-app stems | |
| L8 — deferred to 0.4.1 | Settings → Audio → Excluded applications: exclude the music player. Save in Groups, then in Dual. `mark exclusion` | The music is on **no** track in either clip. Your migrated exclusion (Shadowless player) is listed | Exclusions (engine 0414/0415) | |
| L9 — deferred to 0.4.1 | Turn **microphone separation** off in Groups, keep the mic unmuted, then **mute** the mic and speak. `mark mic-indep` | Separation off: voice on PC. Muted: voice on no track. The two controls are independent | Mic routing | |
| L10 | Join the Discord call, talk, save. `mark discord "WEBRTC VoiceEngine"` | The other person's voice is on PC | Device audio | |
| L11 | Switch the output from MCHOSE to YU7 during the call, save, then switch back and save. `mark switch-yu7` / `mark switch-mchose` | Both clips keep game, music and Discord, with no gap longer than about 0.5 s | PipeWire route follow | |
| L12 | Unplug the mic, plug it back, speak, save. `mark mic-reconnect` | Voice is back on the mic track. A "microphone lost" notice appeared while it was unplugged | Mic recovery | |
| L13 **ALWAYS** | Turn Instant Replay off and start **Recording** for 10 s, stop, open it | One playable file with the full take and sound | Continuous recording | |
| L14 | Record: say "before", **pause**, say "during" for 5 s, **resume**, say "after", stop | One file: "before" → "after", nothing from the pause | Pause/resume | |
| L15 **ALWAYS** | Turn replay on, start Recording, wait 15 s, save a replay, then stop Recording only | Both files play; Instant Replay stays on afterwards | Simultaneous replay + recording | |
| L16 | In the fullscreen game: **Alt+Z**, **Esc**, Alt+Z, Esc, Alt+Z. `mark altz` | Each press works, focus returns to the game after Esc, and the dashboard ends open | Overlay | |
| L17 | Hover a button with a tooltip, press Esc while it shows, reopen. `mark tooltip` | The tooltip appears and disappears; none is left on screen after reopening | App UI | |
| L18 **ALWAYS** | Open the newest clip in the player: play, seek, change one track's volume. `mark player` | Video and sound follow the seek; the volume affects only that track | Player (libmpv) | |
| L19 | Quick Editor: trim, **Save as new video**. Then export the same clip with the tracks merged. `mark editor` | New playable clip(s); the original still plays | Quick Editor / export | |
| L20 **ALWAYS** | Tray → **Quit**, then run the finish block below | Tray and overlay gone, Alt+Z does nothing. `verify` reports no FAIL. Every profile line says `OK` | Lifecycle / profile safety | |

### Finish and restore

```bash
./session.sh stop && ./session.sh verify          # writes runs/current/REPORT.md
sha256sum -c "$PROFILE_HASHES"                     # every line OK
rm -f -- "$TEST_IMAGE"; rmdir -- "$TEST_DIR"         # then start RC9 as usual
```

I inspect:
- `runs/current/REPORT.md`;
- `runs/current/logs/` (Core, engine, PipeWire per mark);
- the clips' track titles, order and levels (`python3 analyze-audio.py <clip>`), duration, A/V offset and black-frame ratio.
- For clip triage, run `python3 ../clip-report.py path/to/clip.mp4 --expect-titles "PC,Microphone"`.

To abort at any moment, run `./session.sh stop`. It quits gracefully, then kills anything left in the run's own systemd scope and nothing else.

---

## Windows (about 40 minutes on Windows 11, plus 15 on Windows 10)

Copy the whole `release-staging/0.4.0/windows/` folder to the PC. Use a **test Windows account**. In PowerShell, in that folder:

```powershell
Get-FileHash .\Shadowless-0.4.0-Setup-win-x64.exe, .\Shadowless-0.4.0-Portable-win-x64.zip, .\Collect-Diagnostics.ps1 -Algorithm SHA256 | Format-List
Get-Content .\SHA256SUMS.txt          # each hash must match
```

| id | Do | Expect | Component if it fails | ☐ |
|---|---|---|---|---|
| W1 | On a test account **with 0.3.3 installed by its Setup**: set a distinctive fps, replay length and shortcut, enable *Start with Windows*, save one clip, then run the 0.4.0 Setup with 0.3.3 still open | Setup waits for 0.3 or asks you to retry. Afterwards there is one "Shadowless 0.4.0" in Settings → Apps, in the same folder | Installer / legacy upgrade | |
| W2 | Open 0.4.0 | fps, length, clip folder and autostart carried over (shortcut carry-over from 0.3: best effort, not blocking; owner decision 2026-12-13). The old clip plays from its old place | Core migration | |
| W3 | On a PC/VM **without** the VC++ 2015-2022 runtime: run Setup | Setup offers to download it from Microsoft. After accepting, Shadowless starts. Cancel instead: Setup explains, nothing is half-installed | VC++ prerequisite | |
| W4 **ALWAYS** | **Automatic** capture of a screen, Instant Replay on, move a window with sound and the mic for 15 s, save | Clip plays: moving, **not black**, sound. Settings → Capture shows the hardware encoder (NVENC/AMF/QSV) | Capture / encoder | |
| W5 | A borderless and a **fullscreen** game: save a replay in each | Real game motion and sound, no black frames | Game capture | |
| W6 **ALWAYS** | Replay off, **Recording** 10 s, stop; then a recording with pause → resume | Both play; the paused part is omitted | Continuous / pause | |
| W7 **ALWAYS** | Replay on + Recording at the same time, save a replay after 15 s, then stop Recording | Both files play; replay stays on | Simultaneous | |
| W8 — deferred to 0.4.1 | Win11: Settings → Audio, with game, Discord, music and mic playing: save once each in **Single**, **Dual**, **Groups**, **Individual** | 1 track; PC + Mic; PC, Game, Chat, Music, Mic; PC + one per app (the limit is shown) + Mic. Titles match the content, in sync | Audio modes (OBS) | |
| W9 — deferred to 0.4.1 | Win11: exclude the music player; save in Groups and Dual. Also play a clip in Shadowless's own player while saving | The music, and the player's sound, are on **no** track | Exclusions | |
| W10 | Change the default output device during replay, save | PC follows the new default device and the replay saves. A notice appears | Device switching | |
| W11 | Overlay: indicator, save notification and sound on. In the game: open/close the dashboard, toggle replay, save | Overlay shows and hides over the game, focus returns, and input reaches the game | Overlay | |
| W12 | Input overlay / input recording on, record 10 s while typing and clicking | The input overlay shows in the clip as configured | Input overlay | |
| W13 **ALWAYS** | Player: play, seek, track volume. Quick Editor: trim → Save as new video | Plays; the new clip plays; the original stays | Player / editor | |
| W14 | Open Shadowless twice from Start. Sign out and in with autostart on | One dashboard, one tray icon. After sign-in, the tray icon only | Single instance / autostart | |
| W15 **ALWAYS** | Tray → **Quit** | Task Manager shows no Shadowless processes | Shutdown | |
| W16 **ALWAYS** | Run `powershell -ExecutionPolicy Bypass -File .\Collect-Diagnostics.ps1 -Clip "C:\path\to\clip.mp4"` with the actual clip path | A zip appears on the Desktop with no error. Open it: it has no clips and no account name in its files. If any W test failed, run it again with `-Detailed` added: that zip also holds redacted log tails, the allow-listed settings and the audio device names, with your user and computer names replaced | Diagnostics | |
| W17 | Settings → Apps → uninstall 0.4.0 | Entry and shortcuts gone; no autostart. The clips and `%APPDATA%\Shadowless\config.json` remain | Uninstall | |
| W18 | Portable: extract the zip, run `Shadowless.exe`, save one replay, Quit | Works without installing. On a PC without VC++ it explains what to install | Portable / launcher | |
| W19 | **Windows 10 22H2**: W4, W6, D1, W15 | Device audio records PC and Microphone with independent mic mute | Windows 10 device audio | |

Send me:
- the boxes;
- `winver` and the GPU and driver;
- the collector zip;
- for each F, the step id, the exact message and the clip.

I inspect:
- the collector zip: Windows build, per-app capability, encoder, VC++ version, logs and per-clip track titles and loudness;
- the clips (tracks, sync, black frames).

To restore the PC, Quit from the tray, then uninstall from Settings → Apps. Reinstall 0.3.3 if it was your daily build; it reads its preserved `config.json`.
