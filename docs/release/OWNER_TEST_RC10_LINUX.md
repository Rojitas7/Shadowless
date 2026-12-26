# Shadowless 0.4.0 owner test on Linux

**CI already verified (synthetic, no real capture):** The Windows Setup smoke tested a simulated 0.3 upgrade, installed files and shortcut cleanup, settings and clip-folder migration, app startup and updates being unavailable, a second launch and Quit, fake capture-engine commands, and uninstall keeping test data.

Use the final AppImage for this RC session. The runner uses a separate test home, a copy of your old settings and temporary Hyprland shortcuts. Write one word, **PASS** or **FAIL**, in each `[______]` box after checking the expected result. Leave unrun steps blank.

## 0. Setup and upgrade

1. In the terminal, type `bash`. Set `IMG` to the final AppImage's full path and run the commands below. **Expect** The checksum for that AppImage says `OK` and the terminal prints the path of a separate test copy. [______]

   ```bash
   cd ~/.local/share/duo-worktrees/windows-a270f9/rel040/tools/dev/physical-test
   IMG="<FINAL_LINUX_IMAGE>"
   (cd "${IMG%/*}" && sha256sum -c SHA256SUMS.txt)
   ```

   After the image's checksum matches, make the test copy:

   ```bash
   TEST_IMAGE="$(mktemp -d)/${IMG##*/}"
   cp -- "$IMG" "$TEST_IMAGE" && chmod u+x "$TEST_IMAGE" && printf '%s\n' "$TEST_IMAGE"
   ```

2. Note your old frame rate, replay length and audio choices, then quit RC9 from the tray. Start the test copy using the commands below. Have a game, Discord test call, browser audio, Spotify, a microphone and two audio outputs ready. **Expect** The final dashboard opens, and the installed RC9 stays closed. [______]

   ```bash
   PROFILE_HASHES="$(mktemp)"
   sha256sum ~/.config/Shadowless/* > "$PROFILE_HASHES"
   ./session.sh prepare "$TEST_IMAGE" --legacy-config ~/.config/Shadowless/Shadowless.conf && ./session.sh start
   ```

3. Compare those settings in the test dashboard before changing them. **Expect** The frame rate, replay length and app audio choices carry over from the copied settings. New clips use the test folder. [______]

## 1. Audio and Instant Replay saves

Use the test session's Save Replay shortcut. Allow 20–30 seconds between saves so each sound change is easy to hear. Open the numbered clips as needed to check the expected results. Use the short `./session.sh mark` commands to label the report.

4. Enable Instant Replay from the dashboard and choose a screen with test content in the desktop's sharing dialog. Run `./session.sh mark replay-on`. **Expect** Replay shows as on and screen sharing asks for no administrator password. [______]
5. Play the game, Spotify and browser audio, then speak into the mic. Save and run `./session.sh mark save-1`. **Expect** Clip 1 has moving, non-black video, separate named tracks for the apps and mic, and a **PC (other)** track that does not duplicate the app sounds. [______]
6. Join the Discord test call. Run `./session.sh mark app-join "WEBRTC VoiceEngine"`, talk with the other person, save and run `./session.sh mark save-2`. **Expect** Clip 2 has a separate Discord voice track and the other person's voice is heard once. [______]
7. Move Spotify or the default output to the second device. Keep the call going. Run `./session.sh mark switch-output`, save and run `./session.sh mark save-3`. **Expect** Clip 3 still has the game, music and call on their respective tracks. [______]
8. Reconnect or power-cycle the main audio output. Run `./session.sh mark output-reconnect`. When sound returns, save and run `./session.sh mark save-4`. **Expect** Clip 4 includes sound again after the output reconnects, with no app track lost. [______]
9. Unplug and reconnect the mic while replay runs. Run `./session.sh mark mic-reconnect`, speak, save and run `./session.sh mark save-5`. **Expect** Clip 5 includes your voice again on the mic track. [______]
10. Mute the mic in Shadowless, run `./session.sh mark mic-mute` and speak. After a short wait, unmute, run `./session.sh mark mic-unmute`, speak again and save. **Expect** The mic track contains your speech after unmute and silence during mute. [______]
11. Leave the call, close the browser tab and quit Spotify. Run `./session.sh mark app-leave "WEBRTC VoiceEngine"`. **Expect** The remaining game audio keeps working. [______]

