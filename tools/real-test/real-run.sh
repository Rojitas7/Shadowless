#!/usr/bin/env bash
# OWNER-AUTHORISED real test of the 0.4.0-dev Linux bundle on the owner's Hyprland session (GSR + portal ScreenCast).
# Isolated: own data/config/token dirs, own runtime dir (shadowless-dev), video only (no microphone, no audio), no sudo.
# usage: real-run.sh <bundle-dir> <logfile>      Stops (exit 3) on any conflict with the stable Shadowless.
set -u -o pipefail
B="$(realpath "$1")"; LOG="$2"; here="$(cd "$(dirname "$0")" && pwd)"
export SHADOWLESS_DEV_DATA="$HOME/.local/share/shadowless-dev-test"; export XDG_CONFIG_HOME="$SHADOWLESS_DEV_DATA/cfg"
export SHADOWLESS_DEV_AUDIO=none
SK="${XDG_RUNTIME_DIR}/shadowless-dev/core.sock"; D="$SHADOWLESS_DEV_DATA"
say() { printf '%s %s\n' "$(date +%T)" "$*" | tee -a "$LOG"; }
req() { "$B/shadowless-core" req "$SK" "$1" 2>&1; }
picker() { hyprctl clients -j 2>/dev/null | grep -c -i "share-picker" ; }
focus() { hyprctl activewindow -j 2>/dev/null | python3 -c 'import sys,json; d=json.load(sys.stdin); print(d.get("address",""), d.get("class",""))' 2>/dev/null; }
procs() { pgrep -af "$B/shadowless-|gpu-screen-recorder" | grep -v pgrep | cut -c1-110; }

MARK="$(mktemp)"; STARTED=0
trap '[ "$STARTED" = 1 ] && "$B/shadowless-dev.sh" down >/dev/null 2>&1; rm -f "$MARK"' EXIT
fresh() { find "$D/clips" -name '*.mp4' -newer "$MARK" -printf '%T@ %p\n' 2>/dev/null | sort -n | tail -1 | cut -d' ' -f2-; }
say "PREFLIGHT"
[ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ] || { say "not in Hyprland"; exit 2; }
if pgrep -f '(^|/)gpu-screen-recorder( |$)' >/dev/null || pgrep -xi shadowless >/dev/null; then say "CONFLICT: a recorder or the stable Shadowless is running"; procs | tee -a "$LOG"; exit 3; fi
[ -S "$SK" ] && { say "CONFLICT: $SK exists"; exit 3; }
mkdir -p -m 700 "$D"; say "data=$D runtime=$SK (stable app untouched: ~/.config/Shadowless not used)"
FOCUS0="$(focus)"; say "focus before: $FOCUS0"

say "STEP 1 start Core with REAL GSR (video only), then start replay -> portal picker #1 (OWNER: choose the test source)"
STARTED=1
"$B/shadowless-dev.sh" up --gsr 2>&1 | tee -a "$LOG" || exit 1
req caps | tee -a "$LOG"
python3 "$here/overlay_state.py" "$SK" | tee -a "$LOG"
req start | tee -a "$LOG"
for i in $(seq 60); do sleep 1; python3 "$here/overlay_state.py" "$SK" | grep -q '"ev":"replay","on":true' && break; done
say "picker windows seen now: $(picker)"; python3 "$here/overlay_state.py" "$SK" | tee -a "$LOG"
say "warm-up 20 s (keep the shared source visible with motion)"; sleep 20

say "STEP 2 save a real clip"
req save | tee -a "$LOG"; sleep 4
say "focus after save: $(focus)  (before: $FOCUS0)"
clip="$(fresh)"; say "clip: ${clip:-NONE}"
[ -n "$clip" ] && ffprobe -v error -show_entries format=duration:stream=codec_name,width,height,nb_frames -of default=nw=1 "$clip" 2>&1 | tee -a "$LOG"
say "library via Core:"; "$B/shadowless-core" req "$SK" library | cut -c1-200 | tee -a "$LOG"

say "STEP 3 UI close/reopen is verified in the private desktop (see report); replay must still be on:"
python3 "$here/overlay_state.py" "$SK" | tee -a "$LOG"

say "STEP 4 change replay length to 20 s, restart Core, expect NO picker (restore token)"
req "set replay_secs 20" | tee -a "$LOG"; req settings | tee -a "$LOG"
"$B/shadowless-dev.sh" down 2>&1 | tee -a "$LOG"; sleep 2
say "processes after down:"; procs | tee -a "$LOG"
"$B/shadowless-dev.sh" up --gsr 2>&1 | tee -a "$LOG"
req start | tee -a "$LOG"
for i in $(seq 10); do sleep 1; p=$(picker); [ "$p" != 0 ] && break; done
say "picker windows after restart: $(picker) (0 = token restored silently)"
python3 "$here/overlay_state.py" "$SK" | tee -a "$LOG"
sleep 25; touch "$MARK"; req save | tee -a "$LOG"; sleep 4
clip2="$(fresh)"; say "clip2: $clip2"; ffprobe -v error -show_entries format=duration -of default=nw=1 "$clip2" 2>&1 | tee -a "$LOG"
ls -l "$D/tokens" | sed 's/^/token dir: /' | tee -a "$LOG"

say "STEP 5 clean shutdown"
"$B/shadowless-dev.sh" down 2>&1 | tee -a "$LOG"; sleep 2
say "leftover processes: [$(procs)]"
say "DONE"
