#!/usr/bin/env bash
# lab.sh up|down|status|env  — isolated D-Bus + pipewire + headless Hyprland + real xdg-desktop-portal(+hyprland backend).
# Kills ONLY pids recorded in $LAB/pids. Refuses to run if $LAB is not under /tmp or the scratch area.
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
LAB="${LAB:-/tmp/pl}"; export LAB
case "$LAB" in /tmp/*) ;; *) echo "LAB must be under /tmp" >&2; exit 2;; esac
[ "$LAB" != /tmp ] || exit 2
real_run="/run/user/$(id -u)"
is_lab_pid() { # environ is unreadable for sway (non-dumpable) -> also accept a cmdline that points into $LAB
  tr "\0" "\n" <"/proc/$1/environ" 2>/dev/null | grep -qx "XDG_RUNTIME_DIR=$LAB/run" || tr "\0" " " <"/proc/$1/cmdline" 2>/dev/null | grep -q " $LAB/"; }
start_bg() { name=$1; shift; ( "$@" >"$LAB/log/$name.log" 2>&1 & echo $! >>"$LAB/pids"; echo "$name $!" >>"$LAB/pids.txt" ); }
up() {
  mkdir -p "$LAB"/{run,data,config,state,cache,log}; chmod 700 "$LAB/run"; : >"$LAB/pids"; : >"$LAB/pids.txt"
  . "$HERE/env.sh"
  [ "$XDG_RUNTIME_DIR" != "$real_run" ] || { echo "refusing real runtime dir"; exit 2; }
  mkdir -p "$XDG_CONFIG_HOME/hypr" "$XDG_CONFIG_HOME/xdg-desktop-portal" "$XDG_DATA_HOME"
  cp "$HERE/sway.conf" "$XDG_CONFIG_HOME/sway.conf"
  sed "s#PICKER_PLACEHOLDER#$HERE/picker.sh#" "$HERE/xdph.conf" >"$XDG_CONFIG_HOME/hypr/xdph.conf"
  printf '[preferred]\ndefault=hyprland\norg.freedesktop.impl.portal.Secret=none\n' >"$XDG_CONFIG_HOME/xdg-desktop-portal/hyprland-portals.conf"
  start_bg bus dbus-daemon --session --nofork --address="$DBUS_SESSION_BUS_ADDRESS"
  for i in $(seq 50); do [ -S "$LAB/run/bus" ] && break; sleep 0.1; done
  start_bg pipewire pipewire
  for i in $(seq 50); do [ -S "$LAB/run/pipewire-0" ] && break; sleep 0.1; done
  start_bg sway sway -c "$XDG_CONFIG_HOME/sway.conf" --unsupported-gpu
  for i in $(seq 100); do ls "$LAB/run"/wayland-* >/dev/null 2>&1 && break; sleep 0.1; done
  export WAYLAND_DISPLAY=$(cd "$LAB/run" && ls wayland-* 2>/dev/null | grep -v lock | head -1)
  echo "WAYLAND_DISPLAY=$WAYLAND_DISPLAY"
  start_portals
}
start_portals() {
  . "$HERE/env.sh"
  export WAYLAND_DISPLAY=$(cd "$LAB/run" && ls wayland-* 2>/dev/null | grep -v lock | head -1)
  export XDG_DESKTOP_PORTAL_DIR=/usr/share/xdg-desktop-portal/portals
  start_bg permstore /usr/lib/xdg-permission-store
  start_bg xdph /usr/lib/xdg-desktop-portal-hyprland
  sleep 0.5
  start_bg xdp /usr/lib/xdg-desktop-portal -r
  sleep 1
}
down() {
  [ -f "$LAB/pids.txt" ] || { echo "no lab"; return 0; }
  tac "$LAB/pids.txt" | while read -r n p; do is_lab_pid "$p" && kill "$p" 2>/dev/null; done
  sleep 1
  tac "$LAB/pids.txt" | while read -r n p; do is_lab_pid "$p" && kill -9 "$p" 2>/dev/null; done; : >"$LAB/pids.txt"
}
status() { [ -f "$LAB/pids.txt" ] && while read -r n p; do kill -0 "$p" 2>/dev/null && echo "$n $p alive" || echo "$n $p dead"; done <"$LAB/pids.txt"; }
killone() { # killone NAME [SIG]  -- only pids recorded for NAME in this lab
  grep "^$1 " "$LAB/pids.txt" | while read -r n p; do is_lab_pid "$p" && kill "-${2:-TERM}" "$p" 2>/dev/null; done
  sleep 0.7; grep -v "^$1 " "$LAB/pids.txt" >"$LAB/pids.tmp"; mv "$LAB/pids.tmp" "$LAB/pids.txt"; }
startone() { . "$HERE/env.sh"
  export WAYLAND_DISPLAY=$(cd "$LAB/run" && ls wayland-* 2>/dev/null | grep -v lock | head -1)
  export XDG_DESKTOP_PORTAL_DIR=/usr/share/xdg-desktop-portal/portals
  case "$1" in
    sway) rm -f "$LAB"/run/wayland-*; start_bg sway sway -c "$XDG_CONFIG_HOME/sway.conf" --unsupported-gpu
          for i in $(seq 50); do ls "$LAB"/run/wayland-1 >/dev/null 2>&1 && break; sleep 0.1; done;;
    xdph) export WAYLAND_DISPLAY=$(cd "$LAB/run" && ls wayland-* | grep -v lock | head -1); start_bg xdph /usr/lib/xdg-desktop-portal-hyprland; sleep 0.7;;
    xdp) start_bg xdp /usr/lib/xdg-desktop-portal -r; sleep 1;;
    permstore) start_bg permstore /usr/lib/xdg-permission-store; sleep 0.5;;
  esac; }
case "${1:-}" in kill) killone "$2" "${3:-TERM}";; start) startone "$2";; up) up;; down) down;; status) status;; portals) start_portals;; *) echo "usage: lab.sh up|down|status"; exit 2;; esac
