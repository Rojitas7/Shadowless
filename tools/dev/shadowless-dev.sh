#!/usr/bin/env bash
# Shadowless 0.4.0-dev launcher (Linux). Core + overlay run in the background and OUTLIVE the UI.
#   shadowless-dev.sh up [--gsr]   start Core (+ resident overlay if a Wayland session exists)
#   shadowless-dev.sh ui           open the app (closing it does not stop capture)
#   shadowless-dev.sh status | down
# Everything is separate from the stable Shadowless: runtime dir $XDG_RUNTIME_DIR/shadowless-dev,
# data ~/.local/share/shadowless-dev, config ~/.config/shadowless-dev. No sudo, no privileged helper.
# --gsr uses the real recorder (portal picker + restore token); default is the mock backend.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
rt="${XDG_RUNTIME_DIR:-/tmp/shadowless-dev-$(id -u)}/shadowless-dev"; [ -n "${XDG_RUNTIME_DIR:-}" ] || rt="/tmp/shadowless-dev-$(id -u)"; sock="$rt/core.sock"
data="${SHADOWLESS_DEV_DATA:-${XDG_DATA_HOME:-$HOME/.local/share}/shadowless-dev}"
clips="$data/clips"; tokens="$data/tokens"; pids="$data/pids"
cfgdir="${XDG_CONFIG_HOME:-$HOME/.config}/shadowless-dev"
# A PID only counts if it is still OUR binary (pid reuse must never make `down` signal another process).
alive() {
  [ -f "$pids/$1" ] || return 1
  local pid; pid="$(cat "$pids/$1")"
  [ "$(readlink "/proc/$pid/exe" 2>/dev/null)" = "$(readlink -f "$here/shadowless-$1")" ]
}
lock() { mkdir -p -m 700 "$pids"; exec 9>"$pids/lock"; flock 9; }
cmd="${1:-ui}"; shift || true
case "$cmd" in
up)
  mkdir -p -m 700 "$rt" "$clips" "$tokens" "$pids" "$cfgdir"
  lock
  alive core && { echo "core already running"; exit 0; }
  # A Core of ANOTHER bundle (e.g. the previous RC) shares this socket, data and config: never replace its socket underneath it.
  if [ -f "$pids/core" ] && [ -d "/proc/$(cat "$pids/core")" ] && [ "$(basename "$(readlink "/proc/$(cat "$pids/core")/exe" 2>/dev/null)")" = shadowless-core ]; then
    echo "a Shadowless dev Core from another bundle is running (pid $(cat "$pids/core")): run that bundle's 'shadowless-dev.sh down' first" >&2; exit 3; fi
  args=(serve "$sock" --clips-dir "$clips" --settings-file "$cfgdir/settings")
  if [ "${1:-}" = "--gsr" ]; then
    # Guard rails for the real backend: refuse to run next to the stable app's recorder.
    if pgrep -f '(^|/)gpu-screen-recorder( |$)' >/dev/null 2>&1 || pgrep -xi shadowless >/dev/null 2>&1; then
      echo "a gpu-screen-recorder or the stable Shadowless is running: not starting (conflict with the stable instance)" >&2; exit 3; fi
    args+=(--backend gsr --gsr-bin "${SHADOWLESS_DEV_GSR:-$(command -v gpu-screen-recorder)}" --token-dir "$tokens" --audio "${SHADOWLESS_DEV_AUDIO:-none}")
  fi
  # The shortcuts portal only accepts app ids that have a desktop entry (user level, hidden from menus).
  appid=io.github.zefth051.ShadowlessDev; apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
  if [ ! -f "$apps/$appid.desktop" ]; then
    mkdir -p "$apps"
    printf '[Desktop Entry]\nType=Application\nName=Shadowless (dev)\nExec=%s ui\nNoDisplay=true\nStartupNotify=false\n' "$here/shadowless-dev.sh" >"$apps/$appid.desktop"
  fi
  args+=(--shortcuts-app "$appid")
  rm -f "$sock" "$sock.overlay"   # stale sockets of a dead Core (an alive one returned above)
  setsid "$here/shadowless-core" "${args[@]}" >"$data/core.log" 2>&1 9>&- & echo $! >"$pids/core"
  for _ in $(seq 50); do [ -S "$sock" ] && alive core && break; sleep 0.1; done
  [ -S "$sock" ] && alive core || { echo "core did not start; see $data/core.log" >&2; exit 1; }
  if [ -n "${WAYLAND_DISPLAY:-}" ] && ! alive overlay; then
    # The overlay process keeps the recording/saving indicators and toasts; the dashboard itself is the resident app
    # below, so the overlay's own quick menu is disabled (--no-menu) to avoid two dashboards.
    setsid "$here/shadowless-overlay" "$sock.overlay" --no-menu >"$data/overlay.log" 2>&1 9>&- & echo $! >"$pids/overlay"
  fi
  # Resident layer-shell dashboard: hidden until the toggle-overlay shortcut (or `ui`) turns Core's interactive flag on.
  # SHADOWLESS_WINDOWED=1 skips it and `ui` opens a normal window instead.
  if [ -n "${WAYLAND_DISPLAY:-}" ] && [ -z "${SHADOWLESS_WINDOWED:-}" ] && ! alive app; then
    setsid "$here/shadowless-app" --layer --resident --core "$sock" --clips-dir "$clips" >"$data/app.log" 2>&1 9>&- & echo $! >"$pids/app"
  fi
  echo "up: core pid $(cat "$pids/core")  socket $sock  clips $clips" ;;
ui)
  alive core || "$0" up "$@"
  sleep 0.3
  if alive app; then exec "$here/shadowless-core" req "$sock" "interactive on"; fi   # show the resident dashboard
  exec "$here/shadowless-app" --core "$sock" --clips-dir "$clips" ;;
status)
  for p in core overlay app; do alive $p && echo "$p running (pid $(cat "$pids/$p"))" || echo "$p stopped"; done ;;
down)
  lock
  [ -S "$sock" ] && "$here/shadowless-core" req "$sock" quit >/dev/null 2>&1 || true
  sleep 0.5
  for p in app overlay core; do alive $p && kill "$(cat "$pids/$p")" 2>/dev/null || true; rm -f "$pids/$p"; done
  echo down ;;
cmd-core)
  # Fallback for desktops without GlobalShortcuts: bind e.g. `shadowless-dev.sh cmd-core save` in the compositor.
  exec "$here/shadowless-core" req "$sock" "$@" ;;
toggle)
  # Compositor-bound fallback for the overlay hotkey (no GlobalShortcuts portal): bind `shadowless-dev.sh toggle`.
  exec "$here/shadowless-core" req "$sock" "shortcut toggle-overlay" ;;
*) echo "usage: $0 up [--gsr] | ui | status | down | toggle | cmd-core <save|start|stop|pause on|pause off>" >&2; exit 2 ;;
esac
