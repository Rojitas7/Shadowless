#!/usr/bin/env bash
# usage: run_cycles.sh slint|qt FIXTURES CYCLES [extra env KEY=VAL...]  -> prints samples (t, PSS MB, RSS MB, system VRAM MiB) + baseline
app=$1; F=$2; N=$3; shift 3
P=$(cd "$(dirname "$0")/.." && pwd)
if [ "$app" = qt ]; then BIN=$P/ui-qt/build/ui_qt; PN=ui_qt; else BIN=$P/ui-slint/target/release/ui-slint; PN=ui-slint; fi
dur=$(( N * 3 / 2 + 4 )); ts=$(python3 -c "print(','.join(str(x) for x in range(2,$dur,3)))")
echo "baseline_vram_mib=$(nvidia-smi --query-gpu=memory.used --format=csv,noheader,nounits)"
"$(dirname "$0")/sample.py" "$PN" "$ts" > /tmp/cycles.$$ &
envs=(); for e in "$@"; do envs+=(-e "$e"); done
AGENT_GUI_GPU=1 agent-gui run -n "cyc$app$$" -t $((dur+20)) -e SHADOWLESS_NO_OVERLAY=1 -e SHADOWLESS_CYCLES=$N "${envs[@]}" -- "$BIN" "$F" >/dev/null 2>&1
wait
agent-gui logs "cyc$app$$" | grep -E "CYCLES_DONE|MPVSTATS"
python3 - /tmp/cycles.$$ <<'PY'
import json,sys
for l in open(sys.argv[1]): d=json.loads(l); print(f"t={d['t']:>5} pss={d['pss_kb']//1024}MB rss={d['rss_kb']//1024}MB vram_system={d['vram_mib_system']}MiB cpu={d['cpu_pct']}%")
PY
rm -f /tmp/cycles.$$
