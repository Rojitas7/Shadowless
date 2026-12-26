#!/usr/bin/env bash
# Run from a physical-test bundle. All input goes through a fresh agent-gui session.
set -euo pipefail
B=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
for tool in agent-gui ffprobe ffmpeg jq magick rg; do
  command -v "$tool" >/dev/null || { echo "Missing dependency: $tool" >&2; exit 2; }
done
RUN=$("$B/test.sh" library --prepare "$@")
V="$RUN/verify"
mkdir -m 700 "$V"
report="$V/REPORT.md"
app_log="$RUN/logs/app.log"
printf '# Shadowless library verification\n\nRun `%s`\n\n' "${RUN##*/}" > "$report"
printf '| Check | Result | Evidence |\n| --- | --- | --- |\n' >> "$report"
echo "Report: $report"

# Use a dedicated desktop so cleanup never closes another agent-gui session.
export AGENT_GUI_SESSION=slv$(tr -d '-' < /proc/sys/kernel/random/uuid | cut -c1-12)
export AGENT_GUI_RES=1920x1080 AGENT_GUI_AUDIO=1
# agent-gui must manage its user service from the host runtime, even if invoked
# by a shell inside another private desktop.
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
unset DBUS_SESSION_BUS_ADDRESS
gui() { agent-gui "$@"; }
failed=0
result() {
  printf '| %s | **%s** | %s |\n' "$1" "$2" "$3" >> "$report"
  if [[ $2 == FAIL ]]; then failed=1; fi
}
shot() {
  local out path
  out=$(gui screenshot -w '^.*Shadowless' --max 1920 --force) || return 1
  # The CLI prints "<absolute file path>.png <dimensions>".
  path=${out%.png *}.png
  [[ -f $path ]] && cp -- "$path" "$V/$1.png"
}
evidence() {
  if shot "$1"; then printf '[Screenshot](%s.png)' "$1"; else printf 'Screenshot unavailable'; fi
}
cleanup() {
  local rc=$?
  trap - EXIT
  if [[ ${session_started:-0} == 1 ]]; then
    # Let the supervisor run test.sh's orderly shutdown before stopping sway.
    touch "$V/stop"
    for _ in $(seq 80); do
      [[ -f "$V/stopped" || ! -f "$V/started" ]] && break
      sleep 0.25
    done
    if ! gui stop --purge > "$V/agent-gui-stop.log" 2>&1 ||
       rg -Fq 'still active:' "$V/agent-gui-stop.log"; then
      result 'Session cleanup' FAIL '[agent-gui log](agent-gui-stop.log)'
    elif [[ -f "$V/started" && ! -f "$V/stopped" ]]; then
      result 'Graceful app and Core shutdown' FAIL 'The supervisor did not acknowledge shutdown before agent-gui cleanup.'
    elif [[ -f "$V/stopped" ]]; then
      result 'Graceful app and Core shutdown' PASS '[Shutdown log](../logs/shutdown.log)'
    fi
  fi
  if [[ $rc != 0 ]]; then result 'Harness exit' FAIL "Exit $rc. See the linked logs for the last completed step."; fi
  if [[ $failed == 1 ]]; then exit 1; fi
}
trap cleanup EXIT
trap 'exit 130' INT TERM

