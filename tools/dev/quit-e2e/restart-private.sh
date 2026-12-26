#!/bin/bash
# Restart ONLY this scenario's private Core + app (same settings file, default launch folder). usage: restart-private.sh <work-dir> <worktree>
# Processes are selected by the private work-dir path in their command line, never by name, so nothing outside the scenario can match.
W=$1; U=$2
for d in /proc/[0-9]*; do
  c=$(tr '\0' ' ' < "$d/cmdline" 2>/dev/null) || continue
  case $c in *"$W/sock/core.sock"*) kill "${d#/proc/}" 2>/dev/null;; esac
done
sleep 2
"$U/target/debug/shadowless-core-proto" serve "$W/sock/core.sock" --clips-dir "$W/clips" --settings-file "$W/settings-ui" >> "$W/core2.log" 2>&1 &
sleep 1.5
SHADOWLESS_DEBUG_PAGE=dashboard SHADOWLESS_LANG=en setsid "$U/apps/shadowless-app/target/debug/shadowless-app" --core "$W/sock/core.sock" --clips-dir "$W/clips" --layer --resident >> "$W/app.log" 2>&1 &
sleep 1
