#!/usr/bin/env bash
# Host-lab validation for 0.4.1 route-unavailable recovery (patch 0419) and source-level exclusion (patch 0420).
# Runs two passes (Individual and Groups) inside the isolated bubblewrap + private PipeWire session (session.sh);
# never touches host audio.
#
# Scenarios exercised in each pass:
#   1. Device change: default sink switched lab_output -> lab_headset -> lab_output mid-buffer
#   2. Late-starting app: Spotify (660 Hz) starts after capture is already running
#   3. Restarting app: Celeste (880 Hz) stops and restarts mid-buffer
#   4. Browser with 2 streams, one goes away: Zen#1 (1100 Hz) + Zen#2 (1320 Hz); Zen links broken >0.7 s
#      to trigger route-unavailable, then Zen#2 terminates while Zen#1 continues
#   5. Pre-exclusion + live exclusion toggle: Secret (1540 Hz) pre-excluded from t=0 (no stem, absent everywhere);
#      Spotify (660 Hz) toggled included:false live mid-buffer (absent in final 1.5 s of every stream)
#
# Usage:
#   tools/dev/audio-lab/validate-route-recovery.sh /path/to/gpu-screen-recorder [base-dir]
#   tools/dev/audio-lab/validate-route-recovery.sh --print-argv [individual|groups]
set -euo pipefail

build_dynamic_env() {
  local spool="$1" choices="$2" game="${3:-}"
  printf 'SHADOWLESS_DYNAMIC_AUDIO=1\n'
  printf 'SHADOWLESS_AUDIO_SPOOL_DIR=%s\n' "$spool"
  printf 'SHADOWLESS_AUDIO_APPS_FILE=%s\n' "$choices"
  printf 'SHADOWLESS_GAME_AUDIO_APP=%s\n' "$game"
  printf 'SHADOWLESS_MICROPHONE_SOURCE=default_input\n'
}

build_dynamic_argv() {
  local engine="$1" out="$2" sock="$3"
  printf '%s\0' \
    "$engine" \
    -w screen -f 30 -r 20 -c mkv -ac aac \
    -a "name:Microphone|default_input" \
    -a "name:PC (other)|default_output" \
    -o "$out" -ipc "$sock"
}

if [ "${1:-}" = "--print-argv" ]; then
  mode="${2:-individual}"
  echo "# mode=$mode"
  build_dynamic_env "/work/$mode/spool" "/work/$mode/app-choices.json" ""
  printf 'ARGV:'
  build_dynamic_argv "/engine" "/work/$mode/clips" "/work/$mode/gsr.sock" | tr '\0' ' '
  echo
  exit 0
fi