session_started=1
if ! gui run -n shadowless-library -t 900 --wait 30 \
  -e XDG_CURRENT_DESKTOP=Hyprland -e SHADOWLESS_LANG=en -e SHADOWLESS_TRACE_PLAYER=1 \
  -- bash -c '
    source "$1"
    RUN="$2"
    # agent-gui may continue if private audio startup failed. Refuse to launch
    # in that case so no player backend can fall back to the real server.
    [[ "$XDG_RUNTIME_DIR" == */agent-gui/slv*/xdg &&
       "${WAYLAND_DISPLAY:-}" == "$XDG_RUNTIME_DIR"/wayland-* &&
       "${PIPEWIRE_REMOTE:-}" == "$XDG_RUNTIME_DIR/pipewire-0" &&
       "${PULSE_SERVER:-}" == "unix:$XDG_RUNTIME_DIR/pulse/native" &&
       -S "$PIPEWIRE_REMOTE" && -S "$XDG_RUNTIME_DIR/pulse/native" &&
       -r "${ALSA_CONFIG_PATH:-}" ]] || exit 2
    trap '\''if stop_all >> "$RUN/logs/shutdown.log" 2>&1; then touch "$RUN/verify/stopped"; fi'\'' EXIT
    trap '\''exit 130'\'' INT TERM
    touch "$RUN/verify/started"
    start_core mock
    open_ui
    while ours "$(pid_of app)" "$APP" && [[ ! -e "$RUN/verify/stop" ]]; do sleep 0.25; done
  ' bash "$B/test.sh" "$RUN" > "$V/agent-gui-run.log" 2>&1; then
  gui logs shadowless-library > "$V/supervisor.log" 2>&1 || true
  result 'Private mock Core and Shadowless window' FAIL '[Launch](agent-gui-run.log), [supervisor](supervisor.log), [Core](../logs/core.log), [app](../logs/app.log)'
  result 'UI checks and exports' MANUAL 'Startup failed before the real app could be driven.'
  exit 1
fi

socket="$(cat "$RUN/socket-dir")/core.sock"
gui windows --json > "$V/windows.json"
gui audio status --verify > "$V/private-audio.txt"
if ! jq -e 'any(.[]; .title == "Shadowless" and .w == 1920 and .h == 1080 and .x == 0 and .y == 0)' "$V/windows.json" >/dev/null ||
   ! rg -q 'audio=up .*physical_nodes=0' "$V/private-audio.txt" ||
   ! timeout 10 "$B/bin/shadowless-core" req "$socket" caps > "$V/core-caps.txt" ||
   ! rg -q '^caps ' "$V/core-caps.txt"; then
  result 'Private mock Core and Shadowless window' FAIL "[Window geometry](windows.json), [audio](private-audio.txt), $(evidence startup)"
  exit 1
fi
result 'Private mock Core and Shadowless window' PASS "[Audio isolation](private-audio.txt), [Core IPC](core-caps.txt), $(evidence library)"

# Slint builds without accessibility expose no AT-SPI tree. Attempt semantic
# actions first and use the same real-input approach as vinput/ui-session.sh.
# Fallback points are for the 1920x1080, scale-1 English layout.
inspect() { gui inspect --force find -a shadowless -d 25 "$@"; }
inspect -l 30 > "$V/accessibility.txt" 2>&1 || true
a11y=0
if rg -qi '^[^ ]+:[0-9.]+ ' "$V/accessibility.txt"; then a11y=1; fi
node() {
  [[ $a11y == 1 ]] || return 1
  inspect -n "$1" -l 30 -b | awk -v idx="${2:-1}" '
    /^[^ ]+:[0-9.]+ / && !/\[disabled\]/ { count++; if (count == idx) line = $0 }
    END { if (line == "") exit 1; print line }
  '
}
act() {
  local line reply
  line=$(node "$1" "${2:-1}") || return 1
  reply=$(gui inspect act "${line%% *}") || return 1
  [[ $reply == 'ok '* ]]
}
click() { gui click "$@" >/dev/null; }
press() { gui key F24 "$@" >/dev/null; }
button() { act "$1" || click "$2" "$3"; }
set_search() {
  # Typing through the real field emits Slint's edited callback.
  click 460 218 && press ctrl+a && gui type "$1" >/dev/null
}
wait_for() {
  local seconds=$1 end
  shift
  end=$((SECONDS + seconds))
  until "$@"; do
    ((SECONDS < end)) || return 1
    sleep 0.25
  done
}
after() { tail -n "+$(( $1 + 1 ))" "$app_log"; }
loaded() { after "$1" | rg -Fx "player: load $2" >/dev/null; }
trace() {
  after "$1" | awk -v page="$2" -v paused="$3" -v clip="$4" '
    /^player-trace / && index($0,"page=" page " ") && index($0,"/" clip "\"") && index($0,"paused=" paused " ") {
      for (i=1;i<=NF;i++) if ($i ~ /^time-pos=/) { sub(/^time-pos=/,"",$i); print $i }
    }
  '
}
playing() {
  trace "$1" player false "$2" | awk 'NR == 1 { start=$1 } $1-start >= 0.4 { moved=1 } END {exit !moved}'
}
paused_at() {
  trace "$1" player true "$2" | awk 'END {if (!NR) exit 1; print $1}'
}

