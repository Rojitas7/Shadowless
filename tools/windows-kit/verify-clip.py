#!/usr/bin/env python3
"""Verify a Windows kit replay recorded while the desktop visibly changes."""

import argparse
import json
import math
from pathlib import Path
import subprocess


def run(program, args):
    return subprocess.run(
        [program, "-hide_banner", "-v", "error", *args],
        check=True, capture_output=True, timeout=120,
    ).stdout


def duration_of(*values):
    for value in values:
        try:
            duration = float(value)
        except (TypeError, ValueError):
            continue
        if math.isfinite(duration) and duration > 0:
            return duration
    return None


def verify(clip, report):
    probe = json.loads(run("ffprobe", [
        "-select_streams", "V:0", "-show_entries", "stream=duration:format=duration",
        "-of", "json", str(clip),
    ]))
    if not probe.get("streams"):
        return "no-video"
    duration = duration_of(probe["streams"][0].get("duration"), probe.get("format", {}).get("duration"))
    report["duration_seconds"] = duration
    if duration is None or duration <= 2:
        return "too-short"

    # Downsample to bound the output and avoid counting small codec differences as motion.
    rate = min(4, 400 / duration)
    pixels = 64 * 36
    data = run("ffmpeg", [
        "-nostdin", "-xerror", "-i", str(clip), "-map", "0:V:0",
        "-vf", f"fps={rate:.9f},scale=64:36:flags=area,format=gray",
        "-frames:v", "400", "-c:v", "rawvideo", "-threads:v", "1", "-f", "rawvideo", "-",
    ])
    frames = [data[offset:offset + pixels] for offset in range(0, len(data), pixels)]
    if not frames or len(data) % pixels:
        return "no-decoded-frames"

    black = 0
    distinct = set()
    visible = set()
    quantize = bytes(value // 16 for value in range(256))
    for frame in frames:
        signature = frame.translate(quantize)
        distinct.add(signature)
        if sum(level <= 24 for level in frame) >= pixels * 0.98:
            black += 1
        else:
            visible.add(signature)

    black_ratio = black / len(frames)
    report.update(sampled_frame_count=len(frames), distinct_frame_count=len(distinct), black_ratio=black_ratio)
    if black_ratio >= 0.95:
        return "black"
    if len(visible) < 3:
        return "frozen"
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("clip", type=Path)
    args = parser.parse_args()
    report = dict(duration_seconds=None, sampled_frame_count=0, distinct_frame_count=0, black_ratio=None)
    try:
        reason = verify(args.clip.resolve(), report)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        reason = "probe-or-decode-error"
        stderr = getattr(error, "stderr", None)
        report["detail"] = stderr.decode(errors="replace").strip()[:500] if stderr else str(error)
    report.update(result="PASS" if reason is None else "FAIL", reason=reason)
    print(json.dumps(report, allow_nan=False))
    return int(reason is not None)


if __name__ == "__main__":
    raise SystemExit(main())