if [ "${1:-}" != "--inner" ]; then
  if [ $# -lt 1 ]; then
    echo "usage: $0 <path/to/gpu-screen-recorder> [base-dir]" >&2
    echo "       $0 --print-argv [individual|groups]" >&2
    exit 2
  fi

  HERE=$(cd -- "$(dirname -- "$0")" && pwd)
  ENGINE_BIN=$(readlink -f "$1")
  BASE_DIR=$(readlink -f "${2:-/tmp}")

  if [ ! -x "$ENGINE_BIN" ]; then
    echo "FAIL: engine binary is not executable: $ENGINE_BIN" >&2
    exit 2
  fi

  export LAB_WAYLAND="${LAB_WAYLAND:-1}"
  export LAB_ENGINE_BIN="$ENGINE_BIN"
  exec "$HERE/session.sh" "$BASE_DIR" /lab/validate-route-recovery.sh --inner
fi

source /lab/lab-common.sh
ENGINE="/engine"
OVERALL_RC=0

run_pass() {
  local mode="$1"
  local base="/work/$mode"
  local out="$base/clips"
  local spool="$base/spool"
  local sock="$base/gsr.sock"
  local choices="$base/app-choices.json"
  local log="$base/gsr.log"
  mkdir -p "$out" "$spool"

  echo "=== PASS: $mode ==="
  pactl set-default-sink lab_output 2>/dev/null || true
  # Pre-exclude "Secret" at startup (tests patch 0420 source-level exclusion).
  printf '{"secret":{"game":false,"included":false}}\n' > "$choices"

  # Synthetic streams with distinct frequencies matching /lab/freqs.py:
  #   Discord = 440 Hz (healthy), Celeste = 880 Hz (restarts), Zen#1 = 1100 Hz, Zen#2 = 1320 Hz (drops),
  #   Secret = 1540 Hz (pre-excluded), Spotify = 660 Hz (starts late, then excluded live).
  /lab/app.sh Discord 440 55 >/dev/null 2>&1 & local p_discord=$!
  /lab/app.sh Celeste 880 55 >/dev/null 2>&1 & local p_celeste=$!
  /lab/app.sh Zen 1100 55 >/dev/null 2>&1 & local p_zen1=$!
  /lab/app.sh Zen 1320 55 >/dev/null 2>&1 & local p_zen2=$!
  /lab/app.sh Secret 1540 55 >/dev/null 2>&1 & local p_secret=$!
  local p_celeste2="" p_spotify="" p_gsr=""

  sleep 2

  lab_start_gsr "$ENGINE" "$mode" 20 "$out" "$spool" "$sock" "$choices" "Celeste" "$log"
  p_gsr="$LAB_GSR_PID"

  if ! lab_wait_gsr_ready "$p_gsr" "$mode" "$sock" "$log" 40; then
    echo "FAIL [$mode/startup]: GSR dynamic ready or IPC socket did not appear (see $log)"
    tail -n 30 "$log" >&2 || true
    kill "$p_gsr" "$p_discord" "$p_celeste" "$p_zen1" "$p_zen2" "$p_secret" 2>/dev/null || true
    wait 2>/dev/null || true
    OVERALL_RC=1
    return
  fi

  sleep 2

  # Scenario 2: Late-starting app (Spotify 660 Hz).
  /lab/app.sh Spotify 660 40 >/dev/null 2>&1 & p_spotify=$!
  sleep 2

  # Scenario 1: Device change mid-buffer (switch default sink to lab_headset, then back to lab_output).
  pactl set-default-sink lab_headset 2>/dev/null || true
  sleep 1
  pactl set-default-sink lab_output 2>/dev/null || true
  sleep 1

  # Scenario 3: App restart (Celeste 880 Hz stops and restarts mid-buffer).
  kill "$p_celeste" 2>/dev/null || true
  sleep 0.5
  /lab/app.sh Celeste 880 35 >/dev/null 2>&1 & p_celeste2=$!
  sleep 1.5

  # Scenario 4: Browser with 2 streams — break Zen links >0.7 s to trigger route-unavailable,
  # then permanently kill Zen#2 (1320 Hz) while Zen#1 (1100 Hz) continues.
  python3 - <<'PY'
import subprocess, time
n = 0
def unlink_zen():
    out = subprocess.check_output(["pw-link", "-l", "-I"], text=True, stderr=subprocess.DEVNULL)
    cur_src = None
    # `pw-link -l -I` indents port lines too ("  52 Zen:output_FL"); link lines contain |-> or |<- (Opus fix, keep).
    global n
    for line in out.splitlines():
        if "|->" not in line and "|<-" not in line:
            cur_src = line.strip()
        elif "|->" in line and cur_src and "Zen" in cur_src:
            parts = line.strip().split()
            if parts and parts[0].isdigit():
                n += 1
                subprocess.run(["pw-link", "-d", parts[0]], stderr=subprocess.DEVNULL)
for _ in range(8):
    unlink_zen()
    time.sleep(0.15)
print(f"unlinked Zen links: {n}", flush=True)
PY
  kill "$p_zen2" 2>/dev/null || true
  sleep 1.5

  # Scenario 5: Live exclusion toggle — exclude Spotify atomically mid-buffer and wait >2.5 s so the
  # tail window of the saved replay must contain zero Spotify (660 Hz) energy in every stream.
  printf '{"secret":{"game":false,"included":false},"spotify":{"game":false,"included":false}}\n' > "$choices.tmp"
  mv "$choices.tmp" "$choices"
  sleep 3

  # Trigger replay save via GSR IPC socket.
  local reply
  reply=$(python3 - "$sock" <<'PY'
import json, socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(15.0)
s.connect(sys.argv[1])
s.sendall(b'{"id":1,"name":"save-replay"}\n')
data = b""
while not data.endswith(b"\n"):
    chunk = s.recv(4096)
    if not chunk:
        break
    data += chunk
print(data.decode("utf-8", errors="replace").strip())
PY
  )

  sleep 1
  kill -INT "$p_gsr" 2>/dev/null || true
  wait "$p_gsr" 2>/dev/null || true
  kill "$p_discord" "$p_celeste" "$p_celeste2" "$p_zen1" "$p_zen2" "$p_spotify" "$p_secret" 2>/dev/null || true
  wait 2>/dev/null || true

  if ! python3 - "$mode" "$reply" "$log" "$base" <<'PY'
import json, os, subprocess, sys

mode, reply_raw, log_path, base_dir = sys.argv[1:5]
failures = 0

def check(name, ok, detail=""):
    global failures
    status = "PASS" if ok else "FAIL"
    print(f"{status} [{mode}/{name}]{': ' + detail if detail else ''}")
    if not ok:
        failures += 1

try:
    reply = json.loads(reply_raw)
except Exception as exc:
    check("ipc-reply", False, f"invalid JSON: {reply_raw!r} ({exc})")
    sys.exit(1)

clip_path = reply.get("data") if reply.get("result") == "ok" else None
check("replay-save-ok", bool(clip_path and os.path.isfile(clip_path) and os.path.getsize(clip_path) > 0),
      f"reply={reply_raw}")

log_text = open(log_path, errors="replace").read()
inventories = []
for line in log_text.splitlines():
    marker = "shadowless-audio-replay-finalized: "
    if marker in line:
        try:
            inventories.append(json.loads(line.split(marker, 1)[1]))
        except Exception:
            pass

check("terminal-inventory-present", len(inventories) > 0, f"count={len(inventories)}")

has_warning = any(
    inv.get("success") is True and any(
        o.get("reason") == "route-unavailable" and o.get("title") == "Zen"
        for o in inv.get("omitted", [])
    )
    for inv in inventories
)
check("route-unavailable-warning-present", has_warning, f"inventories={json.dumps(inventories)}")

no_secret_stem = len(inventories) > 0 and not any(
    "secret" in (s.get("title", "").lower())
    for inv in inventories for s in inv.get("stems", [])
)
check("excluded-app-no-stem-allocated", no_secret_stem, "Secret must not allocate a stem (patch 0420)")

if not clip_path or not os.path.isfile(clip_path):
    sys.exit(1)

def probe_clip(path):
    return json.loads(subprocess.check_output([
        "ffprobe", "-v", "error", "-show_entries",
        "format=duration:stream=index,codec_type,width,height,nb_read_packets:stream_tags=title,handler_name",
        "-count_packets", "-of", "json", path
    ], text=True))

probe = probe_clip(clip_path)
dur = float(probe.get("format", {}).get("duration") or 0.0)
video_streams = [s for s in probe.get("streams", []) if s.get("codec_type") == "video"]
audio_streams = [s for s in probe.get("streams", []) if s.get("codec_type") == "audio"]
video_ok = bool(video_streams and int(video_streams[0].get("width", 0)) > 0
                and int(video_streams[0].get("nb_read_packets", 0)) > 0)
check("video-valid", video_ok, f"video={video_streams}")

target_clip = clip_path
if mode == "individual":
    # Expect Microphone, PC (other), Discord, Celeste, Zen (and Spotify stem before live exclusion).
    titles = [s.get("tags", {}).get("title") or s.get("tags", {}).get("handler_name") or "" for s in audio_streams]
    ok_streams = (len(audio_streams) >= 5
                  and any("discord" in t.lower() for t in titles)
                  and any("celeste" in t.lower() for t in titles)
                  and any("zen" in t.lower() for t in titles))
    check("individual-stream-count", ok_streams, f"count={len(audio_streams)} titles={titles}")
else:
    by_title = {}
    for s in audio_streams:
        t = (s.get("tags", {}).get("title") or s.get("tags", {}).get("handler_name") or "").strip()
        by_title[t.lower()] = s["index"]
    # Excluded stems (App (off): Spotify) are omitted from every category bus just like Core's category_tracks.
    pc_inputs = [idx for t, idx in by_title.items() if t == "pc (other)" or ("zen" in t and "(off)" not in t)]
    game_inputs = [idx for t, idx in by_title.items() if "celeste" in t and "(off)" not in t]
    chat_inputs = [idx for t, idx in by_title.items() if "discord" in t and "(off)" not in t]
    music_inputs = [idx for t, idx in by_title.items() if "spotify" in t and "(off)" not in t]
    mic_inputs = [idx for t, idx in by_title.items() if t == "microphone"]

    grouped_path = os.path.join(base_dir, "grouped.mkv")
    graph = []
    cmd = ["ffmpeg", "-nostdin", "-v", "error", "-y", "-i", clip_path, "-map", "0:v:0", "-c:v", "copy", "-c:a", "copy"]
    buses = [("PC", pc_inputs), ("Game", game_inputs), ("Chat", chat_inputs), ("Music", music_inputs), ("Microphone", mic_inputs)]
    for pos, (bus_name, idxs) in enumerate(buses):
        if len(idxs) == 1:
            cmd += ["-map", f"0:{idxs[0]}"]
        elif len(idxs) > 1:
            labels = "".join(f"[0:{i}]" for i in idxs)
            graph.append(f"{labels}amix=inputs={len(idxs)}:normalize=0:duration=longest[bus{pos}]")
            cmd += ["-map", f"[bus{pos}]", f"-c:a:{pos}", "aac", f"-b:a:{pos}", "160k"]
        else:
            graph.append(f"anullsrc=r=48000:cl=stereo,atrim=duration={max(dur, 1.0):.6f}[bus{pos}]")
            cmd += ["-map", f"[bus{pos}]", f"-c:a:{pos}", "aac", f"-b:a:{pos}", "160k"]
        cmd += [f"-metadata:s:a:{pos}", f"title={bus_name}"]
    if graph:
        cmd += ["-filter_complex", ";".join(graph)]
    cmd += ["-f", "matroska", grouped_path]
    subprocess.run(cmd, check=True)
    target_clip = grouped_path
    probe = probe_clip(target_clip)
    dur = float(probe.get("format", {}).get("duration") or dur)
    audio_streams = [s for s in probe.get("streams", []) if s.get("codec_type") == "audio"]
    titles = [s.get("tags", {}).get("title") or s.get("tags", {}).get("handler_name") or "" for s in audio_streams]
    check("groups-bus-count", titles == ["PC", "Game", "Chat", "Music", "Microphone"],
          f"count={len(audio_streams)} titles={titles}")

# Full-clip FFT analysis (pre-excluded Secret=1540 Hz, healthy Discord=440 Hz, restarted Celeste=880 Hz, no dupes)
tone_streams = {}
secret_leaks = []
for idx, stream in enumerate(audio_streams):
    res = json.loads(subprocess.check_output(["python3", "/lab/freqs.py", target_clip, str(idx)], text=True))
    present = res.get("present", [])
    title = stream.get("tags", {}).get("title") or stream.get("tags", {}).get("handler_name") or f"a:{idx}"
    if "Other" in present:
        secret_leaks.append((idx, title, res["tones_db"]["Other"]))
    for tone in present:
        tone_streams.setdefault(tone, []).append((idx, title))

check("excluded-frequency-absent-everywhere", len(secret_leaks) == 0,
      f"leaks={secret_leaks}" if secret_leaks else "1540 Hz <= -40 dB in all streams")

duplicates = {tone: locs for tone, locs in tone_streams.items() if len(locs) > 1}
check("no-duplicated-audio", len(duplicates) == 0,
      f"duplicates={duplicates}" if duplicates else f"distribution={tone_streams}")

check("healthy-app-present", "Discord" in tone_streams and "Celeste" in tone_streams,
      f"Discord={tone_streams.get('Discord', [])} Celeste={tone_streams.get('Celeste', [])}")

# Tail-window FFT analysis (last 1.5 s): live-excluded Spotify (660 Hz) must be absent in every stream.
tail_start = max(0.0, dur - 1.5)
live_excl_leaks = []
for idx, stream in enumerate(audio_streams):
    res = json.loads(subprocess.check_output(
        ["python3", "/lab/freqs.py", target_clip, str(idx), f"{tail_start:.2f}", "1.5"], text=True))
    title = stream.get("tags", {}).get("title") or stream.get("tags", {}).get("handler_name") or f"a:{idx}"
    if "Spotify" in res.get("present", []):
        live_excl_leaks.append((idx, title, res["tones_db"]["Spotify"]))
check("live-exclusion-tail-silent", len(live_excl_leaks) == 0,
      f"leaks={live_excl_leaks}" if live_excl_leaks else f"660 Hz <= -40 dB in final 1.5s (t>={tail_start:.2f}s)")

sys.exit(0 if failures == 0 else 1)
PY
  then
    OVERALL_RC=1
  fi
}

run_pass individual
run_pass groups
exit "$OVERALL_RC"
