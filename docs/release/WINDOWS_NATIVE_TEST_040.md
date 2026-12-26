# Shadowless 0.4.0 owner test on Windows

**CI already verified (synthetic, no real capture):** Windows Setup upgraded a simulated 0.3 install in place, checked the installed files, removed old files and shortcuts, and carried over settings, the login entry and the clip folder. The smoke test also checked that the installed app could communicate with its background service, updates were unavailable, a second launch reused the service, Quit stopped all components, a fake capture engine could exchange commands, and uninstall kept the test data.

Use a standard Windows test account and test clips. Use the same final Setup on Windows 11 x64 and Windows 10 22H2 where available. On Windows 10, expect mixed desktop audio as the fallback because per-app audio is unavailable. Write one word, **PASS** or **FAIL**, in each `[______]` box after checking the expected result. Leave unrun steps blank.

## Install and upgrade

1. Get the final `Shadowless-0.4.0-Setup-win-x64.exe` and its `SHA256SUMS.txt`. Open PowerShell in the download folder and run `Get-FileHash .\Shadowless-0.4.0-Setup-win-x64.exe -Algorithm SHA256`. **Expect** The full hash matches the Setup entry. [______]
2. On a clean account, run 0.4.0 Setup and open Shadowless from Start. **Expect** Setup asks for no administrator credentials, the dashboard opens, and Settings → Apps lists one Shadowless 0.4.0 entry. [______]
3. On a second clean account, install the real **0.3.3 desktop Setup** with its desktop shortcut. Use a custom program folder with spaces if offered. Set a distinctive frame rate, replay length and shortcut, enable **Start Shadowless with Windows**, and save one real clip. Note the program folder, desktop shortcut target, settings and clip location. **Expect** Windows lists 0.3.3, its desktop shortcut works and its clip plays. [______]
4. Run the final 0.4.0 Setup over that install with 0.3.3 open. If you can, click **Install** just after starting a long test save. **Expect** Setup lets 0.3 finish and exit before replacing files, or asks you to retry once saving finishes. If asked, retry when idle. Windows then lists a single 0.4.0 entry in the same program folder and the old clip still plays. [______]
5. In the old program folder, check for the files below. **Expect** All listed items are gone, including the `docs` folder if it became empty. [______]

   - `runtime\` (including `runtime\Shadowless.exe`) and `ExportDiagnostics.cmd`
   - Under `docs\`: `AI_DEVELOPMENT.md`, `DEPENDENCY_AUDIT.md`, `FEATURES.md`, `LICENSE`, `LOCAL_DIAGNOSTICS.md`, `README.md`, `THIRD_PARTY_NOTICES.md` and `licenses\`

6. Check the desktop and Start menu. **Expect** The old desktop shortcut is gone or opens 0.4.0, with no link to a removed launcher. Start opens 0.4.0, and an old alternate Shadowless Start group has no stale Shadowless shortcut. [______]

## Settings migration

7. Before changing settings in 0.4.0, compare the frame rate, replay length, shortcut, clip folder and launch-at-login choice with 0.3.3. Open the old clip from the library. **Expect** Those choices carry over and the clip plays from its original location. If this PC already redirects its Windows Videos folder, run this check with the old default clip folder there, including `Videos\Captail` if 0.3.3 used it. [______]
8. Sign out and back in with launch at login enabled. Then disable it, sign out and back in again, and re-enable it for the uninstall test. **Expect** With it on, one tray icon appears and the dashboard stays closed until opened. With it off, Shadowless stays closed. [______]

## Capture and save Instant Replay

9. In 0.4.0, choose a screen and **Automatic** capture. Turn on Instant Replay from the dashboard. Move a window, play sound from two apps, and speak into the mic if available. Wait at least 15 seconds, then save a replay. **Expect** A new clip appears and plays with moving, non-black video and the enabled sound. On Windows 10, both apps are audible in the mixed desktop track. [______]
10. Repeat step 9 with **DXGI**. Stop replay before switching methods. **Expect** The clip plays with moving video and sound, or Shadowless clearly reports that the selected method cannot capture this screen. [______]
11. Repeat step 9 with **Windows Graphics Capture**. If there is a hybrid-GPU laptop, also repeat **Automatic** on the screen connected to the integrated GPU while Shadowless uses the dedicated GPU. **Expect** Explicit capture works or gives a clear error. Automatic saves moving video on the hybrid setup. [______]
12. Select game capture and try a borderless game. **Expect** The replay saves and plays actual game motion and sound. [______]

## Continuous recording

13. Turn off Instant Replay, select screen capture, and start **Recording**. Move a window with sound playing for about 10 seconds. **Expect** The recording indicator is on and Instant Replay stays off. [______]
14. Stop Recording and open the new file from the library. **Expect** It plays the full take with moving video and sound. [______]

## Pause and resume

15. Start another recording. Show “before” on screen, pause, then show “during” for about five seconds. Read the words aloud if the mic is on. **Expect** Shadowless shows the recording is paused. [______]
16. While still paused, change the text to “after.” Resume, read it aloud if the mic is on, then stop and play the file. **Expect** Shadowless leaves pause, and one file goes from “before” to “after,” with the paused sound and footage omitted. [______]

## Recording while Instant Replay runs

17. Turn on Instant Replay from the dashboard. If the save shortcut is set to add only a marker while recording, set it to save a replay clip. Start **Recording** while replay is on. **Expect** Both indicators are on and pause is unavailable. [______]
18. Keep moving or playing for at least 15 seconds and save a replay with your shortcut. **Expect** The new replay plays with motion and sound, and recording stays on. [______]
19. Stop **Recording** only. Open the new recording in the library. **Expect** A separate playable file spans the time you saved the replay, and Instant Replay stays on. [______]
20. Save another replay without turning replay back on. **Expect** A new playable replay appears while recording stays off. [______]

## Overlay

21. Enable the indicator, save notification and save sound. With the borderless game focused, use the displayed shortcuts to open and hide Shadowless and toggle Instant Replay. **Expect** The dashboard opens and closes over the game, focus returns to the game, and the indicator follows replay. [______]
22. With the dashboard closed and replay running, save from the game. **Expect** The save notification appears, the enabled sound plays and the passive overlay lets mouse and keyboard input reach the game. [______]

## Single instance and quit

23. With replay on, close the dashboard and open Shadowless twice from Start. **Expect** The same replay session keeps running, with one dashboard and one tray icon. [______]
24. Wait for saves to finish and choose **Quit** from the tray. **Expect** The tray icon and overlay disappear, and Task Manager shows no Shadowless app, capture or background processes. [______]

## Uninstall keeps clips

25. In Settings → Apps, uninstall the upgraded 0.4.0. **Expect** The app entry and Start shortcut disappear. Shadowless does not start at the next sign-in. [______]
26. Open the original 0.3.3 clip and the 0.4.0 replay and recording files from their folders. **Expect** They remain in place and play. The original settings file, `%APPDATA%\Shadowless\config.json`, is still there. [______]
27. If repeating with a 0.4.0 portable copy, first disable launch at login in Setup's copy and quit it. Start the portable copy, enable launch at login there, quit it, then uninstall Setup's copy. Sign out and back in. **Expect** The portable copy still starts in the tray and its clips still play. [______]

Send the boxes, CI run or build ID, Setup hash, Windows version from `winver`, GPU and driver. For a failure, include the step number, exact message and a test-only clip or screenshot if available.
