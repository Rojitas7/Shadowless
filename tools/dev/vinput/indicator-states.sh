#!/bin/bash
# In-game Instant Replay indicator: drive every state from a synthetic Core in a PRIVATE headless sway and compare frames.
# usage: indicator-states.sh <work-dir with sway.conf (1280x720)>   needs apps/overlay-layer/target/debug/overlay-layer
# Prints, per state, CPU ticks of the overlay over 2 s and the pixel difference (AE) between two frames 120 ms apart:
#   moving (AE>0): replay, saving, back_replay, recording, paused (ring keeps meaning replay)
#   still  (AE=0, ~0 CPU): idle0, paused_noreplay, resumed_noreplay, all_off, error (X glyph)
set -u
W=$(cd "$1" && pwd) || exit 2; U=${SHADOWLESS_WT:-$HOME/.local/share/duo-worktrees/windows-a270f9/unified}; HERE=$(dirname "$(realpath "$0")"); O=$U/apps/overlay-layer
CFG='{"ev":"config","indicator":true,"ipos":"top-right","nstyle":"tile","nsize":"compact","npos":"top-right","nms":3200,"sound":false,"icon":"violet","buffer":30,"limit":0,"paused":PP}'
cat > "$W/cpu.sh" <<EOT
P=\$(pgrep -n -f "overlay-layer $W/"); a=\$(awk '{print \$14+\$15}' /proc/\$P/stat); sleep 2; b=\$(awk '{print \$14+\$15}' /proc/\$P/stat); echo "\$1 cpu_ticks_2s=\$((b-a))"
EOT
send() { echo "sh echo '$1' > $W/ctl"; }
phase() { echo "wait ${2:-1}"; echo "shot ${1}_1"; echo "wait 0.12"; echo "shot ${1}_2"; echo "sh sh $W/cpu.sh $1"; }
{ echo "wait 1"; phase idle0 0.5
  send '{"ev":"replay","on":true}'; phase replay
  send '{"ev":"saving"}'; phase saving 0.3
  send '{"ev":"clip-saved"}'; echo "wait 2.3"; phase back_replay 0.2
  send '{"ev":"recording","on":true}'; phase recording
  send "${CFG/PP/true}"; phase paused
  send '{"ev":"replay","on":false}'; phase paused_noreplay
  send "${CFG/PP/false}"; phase resumed_noreplay
  send '{"ev":"recording","on":false}'; phase all_off
  send '{"ev":"replay","on":true}'; send '{"ev":"toast","kind":"error","title":"Capture error","detail":"synthetic"}'; phase error 0.3
} > "$W/states.txt"
rm -f "$W"/*_[12].png "$W/shell.log"
W=$W BOOT="[ -p $W/ctl ] || mkfifo $W/ctl; python3 -u $HERE/fake-overlay-core.py $W/sock/ov.sock $W/ctl >fake.log 2>&1 & echo \$! > $W/fake.pid; sleep 0.3; $O/target/debug/overlay-layer $W/sock/ov.sock --no-menu >ov.log 2>&1 &" \
  VIN_SIZE=1280x720 timeout 120 "$HERE/ui-session.sh" "$W" dashboard "$W/states.txt" >/dev/null 2>&1
[ -f "$W/fake.pid" ] && kill "$(cat "$W/fake.pid")" 2>/dev/null
cd "$W"; for n in idle0 replay saving back_replay recording paused paused_noreplay resumed_noreplay all_off error; do
  for k in 1 2; do magick "${n}_$k.png" -crop 40x40+1235+5 +repage "c-${n}_$k.png"; done
  printf '%-17s %-18s AE=%s\n' "$n" "$(grep "^$n " shell.log | cut -d' ' -f2)" "$(magick compare -metric AE "c-${n}_1.png" "c-${n}_2.png" null: 2>&1 | cut -d' ' -f1)"
done
