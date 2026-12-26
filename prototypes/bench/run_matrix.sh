#!/usr/bin/env bash
# usage: run_matrix.sh FIXTURES RUNS OUT.jsonl  (needs agent-gui; AGENT_GUI_GPU=1 selects the physical GPU through GLES)
set -u
F=$1; N=${2:-5}; OUT=${3:-matrix.jsonl}; P=$(cd "$(dirname "$0")/.." && pwd)
: > "$OUT"
for i in $(seq 1 "$N"); do
  for app in qt slint; do
    if [ $app = qt ]; then BIN=$P/ui-qt/build/ui_qt; PN=ui_qt; else BIN=$P/ui-slint/target/release/ui-slint; PN=ui-slint; fi
    base=$(nvidia-smi --query-gpu=memory.used --format=csv,noheader,nounits)
    "$(dirname "$0")/sample.py" "$PN" 1.5,4.5,6.5,9.5 > "$OUT.s" &   # sampler first: agent-gui run blocks for Slint (no window title to wait on)
    AGENT_GUI_GPU=1 agent-gui run -n "m$app$i" -t 40 -e SHADOWLESS_NO_OVERLAY=1 -- "$BIN" "$F" --bench 11 >/dev/null 2>&1
    wait; samples=$(paste -sd, "$OUT.s"); sleep 1
    log=$(agent-gui logs "m$app$i" 2>&1)
    stats=$(echo "$log" | grep MPVSTATS | head -1); bench=$(echo "$log" | grep BENCH | head -1 | sed 's/^BENCH //')
    python3 - "$app" "$i" "$base" "$stats" "${bench:-null}" "[$samples]" >> "$OUT" <<'PY'
import json, sys
app, run, base, stats, bench, samples = sys.argv[1:7]
print(json.dumps({'app': app, 'run': int(run), 'vram_base_mib': int(base), 'mpv': stats, 'bench': json.loads(bench), 'samples': json.loads(samples)}))
PY
  done
done
