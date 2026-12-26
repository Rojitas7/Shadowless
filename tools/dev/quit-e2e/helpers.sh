#!/bin/bash
# Evidence helpers for the quit-e2e scenarios.   usage: helpers.sh <state-dir> <verb> [arg]
S=$1; V=$2; ARG=${3:-}; W=$S/work; T=$S/tray; G=$S/gate; LOG=$S/evidence.log
# Processes are matched by the EXECUTABLE PATH of this worktree's debug builds, never by name: a Shadowless bundle that is
# running on the same machine (for example a release candidate under physical test) must be neither counted nor signalled.
WT=${SHADOWLESS_WT:?SHADOWLESS_WT is set by run.sh}
APP_EXE=$WT/apps/shadowless-app/target/debug/shadowless-app; CORE_EXE=$WT/target/debug/shadowless-core-proto
own_pids() { for d in /proc/[0-9]*; do e=$(readlink "$d/exe" 2>/dev/null); [ "$e" = "$APP_EXE" ] || [ "$e" = "$CORE_EXE" ] && echo "${d#/proc/}"; done; }
procs() { for p in $(own_pids); do printf '%s:%s;' "$p" "$(cat /proc/$p/comm)"; done; ps -eo pid,comm | grep -E 'ffmpeg|ffprobe' | grep -v grep | tr '\n' ';'; }
alive() { [ -n "$(own_pids)" ]; }
core_pids() { for d in /proc/[0-9]*; do [ "$(readlink "$d/exe" 2>/dev/null)" = "$CORE_EXE" ] && echo "${d#/proc/}"; done; }
case $V in
  waitreg)     for i in $(seq 200); do grep -q REGISTER "$T/host.log" && exit 0; sleep 0.1; done; echo "NO-REGISTER" >> "$LOG";;
  waitstarted) for i in $(seq 300); do [ -f "$G/started" ] && { echo "export active: gated ffmpeg started" >> "$LOG"; exit 0; }; sleep 0.1; done; echo "NOT-STARTED" >> "$LOG";;
  gate_close)  rm -f "$G/go" "$G/started";;
  waitcomp)    for i in $(seq 300); do ls "$W"/clips/Replay_a_trimmed*.mp4 >/dev/null 2>&1 && { echo "competitor export published: $(cat "$S/competitor.out" | tr '\n' ' ')" >> "$LOG"; exit 0; }; sleep 0.1; done; echo "COMPETITOR-NO-OUTPUT" >> "$LOG";;
  stop_core)   kill -STOP $(core_pids); echo "core suspended (cannot answer)" >> "$LOG";;
  cont_core)   kill -CONT $(core_pids); date +%s.%N > "$S/t_open"; echo "core resumed" >> "$LOG";;
  gate_open)   date +%s.%N > "$S/t_open"; touch "$G/go"; echo "gate opened" >> "$LOG";;
  waitexit)    for i in $(seq 300); do alive || { echo "app+core exited $(python3 -c "import time;print(round(time.time()-float(open('$S/t_open').read()),2))" 2>/dev/null) s after gate opened/click" >> "$LOG"; exit 0; }; sleep 0.1; done; echo "STILL-RUNNING after 30s: $(procs)" >> "$LOG";;
  waitout)     for i in $(seq 300); do ls "$W"/clips/Replay_desktop_trimmed*.mp4 >/dev/null 2>&1 && exit 0; sleep 0.1; done; echo "NO-OUTPUT" >> "$LOG";;
  mark)        date +%s.%N > "$S/t_open";;
  running)     echo "running($ARG): $(alive && echo yes || echo no)" >> "$LOG";;
  note)        echo "$ARG" >> "$LOG";;
  cmd)         echo "$ARG" > "$T/cmd";;
  competitor)  # a SECOND client starts its own export of Replay_a.mp4 (held by the same gate) through the real Core socket
               (setsid "${SHADOWLESS_WT}/target/debug/shadowless-core-proto" req "$W/sock/core.sock" "trim Replay_a.mp4 0 3000 all" >"$S/competitor.out" 2>&1 &);;
  verify)      { echo "--- verify $ARG"
               (cd "$W/clips" && sha256sum -c "$S/orig.sha" 2>&1 | tr '\n' ' '); echo
               for out in "$W"/clips/*_trimmed*.mp4; do [ -f "$out" ] && echo "output: $(basename "$out") dur=$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$out") streams=$(ffprobe -v error -show_entries stream=codec_type -of csv=p=0 "$out" | tr '\n' ' ')"; done
               echo "new/removed entries: $( (cd "$W/clips" && ls -A | sort) | diff "$S/clips.list" - | grep '^[<>]' | tr '\n' ' ')"
               echo "owned processes: $(procs)"; } >> "$LOG";;
esac
