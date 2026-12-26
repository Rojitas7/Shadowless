#!/usr/bin/env bash
# Stand-in for an extract-and-run AppImage with named, real executable payloads.
set -euo pipefail
root="$TMPDIR/appimage_extracted_fixture"
sock="$XDG_RUNTIME_DIR/Shadowless/core.sock"
case "${1:-}" in
  --background)
    mkdir -p "$root/usr/bin" "$root/usr/engine" "$XDG_RUNTIME_DIR/Shadowless" \
      "$XDG_STATE_HOME/Shadowless/logs" "$HOME/Videos/Shadowless"
    cp -- "$0" "$root/AppRun"
    cp -- "$FIXTURE_SCRIPT" "$root/fake_core.py"
    cp -- "$FIXTURE_SCRIPT" req
    python=$(command -v python3)
    for name in shadowless-core shadowless-app shadowless-overlay; do
      cp -L -- "$python" "$root/usr/bin/$name"
    done
    cp -L -- "$python" "$root/usr/engine/gpu-screen-recorder"
    export APPDIR="$root" APPIMAGE="$0"
    python3 -c 'import json, os, sys
keys = ("HOME", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME",
        "XDG_RUNTIME_DIR", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS")
with open(sys.argv[1], "w") as stream:
    json.dump({key: os.environ.get(key) for key in keys}, stream)' \
      "$XDG_STATE_HOME/fixture-env.json"
    "$root/usr/bin/shadowless-app" "$root/fake_core.py" worker </dev/null &
    "$root/usr/bin/shadowless-overlay" "$root/fake_core.py" worker </dev/null &
    "$root/usr/engine/gpu-screen-recorder" "$root/fake_core.py" worker </dev/null &
    "$root/usr/bin/shadowless-core" "$root/fake_core.py" server "$sock" </dev/null &
    for ((i=0; i<50; i++)); do
      [[ -e $sock && -e $sock.overlay ]] && exit 0
      sleep 0.05
    done
    exit 1
    ;;
  --quit)
    "$root/usr/bin/shadowless-core" req "$sock" quit
    ;;
  *) exit 2 ;;
esac
