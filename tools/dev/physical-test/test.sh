#!/usr/bin/env bash
# Shadowless controlled physical engine test (docs/migration/PHYSICAL_ENGINE_TEST_PLAN.md). NOT a release, NOT RC9.
# Everything lives in this bundle folder and a private socket folder; RC8, the 0.3 install, your config, recordings and
# PipeWire routing are never touched. Only processes started by this script are ever signalled, after checking that
# their executable is this bundle's binary.
#
#   ./test.sh new                 create a fresh isolated run (runs/<stamp>, becomes runs/current)
#   ./test.sh owner [DIR]         fresh run seeded with a COPY of the 0.3/0.4 profile in DIR (default ~/.config/Shadowless):
#                                 Core migrates the copy (automatic routing, selected devices, app choices); DIR is only read
#   ./test.sh library [SRC_DIR...] copy and verify the E2E clips in a fresh run, then open the app with mock Core
#   ./test.sh library --prepare [SRC_DIR...]  stage a standalone copy without starting or switching the current run
#   ./test.sh dryrun              simulated capture (mock backend), no engine, no portal, no audio
#   ./test.sh start               real engine (owner at the desk): Core + app window; shows the portal picker on first capture
#   ./test.sh ui                  (re)open the app window for the running instance
#   ./test.sh close-ui            close the app window politely (SIGTERM, then SIGKILL after 8 s)
#   ./test.sh req <command...>    send one Core request, e.g. ./test.sh req start | save | stop | audio-effective
#   ./test.sh status              processes, memory, capture state, full dynamic-audio and degradation state
#   ./test.sh watch [MB]          live status every 5 s; stops the instance by itself if Core or the engine exceeds MB (default 2048)
#   ./test.sh stop                graceful stop with escalation (see stop_all); safe to repeat
#   ./test.sh logs                follow the Core and app logs
set -euo pipefail
B=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
CORE="$B/bin/shadowless-core"; APP="$B/bin/shadowless-app"; ENGINE="$B/engine/gpu-screen-recorder"
RUN="$B/runs/current"
RT= SOCK=

