# Owner physical tests for RC9 (Wayland / Hyprland)

## Quick card

```bash
cd ~/.local/share/duo-worktrees/windows-a270f9/unified/tools/dev/physical-test
IMG=~/.local/share/dev-artifacts/shadowless/rc9-candidate-342faba/Shadowless-0.4.0-linux-x86_64.AppImage
(cd "${IMG%/*}" && sha256sum -c SHA256SUMS.txt)          # must print OK
```
Quit Shadowless 0.3 and RC8 first.

**A · capture (~30 min).**
1. `./session.sh prepare "$IMG" --legacy-config ~/.config/Shadowless/Shadowless.conf && ./session.sh start`
2. `./session.sh req set audio_routing dynamic && ./session.sh req set system_audio on && ./session.sh req set mic on && ./session.sh req set mic_mute off`
3. Run the table in "Session A" below: each action, then its `mark`.
4. `./session.sh stop && ./session.sh verify`, then add your notes to the MANUAL rows of `REPORT.md`.

**B0 · once, before B: remove the old 0.3.8 test grant** (found 2026-12-11: rule from Nov 17, live ACLs on 4 input
nodes; B refuses to start while it exists). One admin prompt. It does what the helper's revoke does: rule out,
reload udev, drop your ACL entries.
```bash
cp /etc/udev/rules.d/71-shadowless-input-access.rules ~/.local/share/dev-artifacts/shadowless/old-0.3.8-input-rule.rules
pkexec sh -c 'rm -f /etc/udev/rules.d/71-shadowless-input-access.rules && udevadm control --reload-rules && udevadm trigger --action=change --subsystem-match=input && udevadm settle --timeout=5 && for n in /dev/input/event*; do getfacl -n --omit-header "$n" 2>/dev/null | grep -q "^user:'"$(id -u)"':" && setfacl -x u:'"$(id -u)"' "$n"; done; true'
getfacl -n --omit-header --absolute-names /dev/input/event* | grep -c "^user:[0-9]"   # must print 0
```

**B · input permission (~5 min, admin password twice).**
1. `./session.sh prepare "$IMG" && ./session.sh start --input-only && ./session.sh req interactive on`
2. Settings → Input → Grant access, then `./session.sh mark input-grant`. Revoke access, then `./session.sh mark input-revoke`.
3. `./session.sh stop && ./session.sh verify`

Each run's evidence (including the clips) stays in `runs/<stamp>/`, which git ignores. Delete it with `rm -rf runs/<stamp>`.

Two sessions, each started only by you, at your desk. Nothing is recorded and no system permission is changed until you
run `start` for that session. Run every command from `tools/dev/physical-test` in a terminal **on the desktop under
test** (your real `XDG_RUNTIME_DIR`, Wayland and D-Bus session).

**Before either session:** quit Shadowless 0.3, RC8 and any earlier test run, and keep them closed. You need
`python3` ≥ 3.9, `ffmpeg`, `ffprobe`, `pw-dump` and `getfacl`, plus a microphone for session A. The runner refuses to
start if any Shadowless socket answers.

**What the runner isolates and what it does not**
- Private per run (`runs/<stamp>/`, mode 0700): HOME, XDG config/state/cache/data, TMPDIR, logs, evidence, the
  recordings folder (`runs/<stamp>/home/Videos/Shadowless`) and a copy of the AppImage. Your real Shadowless config,
  clips and 0.3 profile are never read or written. A `--legacy-config` file is *copied* into the run.
- Shared with your desktop, by design, because these are what is being tested: the compositor (Core adds its
  Alt+Z/save/capture binds to the live Hyprland while it runs and removes them at quit), PipeWire, the screencast
  portal, and the runtime socket path `$XDG_RUNTIME_DIR/Shadowless/core.sock`. The portal backend may keep its own
  "remember this screen" record, outside the run.
- Every process of the run (the AppImage runtime, Core, app, overlay, engine and any host tool such as ffmpeg) runs in
  one transient systemd user scope, `shadowless-physical-<stamp>.scope`. `stop` quits gracefully first; whatever is still
  in that scope afterwards is killed by cgroup, which never touches your other processes. A failed or interrupted
  `start` (including Ctrl-C) rolls back the same way.
- Bounds: every Core request has a timeout; the evidence sampler stops by itself after 4 hours or 64 MiB of samples.
- Evidence stays local in the run folder and contains: process lists, the PipeWire graph, logs, the clips you
  recorded, and the copied 0.3 config (if given). Delete a run with `rm -rf runs/<stamp>` when you are done.

## Session A · real capture · about 30 minutes

Authorize recording of the screen you select and of the microphone. Choose a screen with no private content.

```bash
./session.sh prepare /absolute/path/to/Shadowless-0.4.0-linux-x86_64.AppImage [--legacy-config ~/.config/Shadowless/Shadowless.conf]
./session.sh start
./session.sh req set audio_routing dynamic && ./session.sh req set system_audio on && ./session.sh req set mic on && ./session.sh req set mic_mute off
```

With `--legacy-config`, the 0.3 file is copied and migrated, and the recordings folder is forced inside the run. If
migration starts Instant Replay, turn it off before changing the audio settings. Do not change the recordings folder
in Settings during the session; `verify` reports it if you do.

