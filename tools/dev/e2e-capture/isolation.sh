#!/bin/bash
set -euo pipefail
[[ $HOME == /work/home && $XDG_RUNTIME_DIR == /work/xdg ]]
[[ ! -e /home && ! -e /root && ! -e /run/user && ! -e /run/dbus/system_bus_socket ]]
[[ ! -e /tmp/.X11-unix && ! -e /dev/snd && ! -e /dev/input && ! -e /dev/video0 ]]
shopt -s nullglob; cards=(/dev/dri/card*); shopt -u nullglob
# At most the render node's own primary node, and only for NVIDIA EGL (see run.sh).
[[ ${#cards[@]} == 0 || ( ${E2E_GPU_DRIVER:-} == nvidia && ${#cards[@]} == 1 && ${cards[0]} == "${E2E_CARD_NODE:-}" ) ]]
[[ ! -e /dev/nvidia-caps && ! -e /dev/nvidia-uvm-tools ]]
[[ $(awk '/^CapBnd:/{print $2}' /proc/self/status) == 0000000000000000 ]]
# NVIDIA compute/control nodes only when the exposed render node is NVIDIA's.
[[ ${E2E_GPU_DRIVER:-} == nvidia || ! -e /dev/nvidia0 ]]
[[ -z ${DISPLAY:-}${WAYLAND_DISPLAY:-}${SWAYSOCK:-}${PULSE_SERVER:-}${DBUS_SESSION_BUS_ADDRESS:-}${DBUS_SYSTEM_BUS_ADDRESS:-} ]]
[[ ! -e /etc/passwd && ! -e /etc/group ]]
[[ $(readlink /proc/self/ns/pid) != "$HOST_PID_NS" ]]
[[ $(readlink /proc/self/ns/ipc) != "$HOST_IPC_NS" ]]
[[ $(readlink /proc/self/ns/user) != "$HOST_USER_NS" ]]
[[ $(awk '/^CapEff:/{print $2}' /proc/self/status) == 0000000000000000 ]]
[[ $(awk '/^NoNewPrivs:/{print $2}' /proc/self/status) == 1 ]]
[[ $(readlink /proc/self/ns/net) != "$HOST_NET_NS" ]]
[[ $(awk -F: 'NR>2 {gsub(/ /,"",$1); print $1}' /proc/net/dev) == lo ]]
if [[ -e /dev/dri ]]; then
    shopt -s nullglob
    nodes=(/dev/dri/renderD*)
    [[ ${#nodes[@]} == 1 && ${nodes[0]} == "$E2E_RENDER_NODE" && -c $E2E_RENDER_NODE ]]
    python3 -c 'import os; os.close(os.open(os.environ["E2E_RENDER_NODE"], os.O_RDWR))'
fi
mkdir -m 700 -p "$HOME" "$XDG_RUNTIME_DIR"
printf 'lab:x:%s:%s:Lab:/work/home:/bin/bash\n' "$(id -u)" "$(id -g)" >/etc/passwd
printf 'lab:x:%s:\n' "$(id -g)" >/etc/group
[[ $(id -un) == lab && $(id -gn) == lab ]]
cc -Wall -Wextra -Werror -shared -fPIC -o /work/encoder-log.so /harness/encoder-log.c -lavutil
if [[ ${1:-} == check ]]; then
    PYTHONPATH=/harness python3 -c 'import numpy, os, signal; assert hasattr(os, "pidfd_open") and hasattr(signal, "pidfd_send_signal")'
    encoders=$(ffmpeg -hide_banner -encoders)
    [[ $encoders == *libx264* ]]
else
    [[ $1 == live && -c $E2E_RENDER_NODE ]]
    shift
    mkdir -p /var/lib/dbus
    dbus-uuidgen --ensure=/var/lib/dbus/machine-id
    [[ $E2E_LIVE_ENTRY == /harness/session.py || $E2E_LIVE_ENTRY == /bench/bench.py ]]
    exec dbus-run-session --config-file=/harness/dbus.conf -- python3 "$E2E_LIVE_ENTRY" "$@"
fi