## 2. Continuous recording

12. Turn off Instant Replay and start **Recording**. Play the game with sound for about 10 seconds. **Expect** Recording shows as on and Instant Replay stays off. [______]
13. Stop Recording and open the new file. **Expect** The library shows a playable recording with the full take, game motion and sound. [______]

## 3. Pause and resume

14. Start another recording. Show and say “before,” pause, then show and say “during” for about five seconds. **Expect** The recording shows as paused. [______]
15. While still paused, change the text to “after.” Resume, say “after,” then stop and play the file. **Expect** Shadowless leaves pause, and one file goes from “before” to “after,” with the paused sound and footage omitted. [______]

## 4. Recording while Instant Replay runs

16. Enable Instant Replay from the dashboard. If the save shortcut is set to add only a marker while recording, set it to save a replay clip. Start **Recording** while replay is on. **Expect** Both indicators are on and pause is unavailable. [______]
17. Keep playing for at least 15 seconds, then save a replay with the shortcut. **Expect** The replay appears and plays while recording continues. [______]
18. Stop **Recording** only. Play the new recording. **Expect** A separate playable file spans the time you saved the replay, and Instant Replay stays on. [______]
19. Save one more replay without turning replay back on. **Expect** Another playable replay appears while recording stays off. [______]

## 5. Overlay and UI

20. In a fullscreen game, press **Alt+Z**, then **Esc**. Run `./session.sh mark altz-open` after opening and `./session.sh mark altz-close` after closing. **Expect** The dashboard opens over the game and Esc returns focus to the game. [______]
21. Press **Alt+Z, Esc, Alt+Z** and run `./session.sh mark altz-esc-cycle`. **Expect** Every press works and the dashboard ends open. [______]
22. Hover over a button with a tooltip, then move away. Hover again, close the dashboard with Esc while the tooltip shows, then reopen with Alt+Z. Run `./session.sh mark tooltip`. **Expect** The tooltip appears after a short delay, disappears when you move away and is gone after reopening. [______]
23. Enable the indicator, save notification and sound. Close the dashboard and save from the game. **Expect** The indicator shows replay is on, the notification and sound fire, and game controls still work. [______]
24. Open the newest clip in the player. Play, seek and adjust the volume of one audio track. Run `./session.sh mark player`. **Expect** Video and sound play at the new position, with the volume change limited to that track. [______]
25. In Quick Editor, make a short cut and choose **Save as new video**. Run `./session.sh mark editor-export`. **Expect** The cut appears as a new playable clip and the original still plays. [______]

## 6. Single instance and quit

26. With replay on, close and reopen the dashboard and try `./session.sh start` again from the same terminal. **Expect** The runner keeps one test session and one tray icon, and the original replay stays on. [______]
27. Wait for saves to finish and choose **Quit** from the tray. **Expect** The tray icon and overlay disappear, and the test shortcuts no longer open the dashboard. [______]
28. Finish the session and check the report. **Expect** The runner finishes and `runs/current/REPORT.md` has no failing checks. [______]

   ```bash
   ./session.sh stop
   ./session.sh verify
   ```

## 7. Uninstall keeps clips

29. In Files, move just the temporary AppImage printed in step 1 to the Trash. Play a replay and a recording from `runs/current/home/Videos`. **Expect** The temporary AppImage is gone and both clips still play from the test folder. [______]
30. Run `sha256sum -c "$PROFILE_HASHES"`, then start the installed RC9 as usual. **Expect** Every listed settings file says `OK`, and RC9 opens with the old clips still in its library. [______]

Send the boxes, the AppImage name and hash, `runs/current/REPORT.md`, `runs/current/logs/` and any test clip that sounds or looks wrong.
