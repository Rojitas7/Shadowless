#!/usr/bin/env bash
# Prepares / analyses the PHYSICAL test round of the 0.4.0-dev bundle (nothing here validates anything by itself).
#   physical-round.sh prepare   start dev Core (real recorder, own app id), replay, overlay, UI; print the checklist
#   physical-round.sh analyse   read-only: counters, core log, newest clips (tracks), overlay log
# Refuses to start while the stable Shadowless or any gpu-screen-recorder runs (never touches them).
set -eu
B="${SHADOWLESS_DEV_BUNDLE:-$HOME/.local/share/shadowless-dev-bundle-0.4.0-dev}"
export SHADOWLESS_DEV_DATA="${SHADOWLESS_DEV_DATA:-$HOME/.local/share/shadowless-dev-test}"
export XDG_CONFIG_HOME="${XDG_CONFIG_HOME_DEV:-$SHADOWLESS_DEV_DATA/cfg}"
export SHADOWLESS_DEV_AUDIO="${SHADOWLESS_DEV_AUDIO:-tracks:1=system,2=mic,3=app:Zen}"
dev="$B/shadowless-dev.sh"
case "${1:-}" in
prepare)
  (cd "$B" && sha256sum -c SHA256SUMS >/dev/null) || { echo "bundle hash mismatch" >&2; exit 2; }
  "$dev" up --gsr
  sleep 2; "$dev" cmd-core start; sleep 3
  "$dev" ui >/dev/null 2>&1 &
  cat <<'TXT'
Physical checklist (press, then run: physical-round.sh analyse):
  1. Alt+F10  -> toggle capture (stops replay; press again to start)
  2. Alt+F9   -> pause: only valid while RECORDING (Instant Replay alone answers "not available in the current capture mode")
  3. Ctrl+Shift+F10 -> save the replay (toast + sound expected, indicator shows saving -> saved)
  4. Alt+Z    -> overlay menu (arrows/Enter/Esc), try Instant Replay / Recording / Gallery
  5. Settings -> click a shortcut field and press a custom combination (e.g. Ctrl+Alt+K)
  6. Play the saved clip: expect tracks "Track 1 (all audio)", "Track 2" (mic), "Track 3 (app)"; Zen must be playing sound while recording
  7. Fullscreen game: Alt+Z and a saved-clip toast over it
TXT
  ;;
analyse)
  echo "== shortcut counters"; "$dev" cmd-core shortcuts 2>&1 | head -3
  echo "== core.log (shortcuts, failures)"; grep -E "shortcut|failed|Could not" "$SHADOWLESS_DEV_DATA/core.log" 2>/dev/null | tail -20
  echo "== newest clips"
  for f in $(ls -t "$SHADOWLESS_DEV_DATA"/clips/*.mp4 "$SHADOWLESS_DEV_DATA"/clips/*/*.mp4 2>/dev/null | head -3); do
    echo "-- $f"; ffprobe -v error -show_entries stream=index,codec_type,codec_name:stream_tags=title,name,handler_name -of compact "$f" 2>&1 | head -8
  done
  echo "== overlay.log"; tail -5 "$SHADOWLESS_DEV_DATA/overlay.log" 2>/dev/null
  ;;
*) sed -n 2,6p "$0"; exit 1 ;;
esac
