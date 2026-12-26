#!/bin/bash
# Multi-frame animation check in a PRIVATE headless sway (via ui-session.sh): one screenshot proves nothing about motion.
# usage: anim-check.sh <work-dir> dashboard|overlay [APP_ARGS]   (dashboard: debug app + mock Core with replay on; overlay: debug overlay + fakecore)
# Prints the pixel difference (ImageMagick AE) between consecutive crops of the status ring: 0 means static, >0 means moving.
set -u
W=$1; MODE=$2; U=${SHADOWLESS_WT:-$HOME/.local/share/duo-worktrees/windows-a270f9/unified}; HERE=$(dirname "$(realpath "$0")")
mkdir -p "$W"; W=$(cd "$W" && pwd); [ -f "$W/sway.conf" ] || { echo "anim-check: $W needs sway.conf (output 1280x720)" >&2; exit 2; }
{ echo "wait 4"; for i in 1 2 3 4 5; do echo "shot f$i"; echo "wait 0.2"; done; } > "$W/frames.txt"
if [ "$MODE" = overlay ]; then
  O=$U/apps/overlay-layer; CROP=40x40+1235+5
  W=$W BOOT="python3 $O/fakecore.py $W/sock/ov.sock idle >fake.log 2>&1 & sleep 0.3; $O/target/debug/overlay-layer $W/sock/ov.sock --no-menu >ov.log 2>&1 &" \
    VIN_SIZE=1280x720 timeout 60 "$HERE/ui-session.sh" "$W" dashboard "$W/frames.txt" >/dev/null 2>&1
else
  CROP=50x50+152+116; printf 'replay_on_launch=on\n' > "$W/settings-ui"
  W=$W APP_ARGS="${3:-}" VIN_SIZE=1280x720 timeout 80 "$HERE/ui-session.sh" "$W" dashboard "$W/frames.txt" >/dev/null 2>&1
fi
cd "$W" && for i in 1 2 3 4 5; do magick "f$i.png" -crop $CROP +repage "c$i.png"; done
for i in 2 3 4 5; do printf '%s ' "$(magick compare -metric AE "c$((i-1)).png" "c$i.png" null: 2>&1 | cut -d' ' -f1)"; done; echo "(AE between consecutive frames)"
