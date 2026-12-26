#!/usr/bin/env bash
# Stand-in for hyprland-share-picker: counts every prompt in $LAB/picker.log and answers from $LAB/picker_choice
# (default "r/screen:HEADLESS-1"; flag r = allow restore token). Mock of the USER, not of the portal.
echo "$(date +%s.%N) picker invoked" >> "${LAB:-/tmp/pl}/picker.log"
c=$(cat "${LAB:-/tmp/pl}/picker_choice" 2>/dev/null || echo "r/screen:HEADLESS-1")
[ "$c" = CANCEL ] && exit 1
printf '[SELECTION]%s\n' "$c"
