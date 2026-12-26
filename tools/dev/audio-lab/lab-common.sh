#!/usr/bin/env bash
# Shared startup, GSR launch, teardown, and diagnostics helper for tools/dev/audio-lab and tools/dev/audio-bench.
# Sourced inside tools/dev/audio-lab/session.sh at /lab/lab-common.sh.

lab_stop_pid_bounded() {
  local pid="$1" sig="${2:-INT}" max_tenths="${3:-50}"
  [ -n "$pid" ] || return 0
  kill "-$sig" "$pid" 2>/dev/null || return 0
  for _ in $(seq "$max_tenths"); do
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.1
  done
  if kill -0 "$pid" 2>/dev/null; then
    kill -KILL "$pid" 2>/dev/null || true
  fi
  wait "$pid" 2>/dev/null || true
}

lab_gsr_argv() {
  local engine="$1" mode="$2" secs="$3" out="$4" sock="$5" extra_ro="${6:-}"
  local -a a=("$engine" -w screen -f 30 -r "$secs" -c mkv -ac aac -o "$out" -ipc "$sock")
  [ -z "$extra_ro" ] || a+=(-ro "$extra_ro")
  if [ "$mode" = "device" ]; then
    a+=(-a "name:Microphone|default_input" -a "name:PC|default_output")
  else
    a+=(-a "name:Microphone|default_input" -a "name:PC (other)|default_output")
  fi
  printf '%s\0' "${a[@]}"
}

# Launch GSR using the exact validate-route-recovery.sh sequence; sets LAB_GSR_PID.
lab_start_gsr() {
  local engine="$1" mode="$2" secs="$3" out="$4" spool="$5" sock="$6" choices="$7" game="$8" log="$9" extra_ro="${10:-}"
  local -a argv=()
  while IFS= read -r -d '' arg; do argv+=("$arg"); done < <(lab_gsr_argv "$engine" "$mode" "$secs" "$out" "$sock" "$extra_ro")
  if [ "$mode" = "device" ]; then
    "${argv[@]}" </dev/null >"$log" 2>&1 &
  else
    SHADOWLESS_DYNAMIC_AUDIO=1 \
    SHADOWLESS_AUDIO_SPOOL_DIR="$spool" \
    SHADOWLESS_AUDIO_APPS_FILE="$choices" \
    SHADOWLESS_GAME_AUDIO_APP="$game" \
    SHADOWLESS_MICROPHONE_SOURCE="default_input" \
    "${argv[@]}" </dev/null >"$log" 2>&1 &
  fi
  LAB_GSR_PID=$!
}

lab_wait_gsr_ready() {
  local pid="$1" mode="$2" sock="$3" log="$4" max_quarters="${5:-60}"
  for _ in $(seq "$max_quarters"); do
    kill -0 "$pid" 2>/dev/null || return 1
    if [ -S "$sock" ] && { [ "$mode" = "device" ] || grep -q "shadowless-audio-ready:" "$log"; }; then
      return 0
    fi
    sleep 0.25
  done
  return 1
}

lab_dump_diagnostics() {
  local engine="$1" diag_file="${2:-/work/self-check-diag.log}"
  {
    echo "=== ENV ==="
    env | sort
    echo "=== XDG_RUNTIME_DIR ==="
    ls -la "${XDG_RUNTIME_DIR:-/work/xdg}" 2>&1 || true
    echo "=== /dev/dri & /sys/dev/char ==="
    ls -la /dev/dri /sys/dev/char 2>&1 || true
    echo "=== swaymsg get_outputs ==="
    swaymsg -t get_outputs 2>&1 || true
    echo "=== GSR --list-capture-options ==="
    "$engine" --list-capture-options </dev/null 2>&1 || true
  } >"$diag_file" 2>&1
  cat "$diag_file" >&2
}
