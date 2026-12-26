#!/bin/bash
# Real-input UI session in a PRIVATE headless sway (own XDG_RUNTIME_DIR; never touches the real session).
# usage: ui-session.sh <work-dir> <debug-page> <script-file>
# exit: 0 ok | 1 an input command failed | 2 bad args | 3 work dir busy | 4 private sway did not start
#  work-dir needs: sway.conf, clips/ (synthetic only), sock/ ; outputs <name>.png there.
#  script lines:  sh SHELL-CMD | shot NAME | vin ARGS... (vinput cmds, --size $VIN_SIZE, default 1100x700, must equal the output size in sway.conf) | key WTYPE-ARGS | wait SECONDS | log
set -u
W=$(cd "$1" && pwd) || exit 2; PAGE=$2; SCRIPT=$(realpath "$3") || exit 2
# Never inherit the caller's compositor connection: every client below must talk to the private sway only.
unset WAYLAND_SOCKET WAYLAND_DISPLAY SWAYSOCK DISPLAY
# One session per work dir: the socket/runtime dir would otherwise be shared and unlinked by the other run.
exec 9>"$W/.session.lock"; flock -n 9 || { echo "ui-session: $W is already in use" >&2; exit 3; }
SWP= CP= AP=
cleanup() { kill $AP $CP $SWP 2>/dev/null; wait 2>/dev/null; rm -f "$W/ptr.fifo"; }
trap cleanup EXIT; trap 'exit 130' INT TERM
U=${SHADOWLESS_WT:-$HOME/.local/share/duo-worktrees/windows-a270f9/unified}
V=$U/tools/dev/vinput/target/debug/vinput
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 XDG_RUNTIME_DIR=$W/xdg SHADOWLESS_VINPUT_OK=1 XDG_CACHE_HOME=$W/cache XDG_CONFIG_HOME=$W/config XDG_DATA_HOME=$W/data
mkdir -p "$W/cache" "$W/config" "$W/data" "$XDG_RUNTIME_DIR" "$W/sock"; mkdir -p "$W/clips"; chmod 700 "$XDG_RUNTIME_DIR" "$W/sock" "$W/clips"; rm -f "$W"/sock/core.sock
cd "$W"
sway -c sway.conf >sway.log 2>&1 & SWP=$!
sleep 2
[ -S "$W/xdg/wayland-1" ] || { echo "ui-session: private sway did not start (see $W/sway.log)" >&2; exit 4; }
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls "$W"/xdg/sway-ipc*.sock | head -1)
if [ -n "${BOOT:-}" ]; then
  # Custom start-up (e.g. the bundle launcher) instead of the default Core + app pair.
  eval "$BOOT" >boot.log 2>&1; sleep 6
else
$U/target/${SHADOWLESS_PROFILE:-debug}/shadowless-core-proto serve "$W/sock/core.sock" --clips-dir "$W/clips" --settings-file "$W/settings-ui" ${CORE_ARGS:-} >core.log 2>&1 & CP=$!
sleep 1.5
SHADOWLESS_DEBUG_PAGE="$PAGE" SHADOWLESS_LANG=${SHADOWLESS_LANG:-en} $U/apps/shadowless-app/target/${SHADOWLESS_PROFILE:-debug}/shadowless-app --core "$W/sock/core.sock" --clips-dir "$W/clips" ${APP_ARGS:-} >app.log 2>&1 & AP=$!
sleep 8
fi
# keep one virtual pointer alive for the whole session so the seat keeps its pointer capability
rc=0
while IFS= read -r line; do
  case $line in ''|\#*) continue;; esac
  set -- $line; c=$1; shift
  if [ "$c" = sh ]; then eval "$*" >> shell.log 2>&1; continue; fi
  case $c in
    shot) grim "$1.png";;
    vin) $V --size "${VIN_SIZE:-1100x700}" "$@" >>input.log 2>&1 || { echo "ui-session: vin failed: $line" >&2; rc=1; };;
    # wtype's virtual keyboard only exists during the call: the first key is lost while the client binds wl_keyboard, so send a sacrificial F24 first.
    key) wtype -k F24 -s 500 "$@" >>input.log 2>&1 || { echo "ui-session: key failed: $line" >&2; rc=1; };;
    wait) sleep "$1";;
    sh) eval "$line" ;;
  esac
done < "$SCRIPT"
exit $rc
