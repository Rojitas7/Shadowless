#!/bin/bash
# Core pins this launcher. It then execs the real read-only bundle binary.
set -euo pipefail
if (( $# == 1 )); then
    case $1 in
        --info|--list-audio-devices|--list-application-audio)
            exec /bundle/engine/gpu-screen-recorder "$@" ;;
    esac
fi
refuse() { printf 'e2e: refusing GSR launch (%s)\n' "$*" >&2; exit 2; }
(( $# % 2 == 0 )) || refuse 'expected flag/value pairs'
args=("$@")
portal=0
tracks=()
fallback=(-fallback-cpu-encoding no)
for (( i=0; i<${#args[@]}; i+=2 )); do
    case ${args[i]} in
        --*) refuse "unsupported probe ${args[i]}" ;;
        -w)
            [[ $portal == 0 && ${args[i+1]:-} == portal ]] ||
                refuse 'expected exactly one -w portal'
            portal=1 ;;
        -encoder|-fm)
            refuse "launcher owns ${args[i]}" ;;
        -a)
            tracks+=("${args[i+1]}") ;;
        -fallback-cpu-encoding)
            [[ ${args[i+1]:-} == no ]] || refuse 'CPU fallback must be disabled'
            fallback=() ;;
    esac
done
if [[ ${E2E_DUAL_DEVICE:-} == 1 ]]; then
    [[ ${#tracks[@]} == 2 && ${tracks[0]} == 'name:PC|default_output' &&
       ${tracks[1]} == 'name:Microphone|device:lab_mic' ]] || refuse 'expected two device tracks'
    [[ ! ${SHADOWLESS_DYNAMIC_AUDIO+x} && ! ${SHADOWLESS_AUDIO_APPS_FILE+x} &&
       ! ${SHADOWLESS_AUDIO_SPOOL_DIR+x} ]] || refuse 'unexpected application audio environment'
fi
[[ $portal == 1 ]] || refuse 'missing -w portal'
[[ ${E2E_ENCODER:-} == gpu || ${E2E_ENCODER:-} == cpu ]] || refuse 'invalid encoder'
# Tee preserves Core's stderr contract parser and keeps a full engine log.
LD_PRELOAD=/work/encoder-log.so exec /bundle/engine/gpu-screen-recorder \
    -encoder "$E2E_ENCODER" -fm cfr "${fallback[@]}" "$@" \
    2> >(tee -a "$E2E_LOGS/engine.stderr.log" >&2)