shopt -s nullglob
clips=("$RUN"/clips/*.mp4)
if [[ ${#clips[@]} == 16 ]]; then
  result 'Staged corpus size' PASS '16 input copies in [MANIFEST.txt](../MANIFEST.txt).'
else
  result 'Staged corpus size' FAIL "Expected 16, found ${#clips[@]}."
fi
listed=0 tracks_ok=0 measured=0
for clip in "${clips[@]}"; do
  name=${clip##*/}
  prefix=${name%%-*}
  probe="$V/$name.ffprobe.json"
  if ffprobe -v error -show_streams -show_format -of json "$clip" > "$probe"; then
    actual=$(jq -c '[.streams[] | select(.codec_type=="audio") | (.tags.title // .tags.name // .tags.handler_name // "")]' "$probe")
    measurements=("$RUN/measurements/$prefix"/*.json)
    if (("${#measurements[@]}")); then
      expected=$(jq -sc --arg clip "clips/${name#*-}" \
        '[.[].attempts[]? | select(.observed.clip == $clip) | .audio.titles | select(type == "array")][0]' "${measurements[@]}")
      if [[ $expected != null ]]; then
        measured=$((measured + 1))
        if [[ $actual == "$expected" ]]; then tracks_ok=$((tracks_ok + 1)); fi
        printf '%s\texpected=%s\tactual=%s\n' "$name" "$expected" "$actual" >> "$V/input-audio.tsv"
      fi
    fi
  fi

  offset=$(wc -l < "$app_log")
  if set_search "$name"; then
    sleep 0.8
    shot "library-$name" || true
    if button '^Open$' 1468 286 && wait_for 6 loaded "$offset" "$name"; then
      listed=$((listed + 1))
      # The source clips are 16:9, framed by PlayerPage. Escape hides the
      # app, so use the visible Back button to return to the library.
      button '^Back$' 278 144 || true
      sleep 0.3
    else
      shot "open-failed-$name" || true
      # Try the same Back button if a different clip opened.
      if after "$offset" | rg '^player: load ' >/dev/null; then button '^Back$' 278 144 || true; fi
    fi
  fi
done
if [[ $listed == 16 && ${#clips[@]} == 16 ]]; then
  result 'Clip browser' PASS 'Each search row opened its matching file. [App trace](../logs/app.log) and library-*.png.'
else
  result 'Clip browser' FAIL "$listed of ${#clips[@]} input files opened through the browser. [App trace](../logs/app.log) and library-*.png."
fi
result 'Thumbnails' MANUAL 'Inspect each library-*.png for a picture in the filtered row. The image has no accessible state.'
if [[ $measured == 16 && $tracks_ok == 16 ]]; then
  result 'Input audio titles' PASS 'ffprobe matches all capture measurements. [Title comparisons](input-audio.tsv)'
elif [[ $measured != "$tracks_ok" ]]; then
  result 'Input audio titles' FAIL "$tracks_ok of $measured measured clips match. [Title comparisons](input-audio.tsv)"
else
  result 'Input audio titles' MANUAL "Matched $tracks_ok measurement records. A full oracle requires the two original measurement directories."
fi

# Use one known multi-track clip for playback, mixing and exports.
sample=nvenc-01-instant-replay.mp4
if [[ ! -f "$RUN/clips/$sample" ]]; then
  result 'Playback, mixer, editor and exports' MANUAL "The calibrated test clip $sample is missing."
  exit "$failed"
fi
set_search "$sample"
sleep 0.4
offset=$(wc -l < "$app_log")
button '^Open$' 1468 286
if wait_for 12 playing "$offset" "$sample"; then
  result 'Playback advances' PASS "[Player trace](../logs/app.log), $(evidence playback)"
else
  result 'Playback advances' FAIL "[Player trace](../logs/app.log), $(evidence playback)"
fi
offset=$(wc -l < "$app_log")
if act '^Pause$' || press space; then
  sleep 1
  before=$(paused_at "$offset" "$sample" || true)
  offset=$(wc -l < "$app_log")
  # The player FocusScope seeks five seconds on Right/Left.
  direction=Right
  if awk -v t="$before" 'BEGIN {exit !(t>=6)}'; then direction=Left; fi
  press "$direction"
  sleep 1
  position=$(paused_at "$offset" "$sample" || true)
  if [[ -n $before && -n $position ]] &&
     awk -v a="$before" -v b="$position" 'BEGIN {d=b-a; exit !(d>2 || d< -2)}'; then
    result 'Seek while paused' PASS "Position moved from ${before}s to ${position}s. $(evidence seek)"
  else
    result 'Seek while paused' FAIL "No confirmed position change. [Player trace](../logs/app.log), $(evidence seek)"
  fi
fi

# The sample's PC group contains Music, Chat and Game. PC (other) is its
# own group. Expand PC (other) first so both stages fit in the screenshots.
button '^Audio mixer$' 1532 926
button '^Expand PC \(other\)$' 1188 798
shot mixer-pc-other || true
button '^Expand PC$' 1188 726
sleep 0.4
shot mixer-tracks || true
inspect -n '^(Collapse PC|[1-4] · )' > "$V/mixer-tree.txt" 2>&1 || true
if rg -F 'Collapse PC"' "$V/mixer-tree.txt" >/dev/null &&
   rg -F 'Collapse PC (other)"' "$V/mixer-tree.txt" >/dev/null; then
  result 'Audio groups' PASS 'Both PC groups expanded. [UI tree](mixer-tree.txt), [screenshot](mixer-tracks.png)'
else
  result 'Audio groups' MANUAL 'Check [PC (other)](mixer-pc-other.png) and [PC](mixer-tracks.png) for expanded groups.'
fi
if rg -F '1 · PC (other)"' "$V/mixer-tree.txt" >/dev/null &&
   rg -F '2 · Music"' "$V/mixer-tree.txt" >/dev/null &&
   rg -F '3 · Chat"' "$V/mixer-tree.txt" >/dev/null &&
   rg -F '4 · Game"' "$V/mixer-tree.txt" >/dev/null; then
  result 'Independent track titles in player' PASS '[UI tree](mixer-tree.txt), [screenshot](mixer-tracks.png)'
else
  result 'Independent track titles in player' MANUAL 'Check track labels in [PC (other)](mixer-pc-other.png) and [PC](mixer-tracks.png) against the [capture measurements](input-audio.tsv).'
fi
# The first track under PC is Music. Use its control bounds when exposed.
mixer_button() {
  local line target row
  target=$(node '^2 · Music$' || true)
  if [[ $target =~ @([0-9]+),([0-9]+)\ ([0-9]+)x([0-9]+) ]]; then
    row=$((BASH_REMATCH[2] + BASH_REMATCH[4] / 2))
    line=$(inspect -n "$1" -l 30 -b | awk -v row="$row" '
      match($0, /@[0-9]+,[0-9]+ [0-9]+x[0-9]+/) {
        split(substr($0,RSTART+1,RLENGTH-1), b, /[, x]/)
        if (b[2] <= row && row < b[2]+b[4]) path=$1
      }
      END {print path}
    ')
    if [[ -n $line ]] && [[ $(gui inspect act "$line") == 'ok '* ]]; then return 0; fi
  fi
  click "$2" 710
}
patch_hash() {
  magick "$V/$1.png" -crop "$2" +repage rgba:- 2>/dev/null | sha256sum
}
for action in mute solo gain; do
  case "$action" in
    mute)  mixer_button '^Mute$' 1433; area=24x22+1422+699 ;;
    solo)  mixer_button '^Solo$' 1490; area=40x22+1456+699 ;;
    gain)  mixer_button '^Raise volume$' 1642; area=38x22+1567+699 ;;
  esac
  gui move 960 60 >/dev/null
  sleep 0.4
  image=$(evidence "mixer-$action")
  case "$action" in
    mute)  mixer_button '^Unmute$' 1433 ;;
    solo)  mixer_button '^Solo$' 1490 ;;
    gain)  mixer_button '^Lower volume$' 1545 ;;
  esac
  gui move 960 60 >/dev/null
  sleep 0.4
  if shot "mixer-$action-reset" &&
     baseline=$(patch_hash mixer-tracks "$area") &&
     changed=$(patch_hash "mixer-$action" "$area") &&
     reset=$(patch_hash "mixer-$action-reset" "$area") &&
     [[ $baseline != "$changed" && $baseline == "$reset" ]]; then
    result "Mixer $action UI state" PASS "The control changed and returned to its original state. $image, [reset](mixer-$action-reset.png)"
  else
    result "Mixer $action UI state" MANUAL "Inspect the row state in $image against [baseline](mixer-tracks.png)."
  fi
done
result 'Audible mixer effect' MANUAL 'Verify by listening. The harness checks visible controls and does not record audio.'

offset=$(wc -l < "$app_log")
button '^Quick Edit$' 1580 145
editor_ready() {
  after "$offset" | awk -v clip="$sample" '
    /^player-trace / && index($0,"page=editor ") && index($0,"/" clip "\"") && /preview=Ready/ {ready=1}
    END {exit !ready}
  '
}
if ! wait_for 15 editor_ready; then
  result 'Quick Editor' FAIL "[App trace](../logs/app.log), $(evidence editor)"
  result 'Waveforms, trim and exports' MANUAL 'The editor preview did not become ready.'
  exit 1
fi
result 'Quick Editor opens' PASS "[App trace](../logs/app.log), $(evidence editor)"

# Shorten the right end to about 60%, preserving the initial keyframe.
# These are the Timeline's handle coordinates in the fixed private window.
gui drag 1700 928 1170 928 >/dev/null
shot trim || true

metadata="$V/$sample.ffprobe.json"
duration=$(jq -er '.format.duration | tonumber' "$metadata")
if ! jq -e '[.streams[] | select(.codec_type=="audio") | (.tags.title // .tags.name // .tags.handler_name // "")]
  == ["PC (other)","Music","Chat","Game"] and (.format.tags.shadowless_audio_layout | startswith("v1;G:pc,PC,i;G:pc-other,"))' "$metadata" >/dev/null; then
  result 'Trim and export layouts' MANUAL 'The calibrated sample needs its original audio layout and four named tracks.'
  exit "$failed"
fi

save_as_new() {
  local label=$1 y
  if ! button '^Save changes…$' 1649 151; then return 1; fi
  sleep 0.75
  shot "$label-dialog" || return 1
  if act '^Save as new video$'; then return 0; fi
  # Find the enabled lavender button within the rightmost half of the
  # dialog. Only this half can contain Save as new video.
  y=$(magick "$V/$label-dialog.png" -crop 132x180+1010+510 +repage -depth 8 txt:- |
    awk '$3=="#B69AF7" || $3=="#C8B2FA" {split($1,p,","); sub(/:$/,"",p[2]); pixels[p[2]]++}
      END {for (i=0;i<180;i++) if (pixels[i]>105) {sum+=i; n++}
           if (n<8) exit 1; printf "%d\n",510+sum/n}') || return 1
  click 1075 "$y"
}
declare -A seen=()
find_export() {
  local file
  export_file=
  for file in "$RUN/clips/${sample%.mp4}"_trimmed*.mp4; do
    if [[ -z ${seen[$file]:-} && -f $file && ! -L $file ]]; then
      export_file=$file
      return 0
    fi
  done
  return 1
}
verify_export() {
  local label=$1 expected=$2 streams decode metadata_status decode_status trim_note summary
  if ! save_as_new "$label" || ! wait_for 90 find_export; then
    result "Export $label" FAIL "No new output after using Save as new. $(evidence "$label-failed"), [Core log](../logs/core.log)"
    return
  fi
  seen["$export_file"]=1
  streams="$V/$label.ffprobe.json"
  decode="$V/$label.decode.txt"
  metadata_status=FAIL
  decode_status=FAIL
  if ffprobe -v error -show_format -show_streams -of json "$export_file" > "$streams" 2> "$V/$label.ffprobe.stderr" &&
     jq -e --argjson titles "$expected" '
       ([.streams[] | select(.codec_type == "video")] | length) == 1 and
       ([.streams[] | select(.codec_type == "audio") | (.tags.title // .tags.name // .tags.handler_name // "")] == $titles) and
       (.streams | length == (1 + ($titles | length)))' "$streams" >/dev/null; then
    metadata_status=PASS
  fi
  if timeout 90 ffmpeg -nostdin -v error -xerror -i "$export_file" -map 0:v -map 0:a -f null - > "$decode" 2>&1; then
    echo 'All video and audio streams decoded successfully.' >> "$decode"
    decode_status=PASS
  fi
  trim_note=$(jq -er --argjson input "$duration" '
    (.format.duration | tonumber) as $d | select($d >= $input * 0.5 and $d <= $input * 0.7) | $d' "$streams" 2>/dev/null) || trim_note=
  if [[ -n $trim_note ]]; then
    result "Trim in $label export" PASS "${duration}s → ${trim_note}s. [Timeline](trim.png), [output probe]($label.ffprobe.json)"
  else
    result "Trim in $label export" FAIL "Output duration outside 50–70% of source. [Timeline](trim.png), [output probe]($label.ffprobe.json)"
  fi
  summary=$(jq -r '
    "\(.streams | length) streams. Audio titles: \([.streams[] | select(.codec_type == "audio")
      | (.tags.title // .tags.name // .tags.handler_name // "(untitled)")] | join(", "))."' "$streams") || summary='Probe unavailable.'
  result "Export $label streams and titles" "$metadata_status" "$summary [Output](../clips/${export_file##*/}), [ffprobe]($label.ffprobe.json), [$label save dialog]($label-dialog.png), $(evidence "$label-output")"
  result "Export $label decode" "$decode_status" "[FFmpeg decode]($label.decode.txt)"
}

