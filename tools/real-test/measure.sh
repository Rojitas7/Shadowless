#!/usr/bin/env bash
# Samples RSS, CPU% (delta over the interval) and VRAM of the 0.4.0-dev processes.
# usage: measure.sh <out.csv> [seconds=1200] [interval=5]   (read-only; touches nothing)
out="$1"; total="${2:-1200}"; step="${3:-5}"; hz=$(getconf CLK_TCK)
echo "time,proc,pid,rss_mb,cpu_pct,vram_mb" >"$out"
declare -A last
end=$((SECONDS + total))
while [ $SECONDS -lt $end ]; do
  vram="$(nvidia-smi --query-compute-apps=pid,used_memory --format=csv,noheader,nounits 2>/dev/null; nvidia-smi --query-gpu=memory.used --format=csv,noheader,nounits 2>/dev/null | sed 's/^/total,/')"
  for name in shadowless-core shadowless-overlay shadowless-app gpu-screen-recorder; do
    for pid in $(pgrep -x "${name:0:15}" 2>/dev/null); do  # comm is truncated to 15 chars
      read -r -a st < <(sed 's/([^)]*)/x/' "/proc/$pid/stat" 2>/dev/null) || continue
      ticks=$(( ${st[13]} + ${st[14]} )); prev=${last[$pid]:-$ticks}; last[$pid]=$ticks
      cpu=$(awk -v d=$((ticks-prev)) -v h=$hz -v s=$step 'BEGIN{printf "%.1f", d/h/s*100}')
      rss=$(awk '/VmRSS/{printf "%.1f",$2/1024}' "/proc/$pid/status")
      v=$(printf '%s\n' "$vram" | awk -F', *' -v p=$pid '$1==p{print $2}')
      echo "$(date +%T),$name,$pid,$rss,$cpu,${v:-}" >>"$out"
    done
  done
  printf '%s,gpu_total,,,,%s\n' "$(date +%T)" "$(printf '%s\n' "$vram" | awk -F, '$1=="total"{gsub(/ /,"",$2);print $2}')" >>"$out"
  sleep "$step"
done
