#!/usr/bin/env bash
# Inner script executed inside tools/dev/audio-lab/session.sh at /bench/bench-replay-lab-inner.sh.
# Supports `--print-argv [device|dynamic]` for sandbox dry-run verification.
set -euo pipefail

HERE=$(cd -- "$(dirname -- "$0")" && pwd)
if [ -f /lab/lab-common.sh ]; then
  source /lab/lab-common.sh
else
  source "$HERE/../audio-lab/lab-common.sh"
fi

if [ "${1:-}" = "--print-argv" ]; then
  mode="${2:-dynamic}"
  secs="${BENCH_REPLAY_SECS:-120}"
  echo "# mode=$mode"
  if [ "$mode" = "dynamic" ]; then
    echo "SHADOWLESS_DYNAMIC_AUDIO=1"
    echo "SHADOWLESS_AUDIO_SPOOL_DIR=/work/bench-dynamic/spool"
    echo "SHADOWLESS_AUDIO_APPS_FILE=/work/bench-dynamic/app-choices.json"
    echo "SHADOWLESS_GAME_AUDIO_APP=Celeste"
    echo "SHADOWLESS_MICROPHONE_SOURCE=default_input"
  fi
  printf 'ARGV:'
  lab_gsr_argv "/engine" "$mode" "$secs" "/work/bench-${mode}/clips" "/work/bench-${mode}/gsr.sock" | tr '\0' ' '
  echo
  exit 0
fi

RUN_MODE="${1:-full}"
CORE_BIN="${2:-}"
ENGINE="/engine"
DURATIONS=(120 300 600)
if [ "$RUN_MODE" = "quick" ]; then
  DURATIONS=(120)
elif [ "$RUN_MODE" = "self-check" ]; then
  DURATIONS=(20)
fi

# Start moving 1080p60 content only for quick/full (skipped in --self-check to isolate GSR startup).
# Always detach stdin (</dev/null --no-terminal) so mpv never touches stdin/terminal.
MOTION_PID=""
if [ "$RUN_MODE" != "self-check" ] && [ -n "${WAYLAND_DISPLAY:-}" ]; then
  if command -v mpv >/dev/null 2>&1; then
    mpv --no-config --no-terminal --vo=wlshm --fullscreen --no-audio \
      "av://lavfi:testsrc2=size=1920x1080:rate=60" </dev/null >/work/motion.log 2>&1 &
    MOTION_PID=$!
  elif command -v ffplay >/dev/null 2>&1; then
    ffplay -nostats -loglevel error -fs -an -f lavfi -i "testsrc2=size=1920x1080:rate=60" </dev/null >/work/motion.log 2>&1 &
    MOTION_PID=$!
  fi
fi

cleanup_all() {
  lab_stop_pid_bounded "${MOTION_PID:-}" TERM 20
}
trap cleanup_all EXIT

start_5_apps() {
  local dur="$1"
  /lab/app.sh Discord 440 "$dur" >/dev/null 2>&1 & APPS_PIDS+=($!)
  /lab/app.sh Spotify 660 "$dur" >/dev/null 2>&1 & APPS_PIDS+=($!)
  /lab/app.sh Celeste 880 "$dur" >/dev/null 2>&1 & APPS_PIDS+=($!)
  /lab/app.sh Firefox 1100 "$dur" >/dev/null 2>&1 & APPS_PIDS+=($!)
  /lab/app.sh Other 1540 "$dur" >/dev/null 2>&1 & APPS_PIDS+=($!)
}

