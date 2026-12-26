#!/usr/bin/env bash
# Host GPU lab benchmark harness:
#   - Replay buffers of 2, 5, and 10 min (--quick: 2 min only) across device, individual, and groups modes
#   - Moving 1080p60 synthetic video in the headless lab compositor + 5 app audio streams
#   - Simultaneous replay save WHILE continuous recording is active (both outputs verified)
#   - Measures: save_ipc_s, save_final_s, peak_disk_mb, cpu_pct, output_mb, mb_per_min
#   - One command, CSV output. Runs inside tools/dev/audio-lab/session.sh (isolated PipeWire + GPU); never touches host audio.
#
# Usage:
#   tools/dev/audio-bench/bench-replay-lab.sh [--quick|--self-check|--print-argv] <engine-bin> [core-bin] [base-dir]
set -euo pipefail

QUICK=0
SELF_CHECK=0
PRINT_ARGV=0
while [ $# -gt 0 ]; do
  case "$1" in
    --quick) QUICK=1; shift ;;
    --self-check) SELF_CHECK=1; shift ;;
    --print-argv) PRINT_ARGV=1; shift ;;
    -h|--help)
      echo "usage: $0 [--quick|--self-check|--print-argv] <engine-bin> [core-bin] [base-dir]" >&2
      exit 0 ;;
    *) break ;;
  esac
done

HERE=$(cd -- "$(dirname -- "$0")" && pwd)
if [ "$PRINT_ARGV" = 1 ]; then
  "$HERE/bench-replay-lab-inner.sh" --print-argv dynamic
  "$HERE/bench-replay-lab-inner.sh" --print-argv device
  exit 0
fi

if [ $# -lt 1 ]; then
  echo "usage: $0 [--quick] [--print-argv] <engine-bin> [core-bin] [base-dir]" >&2
  exit 2
fi

LAB_DIR=$(readlink -f "$HERE/../audio-lab")
ENGINE_BIN=$(readlink -f "$1"); shift
CORE_BIN=""
BASE_DIR="/tmp"
if [ $# -ge 1 ] && [ -f "$1" ] && [ -x "$1" ]; then
  CORE_BIN=$(readlink -f "$1"); shift
fi
if [ $# -ge 1 ]; then
  mkdir -p "$1"
  BASE_DIR=$(readlink -f "$1")
fi

if [ ! -x "$ENGINE_BIN" ]; then
  echo "error: engine binary not executable: $ENGINE_BIN" >&2
  exit 2
fi

export LAB_WAYLAND="${LAB_WAYLAND:-1}"
export LAB_ENGINE_BIN="$ENGINE_BIN"
export LAB_BENCH_DIR="$HERE"
if [ -n "$CORE_BIN" ]; then
  export LAB_CORE_BIN="$CORE_BIN"
fi

MODE_ARG="full"
[ "$QUICK" = 1 ] && MODE_ARG="quick"
[ "$SELF_CHECK" = 1 ] && MODE_ARG="self-check"

exec "$LAB_DIR/session.sh" "$BASE_DIR" /bench/bench-replay-lab-inner.sh "$MODE_ARG" "${CORE_BIN:+/core-bin}"
