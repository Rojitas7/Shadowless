#!/usr/bin/env python3
"""Measure audio beep onset minus video flash onset in the same file timestamps."""
import argparse
import json
import re
import subprocess

import numpy as np

from media import RATE, blocks, decode, probe, run, runs


def analyze(clip, audio_index):
    video = run("ffmpeg", "-nostdin", "-loglevel", "info", "-threads", "2", "-copyts",
                "-i", clip, "-map", "0:v:0", "-an", "-vf", "scale=1:1,format=gray,showinfo",
                "-filter_threads", "1", "-fps_mode", "passthrough", "-pix_fmt", "gray",
                "-f", "rawvideo", "-", stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    luma = np.frombuffer(video.stdout, dtype=np.uint8)
    times = np.array([float(t) for t in re.findall(rb"\bpts_time:([\d.eE+-]+)", video.stderr)])
    if len(luma) != len(times) or not len(times):
        raise ValueError("No timestamped video frames decoded")
    flashes = [float(times[a]) for bright, a, b in runs(luma > 160)
               if bright and a > 0 and b - a >= 2]
    samples = decode(clip, audio_index)
    size = RATE // 100
    frame_info = probe(clip, "-select_streams", str(audio_index), "-read_intervals", "%+#32",
                       "-show_frames", "-show_entries", "frame=best_effort_timestamp_time")
    start = float(frame_info["frames"][0]["best_effort_timestamp_time"])
    chunks = blocks(samples, size)
    tone = np.abs(chunks @ np.exp(2j * np.pi * 2400 / RATE * np.arange(size))) * 2 / size
    beeps = [start + a * size / RATE for loud, a, b in runs(tone > 0.04)
             if loud and a > 0 and b - a >= 5]
    # Boundary markers can be split by a replay cut. Match markers in the
    # interior and reject missing counterparts, even if other markers match.
    interior = [t for t in flashes if times[0] + 0.65 < t < times[-1] - 0.65]
    pairs = [(t, min(beeps, key=lambda b: abs(b - t))) for t in interior] if beeps else []
    offsets = [round(1000 * (b - t), 2) for t, b in pairs if abs(b - t) < 0.65]
    median = float(np.median(offsets)) if offsets else None
    maximum = max(map(abs, offsets), default=None)
    interior_beeps = [b for b in beeps if times[0] + 0.65 < b < times[-1] - 0.65]
    unmatched_beeps = [b for b in interior_beeps if not any(abs(b - t) < 0.65 for t in flashes)]
    return {"flash_seconds": flashes, "beep_seconds": beeps, "offsets_ms": offsets,
            "median_offset_ms": median, "max_absolute_offset_ms": maximum,
            "checks": {"A/V sync": len(offsets) >= 2 and len(offsets) == len(interior)
                       and not unmatched_beeps and maximum <= 250}}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("clip")
    parser.add_argument("audio_stream_index", type=int)
    args = parser.parse_args()
    print(json.dumps(analyze(args.clip, args.audio_stream_index), indent=2))