run_case() {
  local scenario="$1" mode="$2" secs="$3"
  local tag="${scenario}-${mode}-${secs}s"
  local base="/work/bench-${tag}"
  local out="$base/clips"
  local spool="$base/spool"
  local sock="$base/gsr.sock"
  local choices="$base/app-choices.json"
  local log="$base/gsr.log"
  mkdir -p "$out" "$spool"
  printf '{}\n' > "$choices"

  APPS_PIDS=()
  start_5_apps $((secs + 35))
  sleep 2

  local extra_ro=""
  [ "$scenario" = "simultaneous" ] && extra_ro="$out"
  lab_start_gsr "$ENGINE" "$mode" "$secs" "$out" "$spool" "$sock" "$choices" "Celeste" "$log" "$extra_ro"
  local pgsr="$LAB_GSR_PID"

  if ! lab_wait_gsr_ready "$pgsr" "$mode" "$sock" "$log" 60; then
    echo "${scenario},${mode},${secs},fail_startup,na,0.000,0.000,0.00,0.0,0.00,0.00"
    if [ "$RUN_MODE" = "self-check" ]; then
      lab_dump_diagnostics "$ENGINE" "/work/self-check-diag.log"
    fi
    lab_stop_pid_bounded "$pgsr" INT 30
    for p in "${APPS_PIDS[@]}"; do lab_stop_pid_bounded "$p" KILL 10; done
    return 0
  fi

  local fill_s="${BENCH_FILL_SECS:-$secs}"
  if [ "$scenario" = "simultaneous" ]; then
    python3 - "$sock" <<'PY' || true
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(10)
s.connect(sys.argv[1]); s.sendall(b'{"id":10,"name":"start-recording"}\n'); s.recv(4096)
PY
  fi
  sleep "$fill_s"

  python3 - "$scenario" "$mode" "$secs" "$pgsr" "$sock" "$out" "$spool" "$base" "$CORE_BIN" <<'PY'
import json, os, socket, subprocess, sys, threading, time

scenario, mode, secs, pid, sock, out_dir, spool_dir, base_dir, core_bin = (
    sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]),
    sys.argv[5], sys.argv[6], sys.argv[7], sys.argv[8], sys.argv[9]
)
peak = [0]
stop = threading.Event()

def dir_bytes(root):
    total = 0
    for dp, _, fns in os.walk(root):
        for fn in fns:
            try: total += os.path.getsize(os.path.join(dp, fn))
            except OSError: pass
    return total

def read_proc_ticks(p):
    try:
        parts = open(f"/proc/{p}/stat").read().rsplit(")", 1)[1].split()
        return int(parts[11]) + int(parts[12])
    except Exception:
        return 0

def poll_disk():
    while not stop.is_set():
        sz = dir_bytes(out_dir) + dir_bytes(spool_dir)
        if sz > peak[0]: peak[0] = sz
        time.sleep(0.02)

t = threading.Thread(target=poll_disk, daemon=True)
t.start()
clk = os.sysconf(os.sysconf_names["SC_CLK_TCK"])
ticks0 = read_proc_ticks(pid)
t0 = time.monotonic()

result_status = "fail_ipc"
clip = None
s = None
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(60.0)
    s.connect(sock)
    s.sendall(b'{"id":1,"name":"save-replay"}\n')
    data = b""
    while not data.endswith(b"\n"):
        chunk = s.recv(4096)
        if not chunk: break
        data += chunk
    reply = json.loads(data.decode("utf-8", errors="replace").strip())
    result_status = str(reply.get("result", "fail_ipc"))
    clip = reply.get("data") if result_status == "ok" else None
except Exception:
    result_status = "fail_ipc_timeout"
ipc_s = time.monotonic() - t0

