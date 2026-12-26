#!/bin/bash
# GSR 6.2.1 application-audio capability tests (audio-only mp3, single track, inside session.sh). Prints one RESULT line per test.
cd /work
APP=/lab/app.sh
tones() { python3 /lab/freqs.py "$1" 0 "${2:-0}" "${3:-}" | python3 -c 'import json,sys; d=json.load(sys.stdin); print(" ".join(d["present"]) or "-", "(%.1fs)"%d["seconds"])'; }
rec() { local secs=$1 out=$2; shift 2; timeout -s INT "$secs" gpu-screen-recorder "$@" -o "$out" >"$out.log" 2>&1; }
res() { echo "RESULT $1: $2"; }
stop_apps() { pkill -f "ffmpeg -v error -re" 2>/dev/null; sleep 0.5; }

echo "== A. track limit (argument parsing; no capture)"
for n in 6 7 8 9 16; do args=(); for i in $(seq $n); do args+=(-a "name:T$i|app:Nothing$i"); done
  timeout -s INT 3 gpu-screen-recorder "${args[@]}" -o lim.mkv >lim$n.log 2>&1; res "tracks=$n" "rc=$? $(tr '\n' ' ' <lim$n.log | cut -c1-150)"; done

echo "== B. app selection semantics (3 apps playing: Discord 440, Spotify 660, Celeste 880)"
$APP Discord 440 & $APP Spotify 660 & $APP Celeste 880 & sleep 2.5
res "list-application-audio" "$(gpu-screen-recorder --list-application-audio | tr '\n' ',')"
rec 4 b1.mp3 -a "app:Discord";            res "app:Discord" "$(tones b1.mp3)"
rec 4 b2.mp3 -a "app-inverse:Discord";    res "app-inverse:Discord" "$(tones b2.mp3)"
rec 4 b3.mp3 -a "app:discord|app:SPOTIFY"; res "app:discord|app:SPOTIFY (case-insensitive merge)" "$(tones b3.mp3)"
rec 4 b4.mp3 -a "default_output";         res "default_output" "$(tones b4.mp3)"
rec 4 b5.mp3 -a "app-inverse:Discord|app-inverse:Spotify"; res "app-inverse:Discord|app-inverse:Spotify" "$(tones b5.mp3)"
rec 4 b6.mp3 -a "app:Discord|app-inverse:Spotify"; res "mixing app: and app-inverse: in ONE track" "rc=$? $(tr '\n' ' ' <b6.mp3.log | cut -c1-140)"
rec 4 b7.mp3 -a "app:Discord|device:lab_mic"; res "app:Discord|device:lab_mic" "$(tones b7.mp3)"
stop_apps

echo "== C. explicit output device (Discord+Spotify on lab_output, Celeste on lab_headset)"
$APP Discord 440 & $APP Spotify 660 & PULSE_SINK=lab_headset $APP Celeste 880 & sleep 2.5
rec 4 c1.mp3 -a "device:lab_output.monitor"; res "device:lab_output.monitor" "$(tones c1.mp3)"
rec 4 c2.mp3 -a "device:lab_headset.monitor"; res "device:lab_headset.monitor" "$(tones c2.mp3)"
rec 4 c3.mp3 -a "app-inverse:Discord";        res "app-inverse:Discord (apps on BOTH devices)" "$(tones c3.mp3)"
rec 4 c4.mp3 -a "app:Celeste";                res "app:Celeste (app on the non-default device)" "$(tones c4.mp3)"
stop_apps

echo "== D. late start / disappearance / reconnection (1 s windows)"
( sleep 3; $APP Celeste 880 5 ) & rec 9 d1.mp3 -a "app:Celeste"
wait; for s in 0 2 4 6 8; do echo "  d1 late-start window ${s}s: $(tones d1.mp3 $s 1)"; done
( $APP Discord 440 3; sleep 3; $APP Discord 440 3 ) & sleep 0.3; rec 9 d2.mp3 -a "app:Discord"
wait; for s in 1 4 7; do echo "  d2 gap/reconnect window ${s}s: $(tones d2.mp3 $s 1)"; done
$APP Spotify 660 & ( sleep 3; $APP Firefox 1100 4 ) & sleep 0.5; rec 9 d3.mp3 -a "app-inverse:Discord"
wait; stop_apps; for s in 1 4 7; do echo "  d3 inverse late app window ${s}s: $(tones d3.mp3 $s 1)"; done
