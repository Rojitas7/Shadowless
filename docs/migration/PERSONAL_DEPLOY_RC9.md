# Personal RC9 deployment (owner's PC only) and rollback

Not a public release. Run this only after sessions A, B0 and B pass with `verify` showing no FAIL rows, on the exact
candidate `rc9-candidate-6fec74b` (sha256 `f889b7fc…8706`; supersedes e89ef25, dc06759, 0cafc9f and earlier). Installed 2026-12-11; since 6fec74b login is the XDG entry only and the Shadowless block was removed from hyprland.lua by hand (backup `$BK/hypr/hyprland.lua.with-0.4-block`). Updates stay off: the build has no `public-updates`
feature ("In-app updates are off in this build"). Capture stays portal-only: the AppImage has no KMS helper.

## What exists today (2026-12-11, read-only check)
- Legacy file `~/.local/bin/Shadowless-0.3.3-linux-x86_64.AppImage` actually contains **0.3.7**: the 0.3 in-app
  updater installed the public `linux-v0.3.7` asset (sha256 `505f813f…dd87`, identical to GitHub) at 15:08:48.
- Legacy config `~/.config/Shadowless/Shadowless.conf`, clips `~/Videos/Shadowless` (56 entries, 26 GB).
- Legacy autostart `~/.config/autostart/io.github.zefth051.Shadowless.desktop` (`--background`) and app entries
  `~/.local/share/applications/io.github.zefth051.{Shadowless,shadowless}.desktop`.
- Backup of all of the above (no clips): `~/.local/share/shadowless-backups/legacy-0.3.7-20261211/` + `SHA256SUMS`.

## Why the legacy entries must be retired by hand
0.4 uses the same app ID, config dir (`~/.config/Shadowless/`, adds `core-settings`) and entry names. Its launcher
rewrites only entries it generated (`launcher.rs` `ensure_desktop_identity`, `refresh_autostart`): a legacy entry
whose AppImage still exists is left alone, so 0.3.7 would keep autostarting and fight 0.4 for the socket/shortcuts
(known issue L3). Migration never modifies `Shadowless.conf` and never moves clips.

## Deploy
```bash
IMG=~/.local/share/dev-artifacts/shadowless/rc9-candidate-6fec74b/Shadowless-0.4.0-linux-x86_64.AppImage
BK=~/.local/share/shadowless-backups/legacy-0.3.7-20261211
(cd "${IMG%/*}" && sha256sum -c SHA256SUMS.txt)                     # OK
(cd "$BK" && sha256sum -c SHA256SUMS --quiet) && echo backup-ok       # nothing printed but backup-ok
pgrep -af 'Shadowless-0\.3|shadowless-core|usr/bin/shadowless' || echo none-running   # quit legacy first (tray → Quit)
mkdir -p "$BK/hypr" "$BK/icons"
cp -a ~/.config/hypr/hyprland.lua "$BK/hypr/hyprland.lua.before-0.4"             # block is replaced in place later
mv ~/.local/bin/Shadowless-0.3.3-linux-x86_64.AppImage "$BK/retired-legacy.AppImage"   # copy already in backup
mv ~/.local/share/applications/io.github.zefth051.shadowless.desktop \
   ~/.local/share/applications/io.github.zefth051.Shadowless.desktop \
   ~/.local/share/applications/io.github.zefth051.ShadowlessDev.desktop "$BK/"    # legacy + dev-bundle entries
mv ~/.config/autostart/io.github.zefth051.Shadowless.desktop "$BK/retired-autostart.desktop"
mv ~/.local/share/icons/hicolor/256x256/apps/shadowless-0.2.4-linux-x86_64.png \
   ~/.local/share/icons/hicolor/256x256/apps/shadowless-0.3.3-linux-x86_64.png "$BK/icons/"   # only legacy entries used them
install -m 0755 "$IMG" ~/.local/bin/Shadowless-0.4.0-linux-x86_64.AppImage
cat > ~/.local/share/applications/io.github.zefth051.shadowless.desktop <<'ENTRY'
[Desktop Entry]
Type=Application
Name=Shadowless
Comment=Capture and replay overlay
Exec="/home/zefth/.local/bin/Shadowless-0.4.0-linux-x86_64.AppImage" --show
Icon=/home/zefth/.local/share/icons/io.github.zefth051.Shadowless.png
Terminal=false
Categories=AudioVideo;Recorder;
ENTRY
~/.local/bin/Shadowless-0.4.0-linux-x86_64.AppImage --show                         # first start migrates 0.3
```
The visible launcher entry above is the only hand-written file: 0.4's own identity entry
(`io.github.zefth051.Shadowless.desktop`, written by the launcher) is `NoDisplay`, so without it Shadowless would vanish
from the app launcher. Both point only at `~/.local/bin` and `~/.local/share/icons` (persistent; no worktree, no
AppImage mount, no temp dir). 0.4 keeps the existing icon file and only writes it when missing.