verify_export all '["PC (other)","Music","Chat","Game"]'

# Open the Audio popup, expand PC, and drop Chat and Game. Restore them
# after the subset before switching to the single mix of all four streams.
button '^Audio ▾$' 1469 151
sleep 0.4
button '^Expand PC$' 1290 383
toggle_chat() { button '^Chat$' 1320 447; }
toggle_game() { button '^Game$' 1320 477; }
toggle_chat
toggle_game
shot subset-selection || true
button '^Audio ▴$' 1469 151
verify_export subset '["PC (other)","Music"]'
button '^Audio ▾$' 1469 151
sleep 0.4
toggle_chat
toggle_game
button '^Merge to one track$' 1643 304
shot mixdown-selection || true
button '^Audio ▴$' 1469 151
verify_export mixdown '["Mix"]'

button '^Show audio tracks$' 1627 875
sleep 2
result 'Waveforms' MANUAL "Inspect the visible audio lanes in $(evidence waveforms). Images have no accessible state."

if (cd "$RUN" && sha256sum --strict -c MANIFEST.txt) > "$V/checksums.txt" 2>&1; then
  result 'Input copies preserved' PASS '[Manifest recheck](checksums.txt)'
else
  result 'Input copies preserved' FAIL '[Manifest recheck](checksums.txt)'
fi
exit "$failed"
