#!/bin/bash
# One bounded benchmark run of one subject in the isolated E2E lab. Never runs two at once (flock).
# Usage: bench-run.sh SUBJECT(unified|unified-app|legacy) ENCODER(gpu|cpu) OUT_DIR [LOAD_WORKERS] [MEASURE_S] [SAVES]
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
subject=$1 encoder=$2 out=$3 load=${4:-0} measure=${5:-60} saves=${6:-5}
bundle=${BENCH_BUNDLE:?BENCH_BUNDLE (unified bundle dir) required}
legacy=${BENCH_LEGACY:?BENCH_LEGACY (legacy build dir) required}
legacy_libs=${BENCH_LEGACY_LIBS:?BENCH_LEGACY_LIBS required}
[[ $subject =~ ^(unified|unified-app|legacy|legacy-engine)$ && $encoder =~ ^(gpu|cpu)$ ]] || { echo "bad args" >&2; exit 2; }
exec 9>"${XDG_RUNTIME_DIR:-/tmp}/shadowless-bench.lock"
flock -n 9 || { echo "another benchmark is running" >&2; exit 3; }
# Resource guards: refuse to start when hot, low on disk or memory.
temp=$(nvidia-smi --query-gpu=temperature.gpu --format=csv,noheader,nounits | head -1)
free_g=$(df --output=avail -BG "$(dirname -- "$out")" | tail -1 | tr -dc 0-9)
mem_g=$(awk '/MemAvailable/ {print int($2/1048576)}' /proc/meminfo)
(( ${temp%.*} < 70 && free_g > 15 && mem_g > 6 )) || { echo "guard: temp=$temp disk=${free_g}G mem=${mem_g}G" >&2; exit 4; }
nvidia-smi --query-gpu=timestamp,temperature.gpu,utilization.gpu,utilization.encoder,memory.used,power.draw \
    --format=csv,noheader,nounits -lms 1000 2>/dev/null |
    while IFS= read -r line; do printf '%s,%s\n' "$(date +%s.%N)" "${line#*, }"; done >"$out.gpu.csv" &
gpu_pid=$!
cleanup() { kill "$gpu_pid" 2>/dev/null || true; pkill -P "$gpu_pid" 2>/dev/null || true; }
trap cleanup EXIT
idle0=$(date +%s.%N); sleep 10; idle1=$(date +%s.%N)
config=$(printf '{"subject":"%s","load":%d,"measure":%d,"saves":%d,"fps":60,"kbps":8000,"replay":30%s}' "$subject" "$load" "$measure" "$saves" "${BENCH_EXTRA:+,$BENCH_EXTRA}")
run0=$(date +%s.%N)
E2E_LIVE_ENTRY=/bench/bench.py E2E_BENCH=$config E2E_SKIP_REPORT=1 E2E_TIMEOUT=$(( 200 + measure + 20 * saves )) \
E2E_EXTRA_RO="$here=/bench;$legacy/app=/legacy/app;$legacy/plugins=/legacy/plugins;$here/engine-legacy.sh=/legacy/engine/gpu-screen-recorder;$legacy/engine=/legacy-engine;$legacy_libs=/legacy/lib" \
    setsid "$here/../e2e-capture/run.sh" --bundle "$bundle" --out "$out" --encoder "$encoder" --scenarios 1 &
run_pid=$!
hot=0
while kill -0 "$run_pid" 2>/dev/null; do    # GPU temperature guard: stop the whole run (own session) when hot
    t=$(nvidia-smi --query-gpu=temperature.gpu --format=csv,noheader,nounits | head -1)
    if (( ${t%.*} >= 85 )); then hot=$t; kill -TERM -- "-$run_pid" 2>/dev/null || true; fi
    sleep 3
done
status=0; wait "$run_pid" || status=$?
run1=$(date +%s.%N)
cleanup; trap - EXIT
mv -- "$out.gpu.csv" "$out/gpu.csv"
printf '{"idle":[%s,%s],"run":[%s,%s],"status":%d,"stopped_hot_c":%s,"host_load_before":"%s"}\n' "$idle0" "$idle1" "$run0" "$run1" "$status" "$hot" "$(cut -d' ' -f1-3 /proc/loadavg)" >"$out/window.json"
python3 -B "$here/analyze.py" "$out"