Then in Settings: check the clips folder is `~/Videos/Shadowless`, turn "Start at login" on, confirm "In-app updates
are off". In Hyprland, "Start at login" rewrites only the marked `-- BEGIN/END SHADOWLESS AUTOSTART` block of
`hyprland.lua` to the 0.4 path (same markers: replaced, never duplicated; the rest of the file is untouched) and
writes the XDG entry with `NotShowIn=Hyprland;`, which systemd's XDG autostart skips in Hyprland: exactly one
mechanism runs in Hyprland (the block), and the XDG entry only matters if you log into another desktop.

## Checks after deploy
- `ls ~/.config/Shadowless/` → `Shadowless.conf` (unchanged hash, compare with `$BK/SHA256SUMS`),
  `core-settings`, `legacy-0.3-migration.json`.
- Library shows the existing clips; save one replay; it lands in `~/Videos/Shadowless`.
- `grep -E 'Exec|NotShowIn' ~/.config/autostart/io.github.zefth051.Shadowless.desktop` → 0.4.0 path and
  `NotShowIn=Hyprland;`; `grep -A1 'BEGIN SHADOWLESS' ~/.config/hypr/hyprland.lua`
  → one block, 0.4.0 path; `diff <(grep -v SHADOWLESS -A0 "$BK/hypr/hyprland.lua.before-0.4") <(grep -v SHADOWLESS -A0 ~/.config/hypr/hyprland.lua)`
  shows only the block line.
- `grep -rl -e 0.3.3-linux -e duo-worktrees -e shadowless-dev ~/.config/autostart ~/.local/share/applications ~/.config/hypr 2>/dev/null` → nothing.
- The launcher shows Shadowless with its icon.
- Log out and in: exactly one Core (`pgrep -c shadowless-core` = 1), no legacy process.

## Rollback (any time, no data loss)
```bash
~/.local/bin/Shadowless-0.4.0-linux-x86_64.AppImage --quit
rm -f ~/.config/autostart/io.github.zefth051.Shadowless.desktop ~/.local/share/applications/io.github.zefth051.Shadowless.desktop \
      ~/.local/share/applications/io.github.zefth051.shadowless.desktop
cp -a "$BK/retired-legacy.AppImage" ~/.local/bin/Shadowless-0.3.3-linux-x86_64.AppImage
cp -a "$BK/applications/io.github.zefth051.Shadowless.desktop" "$BK/applications/io.github.zefth051.shadowless.desktop" ~/.local/share/applications/
cp -a "$BK/autostart/io.github.zefth051.Shadowless.desktop" ~/.config/autostart/
cp -a "$BK/icons/"*.png ~/.local/share/icons/hicolor/256x256/apps/
cp -a "$BK/hypr/hyprland.lua.before-0.4" ~/.config/hypr/hyprland.lua   # only if you did not edit hyprland.lua since
```
`Shadowless.conf` was never changed, so 0.3.7 starts with its own settings; clips were never moved. The 0.4 files
(`core-settings`, `legacy-0.3-migration.json`) can stay; 0.3 ignores them. Keep the 0.4 AppImage for a retry.
Note: 0.3.7's in-app updater is on; don't accept an update while rolled back.

## Not covered by this
Personal use is not 0.4.0 release approval. Before a public release: gap 10 licence notices, redistribution check,
public-updates prerequisites (U1–U5), real-world gaming sessions without regressions.
