#!/usr/bin/env bash
# upgrade-from-0.3: what an existing Linux 0.3 user gets when the 0.3 updater writes the 0.4 AppImage over the 0.3
# file (same path, same name). Isolated: private agent-gui sway, a fresh fake HOME, no real session/HOME/audio/input.
#
#   tools/dev/rc-verify/upgrade-from-0.3.sh APPIMAGE OUT_DIR
#
# Seeds the profile the way 0.3 left it: Shadowless.conf (repo fixture), the 0.3 XDG autostart entry, the hidden
# 0.3 launcher entry (--toggle) and the 0.3 Hyprland autostart block. Then starts the AppImage from the 0.3 path twice
# at once (the XDG entry and the Hyprland block both fire at login), and checks: one instance, migration, the 0.3
# file and hyprland.lua untouched, the login entry still a valid 0.4 login entry for the same path, --toggle from the
# 0.3 launcher works, --quit cleans up.
set -u
APP=$(realpath "${1:?APPIMAGE}"); OUT=${2:?OUT_DIR}
[[ -e $OUT ]] && { echo "refusing existing $OUT" >&2; exit 2; }
mkdir -p "$OUT"; OUT=$(realpath "$OUT")
REPO=$(cd "$(dirname "$0")/../../.." && pwd)
fails=0
pass() { echo "PASS $*" | tee -a "$OUT/RESULTS.txt"; }
fail() { echo "FAIL $*" | tee -a "$OUT/RESULTS.txt"; fails=$((fails+1)); }

agent-gui status 2>/dev/null | grep -q running || agent-gui start >/dev/null
SESSION=$(agent-gui status | sed -n 's/^session=\([a-z0-9]*\).*/\1/p'); XR=/run/user/$UID/agent-gui/$SESSION/xdg
[[ -d $XR ]] || { fail "agent-gui private runtime $XR"; exit 1; }

P=$OUT/home; mkdir -p "$P/.local/bin" "$P/.config/Shadowless" "$P/.config/autostart" "$P/.config/hypr" \
  "$P/.local/share/applications" "$P/Clips"
OLD=$P/.local/bin/Shadowless-0.3.3-linux-x86_64.AppImage
cp -- "$APP" "$OLD"; chmod 755 "$OLD"          # what the 0.3 updater does: same path, new bytes
sed "s|@CLIPS@|$P/Clips|" "$REPO/crates/core/src/legacy_migration_fixture.conf" >"$P/.config/Shadowless/Shadowless.conf"
cat >"$P/.config/autostart/io.github.zefth051.Shadowless.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Shadowless
Exec="$OLD" --background
Icon=io.github.zefth051.Shadowless
Terminal=false
EOF
cat >"$P/.local/share/applications/io.github.zefth051.Shadowless.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Shadowless
Exec="$OLD" --toggle
Terminal=false
NoDisplay=true
EOF
cat >"$P/.config/hypr/hyprland.lua" <<EOF
-- user config
-- BEGIN SHADOWLESS AUTOSTART
hl.on("hyprland.start", function() hl.exec_cmd("exec '$OLD' --background") end)
-- END SHADOWLESS AUTOSTART
EOF
conf_before=$(sha256sum <"$P/.config/Shadowless/Shadowless.conf"); hypr_before=$(sha256sum <"$P/.config/hypr/hyprland.lua")
ENV="HOME=$P XDG_CONFIG_HOME=$P/.config XDG_STATE_HOME=$P/.local/state XDG_DATA_HOME=$P/.local/share XDG_CACHE_HOME=$P/.cache"
# Only processes whose HOME is this fake profile count (the owner's own instance is never matched or touched).
procs() { for d in /proc/[0-9]*; do c=$(cat "$d/comm" 2>/dev/null) || continue; [[ $c == shadowless-* ]] || continue
  tr '\0' '\n' <"$d/environ" 2>/dev/null | grep -qx "HOME=$P" && echo "$c"; done | sort | uniq -c; }

# Login: XDG entry and Hyprland block fire together.
agent-gui run -n upg -t 200 -- sh -c "env $ENV '$OLD' --background & env $ENV '$OLD' --background & sleep 190" >/dev/null 2>&1
for _ in $(seq 40); do [[ -f $P/.config/Shadowless/legacy-0.3-migration.json ]] && break; sleep 0.5; done
sleep 4
n_core=$(procs | awk '$2=="shadowless-core"{print $1}'); n_app=$(procs | awk '$2=="shadowless-app"{print $1}')
n_ovl=$(procs | awk '$2=="shadowless-over"{print $1}')
procs >>"$OUT/detail.log"
[[ ${n_core:-0} == 1 ]] && pass "double login launch: exactly one Core" || fail "double login launch: exactly one Core (got ${n_core:-0})"
[[ ${n_app:-0} -le 1 && ${n_ovl:-0} == 1 ]] && pass "double login launch: one overlay, at most one app" || fail "double login launch: app=${n_app:-0} overlay=${n_ovl:-0}"
[[ -f $P/.config/Shadowless/legacy-0.3-migration.json ]] && pass "migration record written" || fail "migration record written"
[[ -s $P/.config/Shadowless/core-settings ]] && pass "0.4 settings written" || fail "0.4 settings written"
[[ $(sha256sum <"$P/.config/Shadowless/Shadowless.conf") == "$conf_before" ]] && pass "0.3 Shadowless.conf unchanged (rollback to 0.3 possible)" || fail "0.3 Shadowless.conf unchanged"
[[ $(sha256sum <"$P/.config/hypr/hyprland.lua") == "$hypr_before" ]] && pass "hyprland.lua untouched" || fail "hyprland.lua untouched"
entry=$P/.config/autostart/io.github.zefth051.Shadowless.desktop
cp -- "$entry" "$OUT/login-entry-after.desktop" 2>/dev/null
grep -qF "$OLD" "$entry" 2>/dev/null && grep -q -- '--background' "$entry" && ! grep -q '^Hidden=true' "$entry" \
  && pass "login entry still starts the same AppImage path" || fail "login entry still starts the same AppImage path"

# The 0.3 hidden launcher entry (Alt+Z binds of 0.3 ran it): --toggle reaches the running instance.
env $ENV XDG_RUNTIME_DIR="$XR" WAYLAND_DISPLAY=$(ls "$XR" | grep -m1 '^wayland-[0-9]*$') "$OLD" --toggle >>"$OUT/detail.log" 2>&1
rc=$?; sleep 3
n_core2=$(procs | awk '$2=="shadowless-core"{print $1}')
[[ $rc == 0 && ${n_core2:-0} == 1 ]] && pass "0.3 launcher --toggle accepted by the running instance" || fail "0.3 launcher --toggle (rc=$rc, cores=${n_core2:-0})"

env $ENV XDG_RUNTIME_DIR="$XR" "$OLD" --quit >>"$OUT/detail.log" 2>&1
for _ in $(seq 20); do [[ -z $(procs) ]] && break; sleep 0.5; done
[[ -z $(procs) ]] && pass "--quit leaves no process" || { fail "--quit leaves no process"; procs >>"$OUT/detail.log"; }
agent-gui close upg >/dev/null 2>&1
echo "fails=$fails"; exit $(( fails > 0 ))
