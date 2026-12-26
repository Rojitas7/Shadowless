#!/bin/bash
# Run inside session.sh: prints what the sandbox can and cannot reach. Exit 1 if anything of the real session is reachable.
bad=0; chk() { if eval "$2"; then echo "OK   $1"; else echo "FAIL $1"; bad=1; fi; }
chk "no WAYLAND/DISPLAY/portal env" '[ -z "${WAYLAND_DISPLAY:-}${DISPLAY:-}${SWAYSOCK:-}${PULSE_SERVER:-}${PIPEWIRE_RUNTIME_DIR:-}" ]'
chk "/run/user holds only the lab runtime dir" '[ -z "$(ls /run/user 2>/dev/null)" ]'
chk "XDG_RUNTIME_DIR is the lab (/work/xdg)" '[ "$XDG_RUNTIME_DIR" = /work/xdg ]'
chk "real home absent" '[ ! -e /home/zefth ] && [ ! -d /home/zefth/Videos ]'
chk "no /dev/dri (no GPU, no screen capture)" '[ ! -e /dev/dri ]'
chk "no /dev/snd (no sound hardware)" '[ ! -e /dev/snd ]'
chk "no X11 socket" '[ ! -e /tmp/.X11-unix ]'
chk "no system D-Bus socket" '[ ! -e /run/dbus/system_bus_socket ]'
chk "pulse server is the lab's" 'pactl info | grep -q "^Server Name: PulseAudio (on PipeWire"; [ -S /work/xdg/pulse/native ]'
chk "only lab audio devices exist" '[ "$(pactl list short sinks | awk "{print \$2}" | sort | tr "\n" " ")" = "lab_headset lab_output " ] && [ "$(pactl list short sources | awk "{print \$2}" | sort | tr "\n" " ")" = "lab_headset.monitor lab_mic lab_output.monitor " ]'
chk "GSR sees only lab devices" '[ "$(gpu-screen-recorder --list-audio-devices | cut -d"|" -f1 | sort | tr "\n" " ")" = "default_input default_output lab_headset.monitor lab_mic lab_output.monitor " ]'
chk "GSR lists no application audio yet" '[ -z "$(gpu-screen-recorder --list-application-audio)" ]'
chk "network namespace has loopback only" '[ "$(awk -F: "NR>2{gsub(/ /,\"\",\$1);print \$1}" /proc/net/dev | tr "\n" " ")" = "lo " ]'
exit $bad
