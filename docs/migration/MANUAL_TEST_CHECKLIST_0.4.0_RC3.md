# Manual checklist 0.4.0 RC3 (private bundle, mock backend unless --gsr)
Start: ./shadowless-dev.sh up ; ./shadowless-dev.sh ui ; Alt+Z toggles the overlay.
1. Dashboard: backdrop ~80 % dark over your game; Recent replays = newest first across all game folders; hover or Tab-focus a card shows Open / Show in folder / Trash without layout shift.
2. Recording tile menu: idle (Start enabled, Pause disabled), recording (Stop, Pause), paused (Stop, Resume). Instant Replay menu: enable/disable/save by real state. No global Save clip button; the save hotkey still works.
3. System / Microphone volume popups: one at a time, mute, slider, Escape closes the popup only.
4. Library: All clips / Games / Date; search a game name; sort Oldest/Name/Size; open a game and Back; open a clip and return: view, filter and scroll are kept.
5. Open a clip: compact panel over the dimmed game; Space, arrows, E (Quick Edit). Quick Edit: MOVING video visible; play/pause, seek; Show/Hide audio tracks; Audio popover (export gain).
6. Escape (SUPERSEDED RC3 contract, see Stage B below): popup/dialog -> full screen -> unsaved-edit confirmation -> Dashboard -> hide only on the Dashboard. Alt+Z / the X button only toggle visibility and bring every view back as it was (editor paused at the same playhead, zoom, trim, unsaved edits; Settings staged values; Library filters).
7. Settings: sidebar categories; Storage > Browse: the overlay hides, the dialog opens, Cancel leaves the path; choosing a folder (try spaces and accents) shows "Unsaved changes"; Done applies, Cancel discards. Open folder opens it. Existing clips are not moved.
8. Organize games into folders: record with a game focused and with Desktop focused; check the folders.
Report: anything black, clipped panels on your resolution, Escape/Alt+Z mismatches, portal picker behaviour (unchanged from RC2).

## Stage A.1 / B additions (navigation, tray, quit)
- Escape from every secondary view goes to the Dashboard directly; on the Dashboard it hides the overlay. Hold Escape: never walks several levels.
- Dirty editor (trim/mute/gain/master/limiter/mode changed): Escape, Back, clip switch, tray Settings and Quit ask "Discard changes?" (Keep editing is the default). Playback/seek/zoom/panels never make it dirty; reverting the edit clears it.
- Staged Settings: Escape to Dashboard asks before discarding; Alt+Z keeps them.
- Alt+Z / X ("Hide") from Settings, Library, Player, Editor: back where you were, paused, nothing discarded.
- Player: controls hide after ~3 s of playback, return on mouse move, stay while paused/dragging; F toggles full screen, Escape leaves it.
- Tray: icon with Open overlay / Open clips folder / Settings / Quit Shadowless on a StatusNotifier host (DMS etc.); no host = app still runs. Windows notification area: NOT runtime-tested (compile only).
- Quit Shadowless: idle quits; recording asks (Stop recording and quit / Keep recording); export asks (Cancel export and quit / Quit when finished / Keep running); Replace only offers Quit when finished; pending quit shows a banner with Cancel quit.
- Real physical (UNVERIFIED so far): Quit while a REAL recording runs (GSR finalises, file playable, no chapter loss); Quit right after saving an Instant Replay (clip appears with correct name/markers); tray on real DMS and KDE hosts (Open/Folder/Settings/Quit, icon after host restart); Windows tray (icon, left/right click, Quit, no ghost icon after exit); Quit when finished with a long real export, then relaunch: output playable, original untouched.
- Discard wording: markers are saved immediately; the dialog says so.
