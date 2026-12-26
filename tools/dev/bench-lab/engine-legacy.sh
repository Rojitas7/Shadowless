#!/bin/bash
# Mounted as the legacy app's ../engine/gpu-screen-recorder. Probes pass through; a capture gets the same encoder and
# frame-rate-mode flags the E2E launcher gives the unified engine, and its argv is recorded for the equivalence diff.
set -euo pipefail
real=/legacy-engine/gpu-screen-recorder
[[ ${1:-} == --* ]] && exec "$real" "$@"
args=("$@")
# Diagnostic variant (E2E_BENCH "no_plugin": true): drop the overlay plugin pair and its "-cursor no", nothing else.
if [[ ${E2E_BENCH:-} == *'"no_plugin": true'* || ${E2E_BENCH:-} == *'"no_plugin":true'* ]]; then
    args=()
    for (( i=1; i<=$#; i+=2 )); do
        flag=${!i}; j=$((i+1)); value=${!j:-}
        [[ $flag == -p || ( $flag == -cursor && $value == no ) ]] || args+=("$flag" "$value")
    done
fi
printf '%q ' "${args[@]}" >"$E2E_LOGS/engine-argv.txt"
exec "$real" -encoder "$E2E_ENCODER" -fm cfr "${args[@]}" 2> >(tee -a "$E2E_LOGS/engine.stderr.log" >&2)