isolate() {
  [ -d "$RUN" ] || { echo "No run yet: ./test.sh new" >&2; exit 2; }
  RUN=$(realpath -e -- "$RUN")
  [[ ${RUN%/*} == "$B/runs" ]] || { echo "Run must be inside $B/runs" >&2; exit 2; }
  local dir
  for dir in config state cache data clips tokens pids logs; do
    [[ -d "$RUN/$dir" && ! -L "$RUN/$dir" ]] ||
      { echo "Expected a private run directory: $RUN/$dir" >&2; exit 2; }
  done
  export XDG_CONFIG_HOME="$RUN/config" XDG_STATE_HOME="$RUN/state" XDG_CACHE_HOME="$RUN/cache" XDG_DATA_HOME="$RUN/data"
  if [[ -f "$RUN/library" ]]; then
    [[ -d "$RUN/home" && ! -L "$RUN/home" ]] || { echo "Expected a private run home." >&2; exit 2; }
    export HOME="$RUN/home"
  fi
  RT=$(cat "$RUN/socket-dir" 2>/dev/null || true)
  SOCK=
  if [[ -n $RT ]]; then
    [[ $RT =~ ^/tmp/shadowless-test\.[a-zA-Z0-9]+$ && ! -L $RT && -O $RT && -d $RT ]] ||
      { echo "Invalid test socket directory: $RT" >&2; exit 2; }
    SOCK="$RT/core.sock"
  fi
}
req() { [[ -n $SOCK ]] && timeout 15 "$CORE" req "$SOCK" "$*"; }
pid_of() { cat "$RUN/pids/$1" 2>/dev/null || true; }
# A recorded PID must belong to this run, even if a later process uses the same executable.
ours() {
  local pid=$1 exe=$2 run_id
  [[ $pid =~ ^[1-9][0-9]*$ && $(readlink "/proc/$pid/exe" 2>/dev/null) == "$exe" ]] || return 1
  run_id=$(realpath -e -- "$RUN" 2>/dev/null) || return 1
  grep -zFx "SHADOWLESS_PHYSICAL_RUN=$run_id" "/proc/$pid/environ" >/dev/null 2>&1
}
# Engines started by this run's Core: this bundle's engine binary whose SHADOWLESS_GSR_PARENT_PID is our Core.
engines() {
  local core=$1 p
  [[ $core =~ ^[1-9][0-9]*$ ]] || return 0
  for p in /proc/[0-9]*; do
    ours "${p#/proc/}" "$ENGINE" || continue
    grep -zFx "SHADOWLESS_GSR_PARENT_PID=$core" "$p/environ" >/dev/null 2>&1 && echo "${p#/proc/}"
  done
  return 0
}
pretty() { if command -v python3 >/dev/null; then python3 -c 'import json,sys
t=sys.stdin.read()
try: print(json.dumps(json.loads(t), indent=1))
except ValueError: print(t)'; else cat; fi; }
# Keep the final Core state with the run's logs: the degradation history otherwise lives only in Core's memory.
snapshot() {
  local out; out="$RUN/logs/state-$(date +%Y%m%d-%H%M%S)-$1.txt"
  { echo "# $1 $(date -Is)"; req capture-state 2>&1; req audio-effective 2>&1; req caps 2>&1; } > "$out" 2>&1 || true
  echo "state saved: $out"
}
# Polite app close: SIGTERM (the app hides its window, releases the player and renderer, then exits; it bounds its own
# teardown to 5 s). SIGKILL only if it is still this bundle's app after 8 s.
stop_app() {
  local app; app=$(pid_of app)
  ours "$app" "$APP" || return 0
  kill -TERM "$app" 2>/dev/null || return 0
  for _ in $(seq 40); do ours "$app" "$APP" || { echo "app closed"; return 0; }; sleep 0.2; done
  if ours "$app" "$APP"; then echo "app did not close within 8 s: SIGKILL $app"; kill -KILL "$app" 2>/dev/null || true; fi
}
rss_mb() { awk '/^VmRSS/ {printf "%d", $2/1024}' "/proc/$1/status" 2>/dev/null || echo 0; }
alive_core() { ours "$(pid_of core)" "$CORE"; }

new_run() {
  RUN=$(mktemp -d "$B/runs/$(date +%Y%m%d-%H%M%S)-XXXXXXXX")
  mkdir -m 700 "$RUN"/{config,state,cache,data,clips,tokens,pids,logs,home}
}

# Copy (never move or edit) the owner's profile into the run. Clips stay in the run: output_root is dropped.
seed_owner() { # $1 = profile dir
  local src=$1 f
  [[ -d $src ]] || { echo "No profile folder: $src" >&2; exit 2; }
  for f in Shadowless.conf core-settings legacy-0.3-migration.json; do
    [[ -f $src/$f ]] && cp -- "$src/$f" "$RUN/config/$f"
  done
  [[ -f $RUN/config/Shadowless.conf ]] || { echo "No 0.3 Shadowless.conf in $src" >&2; exit 2; }
  # Without a 0.4 migration record a full migration would point output_root at the real 0.3 clips folder.
  [[ -f $RUN/config/legacy-0.3-migration.json ]] ||
    { echo "Owner runs need a profile already migrated by 0.4 (legacy-0.3-migration.json)." >&2; exit 2; }
  if [[ -f $RUN/config/core-settings ]]; then
    tr ' ' '\n' < "$RUN/config/core-settings" | grep -v '^output_root=' | paste -sd' ' > "$RUN/config/settings"
    rm -- "$RUN/config/core-settings"
  fi
  if [[ -f $RUN/config/legacy-0.3-migration.json ]]; then
    python3 -c 'import json,sys; p,s=sys.argv[1:]; d=json.load(open(p)); d["source"]=s; json.dump(d,open(p,"w"),indent=2)' \
      "$RUN/config/legacy-0.3-migration.json" "$RUN/config/Shadowless.conf"
  fi
  : > "$RUN/owner"
  sha256sum -- "$src"/* > "$RUN/source-profile.sha256" 2>/dev/null || true
  echo "owner profile copied from $src (source only read; checksums in source-profile.sha256)"
}

activate_run() {
  ln -sfnT -- "${RUN##*/}" "$B/runs/current"
  echo "run: $RUN"
}

require_idle() {
  if alive_core || ours "$(pid_of app)" "$APP" || [[ -n $(engines "$(pid_of core)") ]]; then
    echo "Stop the current test run with ./test.sh stop first." >&2
    exit 1
  fi
}

prepare_library() {
  local base="$HOME/.local/share/dev-artifacts/shadowless/e2e-capture"
  local source label prefix clip name original copied hash
  local -a clips measurements
  new_run
  if [[ $# == 0 ]]; then
    : > "$RUN/library-args"
    set -- "$base/2fa7fc5+0411-20261210-185118-all-gpu-final/clips" \
           "$base/2fa7fc5+0411-20261210-185535-all-cpu-final/clips"
  else
    printf '%s\0' "$@" > "$RUN/library-args"
  fi
  (
    shopt -s nullglob
    trap 'if [[ $? != 0 ]]; then rm -r -- "$RUN"; fi' EXIT
    for source in "$@"; do
      prefix=
      case "$source" in
        nvenc=*|x264=*) prefix=${source%%=*}; source=${source#*=} ;;
      esac
      source=$(realpath -e -- "$source")
      if [[ -d "$source/clips" ]]; then source="$source/clips"; fi
      label=${source##*/}
      if [[ $label == clips ]]; then label=${source%/*}; label=${label##*/}; fi
      if [[ -z $prefix ]]; then
        case "${label,,}" in
          *nvenc*|*gpu*) prefix=nvenc ;;
          *x264*|*cpu*) prefix=x264 ;;
          *) echo "Specify nvenc=DIR or x264=DIR for this source: $source" >&2; exit 2 ;;
        esac
      fi
      clips=("$source"/*.mp4)
      if [[ ${#clips[@]} == 0 ]]; then echo "No MP4s in $source" >&2; exit 2; fi
      for clip in "${clips[@]}"; do
        name="$prefix-${clip##*/}"
        if [[ ! -f $clip || -L $clip || -e "$RUN/clips/$name" ]]; then
          echo "Expected a regular source file and unique destination: $clip" >&2
          exit 2
        fi
        original=$(sha256sum < "$clip")
        cp --reflink=auto -- "$clip" "$RUN/clips/$name"
        # sha256sum handles spaces, backslashes and newlines in filenames.
        copied=$(cd "$RUN" && sha256sum -- "clips/$name")
        hash=${copied%% *}
        [[ ${hash#\\} == "${original%% *}" ]] || { echo "Checksum mismatch: $clip" >&2; exit 1; }
        printf '%s\n' "$copied" >> "$RUN/MANIFEST.txt"
      done
      measurements=("${source%/*}"/measurements/*.json)
      if [[ ${#measurements[@]} -gt 0 ]]; then
        mkdir -p "$RUN/measurements/$prefix"
        cp -- "${measurements[@]}" "$RUN/measurements/$prefix/"
      fi
    done
    touch "$RUN/library"
  )
}

same_library_args() {
  if [[ $# == 0 ]]; then
    [[ -f "$RUN/library-args" && ! -s "$RUN/library-args" ]]
  else
    printf '%s\0' "$@" | cmp -s - "$RUN/library-args"
  fi
}

start_core() { # $1 = mock | gsr
  local backend=$1 pid
  isolate
  if [[ -f "$RUN/library" && $backend != mock ]]; then
    echo "Library runs use mock Core. Use ./test.sh new before starting a capture run." >&2
    return 1
  fi
  if alive_core; then echo "Test Core already running (pid $(pid_of core))."; return; fi
  [[ -x $CORE ]] || { echo "Missing bundle binary: $CORE" >&2; return 1; }
  # A short, private path also works for bundles whose absolute path exceeds AF_UNIX limits.
  if [[ -z $RT ]]; then
    RT=$(mktemp -d /tmp/shadowless-test.XXXXXXXX)
    printf '%s\n' "$RT" > "$RUN/socket-dir"
    SOCK="$RT/core.sock"
  elif [[ -e $SOCK || -e $SOCK.overlay ]]; then
    echo "Test socket still exists. Run ./test.sh stop first." >&2
    return 1
  fi
  local args=(serve "$SOCK" --backend "$backend" --clips-dir "$RUN/clips" --settings-file "$RUN/config/settings")
  # Owner runs: Core migrates the run's copy (needs a production-profile Core); a separate shortcut id never
  # competes with an installed Shadowless.
  if [[ -f "$RUN/owner" ]]; then
    args+=(--legacy-config "$RUN/config/Shadowless.conf" --shortcuts-app io.github.zefth051.ShadowlessPhysicalTest)
  fi
  if [[ $backend == gsr ]]; then args+=(--gsr-bin "$ENGINE" --token-dir "$RUN/tokens"); fi
  SHADOWLESS_PHYSICAL_RUN="$RUN" setsid "$CORE" "${args[@]}" > "$RUN/logs/core.log" 2>&1 < /dev/null 9>&- &
  pid=$!
  echo "$pid" > "$RUN/pids/core"
  for _ in $(seq 50); do
    if [[ -S $SOCK ]] && req caps >/dev/null 2>&1; then break; fi
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.2
  done
  alive_core && req caps >/dev/null || { echo "Core did not answer; see $RUN/logs/core.log" >&2; return 1; }
  if [[ ! -f "$RUN/library" && ! -f "$RUN/owner" ]]; then
    req set audio_routing dynamic >/dev/null; req set mic on >/dev/null; req set system_audio on >/dev/null
  fi
  if [[ -f "$RUN/owner" ]]; then grep -m1 -E 'migrat|legacy' "$RUN/logs/core.log" || true; fi
  echo "core: pid $pid ($backend)  socket $SOCK"
}

open_ui() {
  isolate
  if ours "$(pid_of app)" "$APP"; then echo "App already open (pid $(pid_of app))."; return; fi
  [[ -x $APP && -n $SOCK ]] && alive_core || { echo "Need a bundle app binary and a running test Core." >&2; return 1; }
  if [[ -f "$RUN/library" ]]; then export SHADOWLESS_DEBUG_PAGE=library; fi
  SHADOWLESS_PHYSICAL_RUN="$RUN" setsid "$APP" --core "$SOCK" --clips-dir "$RUN/clips" > "$RUN/logs/app.log" 2>&1 < /dev/null 9>&- &
  echo $! > "$RUN/pids/app"
  sleep 0.2
  ours "$(pid_of app)" "$APP" || { echo "App did not start; see $RUN/logs/app.log" >&2; return 1; }
  echo "app: pid $(pid_of app)"
}

status() {
  isolate
  local core; core=$(pid_of core)
  if alive_core; then
    echo "core   pid $core  rss $(rss_mb "$core") MB"
    for e in $(engines "$core"); do echo "engine pid $e  rss $(rss_mb "$e") MB"; done
    ours "$(pid_of app)" "$APP" && echo "app    pid $(pid_of app)  rss $(rss_mb "$(pid_of app)") MB"
    echo "capture: $(req capture-state 2>&1 | cut -c1-200)"
    # Full state, including the degradation history (failed apps and reasons) and clip-layout issues.
    req audio-effective 2>&1 | sed 's/^audio-effective //' | pretty
    echo "engine log (last 15 lines of $RUN/logs/core.log):"; grep -E 'engine-|capture-command' "$RUN/logs/core.log" | tail -15 || true
  else
    echo "test Core not running"
  fi
  df -h "$B" | tail -1 | awk '{print "disk free: " $4}'
}

watch_loop() {
  local limit=${1:-2048}
  isolate
  echo "watching (limit ${limit} MB per process; Ctrl+C stops watching, not the instance)"
  while alive_core; do
    local core; core=$(pid_of core); local worst; worst=$(rss_mb "$core")
    for e in $(engines "$core"); do local r; r=$(rss_mb "$e"); [ "$r" -gt "$worst" ] && worst=$r; done
    printf '%s  max rss %s MB  %s\n' "$(date +%T)" "$worst" "$(req capture-state 2>&1 | cut -c1-120)"
    if [ "$worst" -gt "$limit" ]; then
      echo "memory limit exceeded: stopping the test instance"
      exec 9>"$B/runs/.lock"
      flock 9
      stop_all
      return
    fi
    sleep 5
  done
  echo "test Core is not running"
}

# Graceful stop, then escalation, touching only this run's processes:
#  1. `stop` (finalize the capture), up to 60 s for finalization;  2. `quit`, 20 s;
#  3. SIGTERM to Core (its engine follows its parent), 10 s;  4. SIGINT then SIGKILL to this run's engine(s) and Core.
# A recording cut by step 3-4 is kept in the spool and is listed by `./test.sh req recovery list` after a restart.
stop_all() {
  [[ -d $RUN ]] || return 0
  isolate
  local core e; core=$(pid_of core)
  if [[ -f "$RUN/library" ]]; then stop_app; fi
  if alive_core; then
    if [[ ! -f "$RUN/library" ]]; then
      snapshot before-stop
      req stop >/dev/null 2>&1 || true
      for _ in $(seq 60); do req capture-state 2>/dev/null | grep -q 'stopped' && break; sleep 1; done
      snapshot after-stop
    fi
    req quit >/dev/null 2>&1 || true
    for _ in $(seq 20); do alive_core || break; sleep 1; done
    if alive_core; then echo "Core did not quit: SIGTERM $core"; kill -TERM "$core" 2>/dev/null || true; for _ in $(seq 10); do alive_core || break; sleep 1; done; fi
    if alive_core; then echo "Core: SIGKILL $core"; kill -KILL "$core" 2>/dev/null || true; fi
  fi
  if [[ -n $(engines "$core") ]]; then
    for e in $(engines "$core"); do echo "engine $e still running: SIGINT"; kill -INT "$e" 2>/dev/null || true; done
    sleep 3
    for e in $(engines "$core"); do echo "engine $e: SIGKILL"; kill -KILL "$e" 2>/dev/null || true; done
  fi
  stop_app
  for _ in $(seq 20); do
    if ! alive_core && ! ours "$(pid_of app)" "$APP" && [[ -z $(engines "$core") ]]; then break; fi
    sleep 0.1
  done
  if alive_core || ours "$(pid_of app)" "$APP" || [[ -n $(engines "$core") ]]; then
    echo "A test process is still running." >&2
    return 1
  fi
  if [[ -n $RT ]]; then
    rm -f -- "$SOCK" "$SOCK.overlay" && rmdir -- "$RT" && rm -- "$RUN/socket-dir" || return 1
  fi
  rm -f -- "$RUN/pids/core" "$RUN/pids/app"
  echo "stopped: no test Core, app or engine left"
}

main() {
  case "${1:-}" in
    new|owner|library|dryrun|start|ui|close-ui|stop)
      [[ ! -L "$B/runs" ]] || { echo "Refusing a symlinked runs directory." >&2; exit 2; }
      mkdir -p -m 700 "$B/runs"
      exec 9>"$B/runs/.lock"
      flock 9
      ;;
  esac
  case "${1:-}" in
  new) require_idle; new_run; activate_run ;;
  owner) require_idle; new_run; seed_owner "${2:-$HOME/.config/Shadowless}"; activate_run ;;
  library)
    shift
    if [[ ${1:-} == --prepare ]]; then
      shift
      prepare_library "$@"
      printf '%s\n' "$RUN"
    elif [[ -f "$RUN/library" ]] && alive_core && same_library_args "$@"; then
      open_ui
    else
      require_idle
      [[ -x $APP && -x $CORE ]] || { echo "Need bin/shadowless-app and bin/shadowless-core." >&2; exit 1; }
      prepare_library "$@"
      activate_run
      if ! start_core mock || ! open_ui; then stop_all; exit 1; fi
    fi
    ;;
  dryrun) start_core mock ;;
  start) start_core gsr; open_ui ;;
  ui) open_ui ;;
  close-ui) isolate; stop_app ;;
  req) shift; isolate; req "$@" ;;
  status) status ;;
  watch) shift; watch_loop "${1:-2048}" ;;
  stop) stop_all ;;
  logs) isolate; tail -n 50 -F "$RUN/logs/core.log" "$RUN/logs/app.log" ;;
  *) sed -n '/^#   \.\/test\.sh /p' "$B/test.sh"; exit 2 ;;
  esac
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then main "$@"; fi
