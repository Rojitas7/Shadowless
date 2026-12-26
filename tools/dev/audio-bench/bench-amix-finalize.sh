#!/usr/bin/env bash
# Benchmark (c): Long-recording save-time amix finalize (5, 30, 60 min synthetic 7-audio-stream MKVs).
# Uses the exact FFmpeg filter_complex and stream-copy layout from crates/media/src/audio_export.rs
# (`MediaService::mix_recording_categories_with_progress`):
#   - Video: -c:v copy
#   - Single-stem buses (Game, Chat, Music, Microphone): stream-copied (-c:a copy)
#   - Multi-stem bus (PC = PC (other) + Browser + Terminal): amix=inputs=3:normalize=0:duration=longest -> AAC 160k
#   - Writes shadowless_audio_layout v2 tag and per-stream titles.
#
# Usage:
#   tools/dev/audio-bench/bench-amix-finalize.sh [durations-in-minutes...]
# Default: 5 30 60
# Env:
#   BENCH_DIR=/tmp   (working directory; cleaned up on exit)
#   BENCH_AAC_KBPS=160
set -euo pipefail

DURATIONS=("${@:-5 30 60}")
if [ $# -eq 0 ]; then
  DURATIONS=(5 30 60)
fi
BENCH_DIR="${BENCH_DIR:-/tmp}"
AAC_KBPS="${BENCH_AAC_KBPS:-160}"
WORK=$(mktemp -d -p "$BENCH_DIR" shadowless-amix-bench.XXXXXX)
trap 'rm -rf "$WORK"' EXIT

echo "duration_min,input_mb,output_mb,peak_extra_mb,finalize_s,realtime_x,cpu_cores,peak_rss_mb"

for mins in "${DURATIONS[@]}"; do
  secs=$((mins * 60))
  src="$WORK/src-${mins}m.mkv"
  out="$WORK/out-${mins}m.mkv"

  # Generate synthetic 7-audio-stream MKV (1 video + 7 AAC 160k stereo tracks) matching GSR Dynamic titles.
  # Fast synthetic video (320x180@30 ultrafast) keeps generator fast and fits tmpfs; audio work is identical
  # to real 1080p60 clips because video is stream-copied (-c:v copy).
  ffmpeg -nostdin -v error -y \
    -f lavfi -i "color=c=black:s=320x180:r=30:d=${secs}" \
    -f lavfi -i "sine=f=1320:r=48000:d=${secs}" \
    -f lavfi -i "sine=f=220:r=48000:d=${secs}" \
    -f lavfi -i "sine=f=880:r=48000:d=${secs}" \
    -f lavfi -i "sine=f=440:r=48000:d=${secs}" \
    -f lavfi -i "sine=f=660:r=48000:d=${secs}" \
    -f lavfi -i "sine=f=1100:r=48000:d=${secs}" \
    -f lavfi -i "sine=f=1540:r=48000:d=${secs}" \
    -map 0:v -map 1:a -map 2:a -map 3:a -map 4:a -map 5:a -map 6:a -map 7:a \
    -c:v libx264 -preset ultrafast -crf 35 -g 60 \
    -c:a aac -b:a "${AAC_KBPS}k" -ac 2 \
    -metadata:s:a:0 "title=PC (other)" \
    -metadata:s:a:1 "title=Microphone" \
    -metadata:s:a:2 "title=Game: Arena" \
    -metadata:s:a:3 "title=App: Discord" \
    -metadata:s:a:4 "title=App: Spotify" \
    -metadata:s:a:5 "title=App: Browser" \
    -metadata:s:a:6 "title=App: Terminal" \
    "$src"

  python3 - "$mins" "$secs" "$src" "$out" "$AAC_KBPS" <<'PY'
import os, resource, subprocess, sys, time

mins, secs, src, out, kbps = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3], sys.argv[4], sys.argv[5]
layout_tag = (
    "v2;G:pc,PC,c;G:game,Game,c;G:chat,Chat,c;G:music,Music,c;G:mic,Microphone,c;"
    "S:0,pc,system+app:Browser+app:Terminal;S:1,game,app:Arena;S:2,chat,app:Discord;"
    "S:3,music,app:Spotify;S:4,mic,mic"
)
layout_tag = f"{layout_tag};E:{len(layout_tag.split(';', 1)[1])}"

cmd = [
    "ffmpeg", "-nostdin", "-v", "error", "-y",
    "-i", src,
    "-map", "0:v:0", "-c:v", "copy", "-c:a", "copy",
    "-filter_complex", "[0:1][0:6][0:7]amix=inputs=3:normalize=0:duration=longest[pc]",
    "-map", "[pc]", "-c:a:0", "aac", "-b:a:0", f"{kbps}k", "-disposition:a:0", "default",
    "-metadata:s:a:0", "title=PC",
    "-map", "0:3", "-disposition:a:1", "0", "-metadata:s:a:1", "title=Game",
    "-map", "0:4", "-disposition:a:2", "0", "-metadata:s:a:2", "title=Chat",
    "-map", "0:5", "-disposition:a:3", "0", "-metadata:s:a:3", "title=Music",
    "-map", "0:2", "-disposition:a:4", "0", "-metadata:s:a:4", "title=Microphone",
    "-metadata", f"shadowless_audio_layout={layout_tag}",
    "-f", "matroska", out,
]

ru_before = resource.getrusage(resource.RUSAGE_CHILDREN)
t0 = time.monotonic()
subprocess.run(cmd, check=True)
wall = time.monotonic() - t0
ru_after = resource.getrusage(resource.RUSAGE_CHILDREN)

cpu = (ru_after.ru_utime - ru_before.ru_utime) + (ru_after.ru_stime - ru_before.ru_stime)
rss_mb = ru_after.ru_maxrss / 1024.0
in_mb = os.path.getsize(src) / (1024 * 1024)
out_mb = os.path.getsize(out) / (1024 * 1024)
# Atomic replace keeps both src and temp output on disk simultaneously until rename.
peak_extra_mb = out_mb
realtime_x = secs / wall if wall > 0 else 0.0
cores = cpu / wall if wall > 0 else 0.0

print(f"{mins},{in_mb:.1f},{out_mb:.1f},{peak_extra_mb:.1f},{wall:.2f},{realtime_x:.1f},{cores:.2f},{rss_mb:.1f}")
PY

  rm -f "$src" "$out"
done