| Do this, in order | Then run |
|---|---|
| Turn on Instant Replay. In the portal picker select the screen and wait for the indicator. | `./session.sh mark replay-on` |
| Mute the mic in Shadowless for about 30 s, then unmute and speak. Mark each state once Shadowless shows it. | `./session.sh mark mic-mute` then `./session.sh mark mic-unmute` |
| Start audio in a browser or game and wait a few seconds. Use the app's audio name. | `./session.sh mark app-join "Firefox"` |
| Press **Save Replay** three times quickly while it plays; mark each press and watch the indicator and toasts. | `./session.sh mark save-1`, `save-2`, `save-3` |
| After the saves finish, close the playback tab or app. | `./session.sh mark app-leave "Firefox"` |
| Alt+Z over a fullscreen app: check focus and the overlay; Alt+Z again and check that focus returns. | `./session.sh mark altz-open` then `./session.sh mark altz-close` |
| Open a replay in the player: playback, seek, volume, audio groups. | `./session.sh mark player` |
| In Quick Editor, make a short cut and choose **Save as new video**; wait for the new clip. | `./session.sh mark editor-export` |

```bash
./session.sh stop
./session.sh verify      # prints REPORT.md: PASS/FAIL rows plus MANUAL rows for your visual notes
```

Automated checks: capture, three saves, audio tracks and titles, mic mute/unmute, app join and leave, overlay state,
P1–P6 log evidence, migration (if `--legacy-config`), cleanup of processes, sockets, mounts and the scope, desktop
shell PID unchanged (DMS stability), PipeWire nodes and links back to baseline. Your input is needed only for the
MANUAL rows: picture, sound, focus and player feel.

## Session B · input-overlay permission · about 5 minutes

Separate authorization: this changes a **system** file and needs your admin password twice (grant, revoke). Start
from a desktop with no existing Shadowless input grant, using a fresh run without a legacy config. Session B never
records: the runner fails it if the recorder ever starts.

```bash
./session.sh prepare /absolute/path/to/Shadowless-0.4.0-linux-x86_64.AppImage
./session.sh start --input-only
./session.sh req interactive on
```

In **Settings → Input**, select the keyboard/mouse as prompted, click **Grant access** and finish the system dialog,
then `./session.sh mark input-grant`. Click **Revoke access**, finish the dialog, then `./session.sh mark input-revoke`.
Finish with `./session.sh stop` and `./session.sh verify`.

**Exactly what happens.** The app runs `pkexec` (polkit's generic "run as administrator" action, password every
time; Shadowless installs no polkit policy). As root, a temporary directory `/run/shadowless-input.XXXXXXXX` receives
the helper bytes from the AppImage, checked against the SHA-256 passed in pkexec's argv, runs the helper, and is
deleted on exit.

- **Grant** writes `/etc/udev/rules.d/71-shadowless-input-access.rules` (owner root). It has one line per selected
  device: `SUBSYSTEM=="input", KERNEL=="event*", ATTRS{id/vendor}==…, ATTRS{id/product}==…, ENV{ID_INPUT_…}=="1",
  TAG+="uaccess"`. It then runs `udevadm control --reload-rules` and `udevadm trigger --action=change
  --subsystem-match=input`. logind then gives the user of the active seat a read ACL on those `/dev/input/event*`
  nodes. The input overlay can read only those devices, only while you are logged in at the seat. No group
  membership, setuid or service is added.
- **Revoke** records your UID in the rule file, renames it to `….rules.pending`, reloads udev, waits for `udevadm
  settle`, removes your ACL entry (`setfacl -x u:<uid>`) from the matching nodes that no other rule still tags, then
  deletes the `.pending` file. If anything fails midway, the `.pending` file stays, and the next revoke finishes the job
  idempotently.

**Persistent changes.**
- While granted, the rule file survives reboots, and the ACL is re-applied at each login.
- After a successful revoke, nothing of the grant remains: no rule, no `.pending` file, no ACL entry. Live ACLs would
  reset at reboot anyway.
- One permanent leftover by design: an empty lock file, `/etc/udev/rules.d/.shadowless-input-lock` (root, 0600).
  udev ignores it because it is not a `*.rules` file. It is also what the existing 0.3.8 input access leaves behind.
  Remove it with `sudo rm /etc/udev/rules.d/.shadowless-input-lock` if you want no trace.
- If the helper had to create `/etc/udev/rules.d` (it exists on Arch/CachyOS), that directory also stays.

**Verified by `verify`.** The rule is absent before the test and present after the grant. After the revoke, the rule
is absent and Core holds no `/dev/input` descriptors. At stop: no rule, no `.pending` file, and the named-user ACL
entries on `/dev/input/event*` are identical to the baseline taken before `start`. The recorder never ran.

## Review residuals (Codex review of this runner, accepted with reasons)

- **Requests reconnect after the Core identity check.** Another production 0.4 instance would have to appear on the
  same socket between two calls. No other 0.4 install exists on the test desktop, `start` refuses if anything
  answers, and every request re-checks the peer.
- **The recordings folder is validated at start and stop, not at every write.** The run seeds it inside the run
  folder; changing it is a deliberate owner action, and `verify` reports it.
- **Evidence and lock files are opened without descriptor pinning.** The run folder is private (0700) and owned by
  you. The only actor who could plant a link there is your own account, which already has full access (B8
  disposition C1).