# For Groups mode, also time the exact save-time amix finalize step (as run by Core's MediaService).
final_clip = clip
if mode == "groups" and clip and os.path.isfile(clip):
    try:
        probe = json.loads(subprocess.check_output([
            "ffprobe", "-v", "error", "-show_entries", "format=duration:stream=index,codec_type:stream_tags=title,handler_name",
            "-of", "json", clip], text=True, timeout=30))
        dur = float(probe.get("format", {}).get("duration") or secs)
        by_t = {}
        for st in probe.get("streams", []):
            if st.get("codec_type") == "audio":
                title = (st.get("tags", {}).get("title") or st.get("tags", {}).get("handler_name") or "").strip().lower()
                by_t.setdefault(title, []).append(st["index"])
        pc = [i for t, idxs in by_t.items() if t == "pc (other)" or "firefox" in t or "other" in t for i in idxs]
        game = [i for t, idxs in by_t.items() if "celeste" in t for i in idxs]
        chat = [i for t, idxs in by_t.items() if "discord" in t for i in idxs]
        music = [i for t, idxs in by_t.items() if "spotify" in t for i in idxs]
        mic = by_t.get("microphone", [])
        out_grouped = os.path.join(out_dir, "grouped-tmp.mkv")
        graph = []
        cmd = ["ffmpeg", "-nostdin", "-v", "error", "-y", "-i", clip, "-map", "0:v:0", "-c:v", "copy", "-c:a", "copy"]
        for pos, (bname, idxs) in enumerate([("PC", pc), ("Game", game), ("Chat", chat), ("Music", music), ("Microphone", mic)]):
            if len(idxs) == 1:
                cmd += ["-map", f"0:{idxs[0]}"]
            elif len(idxs) > 1:
                labels = "".join(f"[0:{i}]" for i in idxs)
                graph.append(f"{labels}amix=inputs={len(idxs)}:normalize=0:duration=longest[b{pos}]")
                cmd += ["-map", f"[b{pos}]", f"-c:a:{pos}", "aac", f"-b:a:{pos}", "160k"]
            else:
                graph.append(f"anullsrc=r=48000:cl=stereo,atrim=duration={max(dur, 1.0):.6f}[b{pos}]")
                cmd += ["-map", f"[b{pos}]", f"-c:a:{pos}", "aac", f"-b:a:{pos}", "160k"]
            cmd += [f"-metadata:s:a:{pos}", f"title={bname}"]
        if graph:
            cmd += ["-filter_complex", ";".join(graph)]
        cmd += ["-f", "matroska", out_grouped]
        subprocess.run(cmd, check=True, timeout=180)
        final_clip = out_grouped
    except Exception:
        result_status = "fail_amix"

final_s = time.monotonic() - t0
ticks1 = read_proc_ticks(pid)

rec_ok = "na"
if scenario == "simultaneous" and s is not None:
    try:
        s.settimeout(30.0)
        s.sendall(b'{"id":11,"name":"stop-recording"}\n')
        rdata = b""
        while not rdata.endswith(b"\n"):
            chunk = s.recv(4096)
            if not chunk: break
            rdata += chunk
        rreply = json.loads(rdata.decode("utf-8", errors="replace").strip())
        rpath = rreply.get("data") if rreply.get("result") == "ok" else None
        rec_ok = "ok" if (rpath and os.path.isfile(rpath) and os.path.getsize(rpath) > 0) else "fail"
    except Exception:
        rec_ok = "fail_timeout"
if s is not None:
    try: s.close()
    except Exception: pass

stop.set()
t.join(timeout=1.0)
out_mb = os.path.getsize(final_clip) / 1048576.0 if (final_clip and os.path.isfile(final_clip)) else 0.0
mb_per_min = out_mb / max(secs / 60.0, 0.01)
cpu_pct = 100.0 * ((ticks1 - ticks0) / clk) / max(final_s, 0.001)
print(f"{scenario},{mode},{secs},{result_status},{rec_ok},{ipc_s:.3f},{final_s:.3f},{peak[0]/1048576:.2f},{cpu_pct:.1f},{out_mb:.2f},{mb_per_min:.2f}")
PY

  lab_stop_pid_bounded "$pgsr" INT 50
  for p in "${APPS_PIDS[@]}"; do lab_stop_pid_bounded "$p" KILL 10; done
}

echo "scenario,mode,buffer_s,replay_result,rec_result,save_ipc_s,save_final_s,peak_disk_mb,cpu_pct,output_mb,mb_per_min"
if [ "$RUN_MODE" = "self-check" ]; then
  run_case replay device 20
else
  for secs in "${DURATIONS[@]}"; do
    run_case replay device "$secs"
    run_case replay individual "$secs"
    run_case replay groups "$secs"
  done
  run_case simultaneous groups "${DURATIONS[0]}"
fi
