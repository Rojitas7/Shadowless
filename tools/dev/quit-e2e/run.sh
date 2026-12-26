#!/bin/bash
# Real-export shutdown / editor-lifecycle scenarios in a PRIVATE sway with a private D-Bus bus, a mock StatusNotifier host and
# synthetic media. Nothing of the user's session, config, clips or Recovery Store is touched.
#
#   tools/dev/quit-e2e/run.sh <scenario> [state-dir]
#
# scenario  = a file name in scenarios/ without .txt (A B C E F G H1 H2 H3 H4 ...), see scenarios/README.md
# state-dir = scratch directory, created fresh (default: a new mktemp dir under ${TMPDIR:-/tmp}); the result of the run is
#             <state-dir>/evidence.log, screenshots are <state-dir>/shots/*.png
# environment: E2E_RES (default 1920x1080), E2E_PAGE (override the scenario's debug page), SHADOWLESS_WT (repo root, default: derived from this script), E2E_KEEP=1 keeps the state dir on success.
# needs: sway grim wtype ffmpeg ffprobe dbus-daemon python3 (with dbus), the debug builds of core + app (+ vinput):
#   (cd apps/shadowless-app && cargo build --features layer) && cargo build --workspace && cargo build -p vinput  (see tools/dev/vinput)
# FFmpeg is wrapped by a gate script placed FIRST in PATH (test infrastructure only): the first FFmpeg run blocks until
# <state-dir>/gate/go exists, so an export can be held "genuinely active" without any timing assumption or production sleep.
set -u
SC=${1:?usage: run.sh <scenario> [state-dir]}
HERE=$(cd "$(dirname "$0")" && pwd)
U=${SHADOWLESS_WT:-$(cd "$HERE/../../.." && pwd)}
S=${2:-$(mktemp -d "${TMPDIR:-/tmp}/shadowless-e2e.XXXXXX")}
[ -f "$HERE/scenarios/$SC.txt" ] || { echo "no scenario $SC" >&2; exit 2; }
case $S in /|"$HOME"|"$HOME"/) echo "refusing state dir $S" >&2; exit 2;; esac
rm -rf "$S"; mkdir -p "$S"; S=$(cd "$S" && pwd)
W=$S/work T=$S/tray G=$S/gate SH=$S/shots
mkdir -p "$W/clips" "$T" "$G" "$SH"
REAL=$(command -v ffmpeg) || { echo "ffmpeg missing" >&2; exit 2; }
printf '#!/bin/sh\n: > "%s/started"\nwhile [ ! -f "%s/go" ]; do sleep 0.05; done\nexec %s "$@"\n' "$G" "$G" "$REAL" > "$G/ffmpeg"; chmod +x "$G/ffmpeg"
# Synthetic fixtures only: 20 s, 640x360, one video + two audio tracks (about 0.7 MB each).
for name in Replay_desktop Replay_a; do
  "$REAL" -v error -y -f lavfi -i testsrc2=size=640x360:rate=30:duration=20 -f lavfi -i sine=frequency=440:duration=20 -f lavfi -i sine=frequency=880:duration=20 \
    -map 0:v -map 1:a -map 2:a -c:v libx264 -preset ultrafast -pix_fmt yuv420p -c:a aac "$W/clips/$name.mp4" || exit 2
done
[ -z "${E2E_EXTRA_SH:-}" ] || FFMPEG="$REAL" bash "$E2E_EXTRA_SH" "$W/clips" || exit 2
(cd "$W/clips" && sha256sum Replay_desktop.mp4 Replay_a.mp4 > "$S/orig.sha")
(cd "$W/clips" && ls -A | sort > "$S/clips.list")
cat > "$W/sway.conf" <<CONF
output HEADLESS-1 resolution ${E2E_RES:-1920x1080} position 0 0
default_border none
${E2E_BG:+output * bg $E2E_BG solid_color}
bindsym Mod1+z exec $U/target/debug/shadowless-core-proto req $W/sock/core.sock "shortcut toggle-overlay"
for_window [app_id="mpv"] floating enable, move position 0 0, resize set 1920 1080
CONF
# private bus + mock tray host
dbus-daemon --session --fork --address="unix:path=$T/bus.sock" --print-pid > "$T/dbus.pid"
mkfifo "$T/cmd"; : > "$T/host.log"
(cd "$T" && DBUS_SESSION_BUS_ADDRESS="unix:path=$T/bus.sock" setsid python3 "$HERE/tray-mock-host.py" "$T/host.log" >"$T/host.err" 2>&1 &)
sleep 1
echo "=== scenario $SC (state $S)" >> "$S/evidence.log"
# scenario script: placeholders -> this run's paths
sed -e "s#@S@#$S#g" -e "s#@W@#$W#g" -e "s#@T@#$T#g" -e "s#@U@#$U#g" -e "s#@SH@#$SH#g" -e "s#@H@#sh bash $HERE/helpers.sh $S#g" "$HERE/scenarios/$SC.txt" > "$S/script.txt"
export DBUS_SESSION_BUS_ADDRESS="unix:path=$T/bus.sock" PATH="$G:$PATH" SHADOWLESS_WT=$U APP_ARGS="--layer --resident" VIN_SIZE=${E2E_RES:-1920x1080}
timeout 240 bash "$U/tools/dev/vinput/ui-session.sh" "$W" "${E2E_PAGE:-$(sed -n 's/^# page: //p' "$HERE/scenarios/$SC.txt" | head -1)}" "$S/script.txt" >/dev/null 2>&1
echo "session exit $?" >> "$S/evidence.log"
kill "$(cat "$T/dbus.pid")" 2>/dev/null
P="mockhos""t.py"; pkill -f "$P" 2>/dev/null; pkill -f "$G/ffmpe[g]" 2>/dev/null
cat "$S/evidence.log"
[ "${E2E_KEEP:-0}" = 1 ] || echo "(state kept at $S; remove it when done)"
