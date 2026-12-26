#!/usr/bin/env bash
# Idle footprint, legacy 0.3 (023bb25 release build) vs unified 0.4 (dev bundle, mock backend), inside agent-gui's
# private headless sway (software rendering, private HOME/bus/PipeWire; no capture, no real devices).
# usage: bench-idle.sh <rounds> <outdir>
set -u
rounds=${1:-5}; out=${2:?outdir}; mkdir -p "$out"
LEG=$HOME/.cache/agent-scratch/20261211-legacy-build/build/app/shadowless
B=$HOME/.cache/agent-scratch/20261211-strip/bundle
SETTLE=20; WINDOW=60; HZ=$(getconf CLK_TCK)
run_dir=$(mktemp -d "$HOME/.cache/agent-scratch/20261211-bench/run.XXXX"); chmod 700 "$run_dir"
pids_of() { for p in $(pgrep -f -- "$1"); do [ "$(readlink /proc/$p/exe 2>/dev/null)" = "$(readlink -f "$2")" ] && echo $p; done; }
ticks() { local t=0; for p in "$@"; do set -- $(sed 's/^.*) //' /proc/$p/stat 2>/dev/null); [ $# -gt 13 ] && t=$((t + ${12} + ${13})); done; echo $t; }
kb() { local f=$1 k=$2 s=0; shift 2; for p in "$@"; do v=$(awk -v k="$k:" '$1==k{print $2}' /proc/$p/$f 2>/dev/null); s=$((s + ${v:-0})); done; echo $s; }
thr() { local s=0; for p in "$@"; do v=$(awk '/^Threads:/{print $2}' /proc/$p/status 2>/dev/null); s=$((s + ${v:-0})); done; echo $s; }
measure() { # variant pids...
  local v=$1; shift; local t0 t1 w0 w1
  t0=$(ticks "$@"); w0=$(date +%s%N); sleep $WINDOW; t1=$(ticks "$@"); w1=$(date +%s%N)
  local cpu=$(echo "scale=3; ($t1-$t0)*100/$HZ/(($w1-$w0)/1000000000)" | bc)
  echo "$v round=$r procs=$# cpu_pct=$cpu rss_kb=$(kb status VmRSS "$@") pss_kb=$(kb smaps_rollup Pss "$@") threads=$(thr "$@")" | tee -a "$out/raw.txt"
}
agent-gui start >/dev/null
for r in $(seq "$rounds"); do
  order="legacy unified"; [ $((r % 2)) -eq 0 ] && order="unified legacy"
  for v in $order; do
    if [ $v = legacy ]; then
      agent-gui run -n leg -t 200 -e XDG_CURRENT_DESKTOP=KDE -- "$LEG" >/dev/null
      sleep $SETTLE; measure legacy $(pids_of build/app/shadowless "$LEG")
      agent-gui close leg >/dev/null 2>&1
    else
      sock="$run_dir/r$r/core.sock"; mkdir -p -m700 "$run_dir/r$r" "$run_dir/r$r/clips"
      agent-gui run -n core -t 200 -- "$B/shadowless-core" serve "$sock" --clips-dir "$run_dir/r$r/clips" --settings-file "$run_dir/r$r/settings" >/dev/null
      sleep 2
      agent-gui run -n app -t 200 -e XDG_CURRENT_DESKTOP=Hyprland -- "$B/shadowless-app" --core "$sock" --clips-dir "$run_dir/r$r/clips" >/dev/null
      sleep $SETTLE; measure unified $(pids_of "$B/shadowless-core" "$B/shadowless-core") $(pids_of "$B/shadowless-app" "$B/shadowless-app")
      agent-gui close app >/dev/null 2>&1; agent-gui close core >/dev/null 2>&1
    fi
    sleep 5
  done
done
agent-gui stop >/dev/null 2>&1
