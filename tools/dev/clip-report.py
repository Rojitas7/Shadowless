#!/usr/bin/env python3
"""Report stream layout, audio levels and timing for existing acceptance clips."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().with_name("e2e-capture")))

from audio import clip_report


def quantity(value, unit):
    return "unavailable" if value is None else f"{value:.4g} {unit}"


def print_report(report):
    print(report["clip"])
    if "error" in report:
        print(f"  Error: {report['error']}")
        return
    print(f"  Container: {report['container']}, {quantity(report['duration_seconds'], 's')}")
    if video := report["video"]:
        width, height = video["resolution"]
        print(f"  Video: {video['codec']}, {width}x{height}, {quantity(video['fps'], 'fps')}")
    else:
        print("  Video: no video stream")
    for track in report["audio"]:
        print(f"  Audio #{track['index']} {track['title'] or '(untitled)'}: "
              f"{track['codec']}, {track['channels']} ch, {quantity(track['duration_seconds'], 's')}")
        print(f"    Start offset: {quantity(track['start_offset_seconds'], 's')}, "
              f"audio minus video: {quantity(track['audio_start_minus_video_seconds'], 's')}, "
              f"largest PTS gap: {quantity(track['max_pts_gap_seconds'], 's')}")
        quiet = track["near_silent_fraction"]
        print(f"    Mean: {quantity(track['mean_volume_dbfs'], 'dBFS')}, "
              f"peak: {quantity(track['max_volume_dbfs'], 'dBFS')}, "
              f"near-silent windows: {quantity(None if quiet is None else 100 * quiet, '%')}, "
              f"dominant tone: {quantity(track['dominant_hz'], 'Hz')}")
    print(f"  Earliest audio minus video: {quantity(report['audio_start_minus_video_seconds'], 's')}, "
          f"largest audio PTS gap: {quantity(report['max_pts_gap_seconds'], 's')}")
    for index in report["silent_tracks"]:
        print(f"  Silent track: #{index}")
    for index in report["short_tracks"]:
        print(f"  Short track: #{index}")
    for duplicate in report["duplicate_tracks"]:
        left, right = duplicate["indices"]
        print(f"  Duplicate tracks: #{left} and #{right}, correlation {duplicate['correlation']:.3f}")
    for title in report["missing_titles"]:
        print(f"  Missing title: {title}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("clips", metavar="clip", type=Path, nargs="+")
    parser.add_argument("--json", action="store_true", help="print a JSON array")
    parser.add_argument("--expect-titles", default="", help="comma-separated expected audio titles")
    args = parser.parse_intermixed_args()
    titles = [title.strip() for title in args.expect_titles.split(",") if title.strip()]
    reports = []
    for clip in args.clips:
        try:
            if not clip.is_file():
                raise ValueError("Expected a local clip file")
            report = clip_report(clip.resolve(), titles)
            report["clip"] = str(clip)
        except (OSError, subprocess.SubprocessError, ValueError, KeyError) as error:
            report = {"clip": str(clip), "error": str(error)}
        reports.append(report)
        if not args.json:
            print_report(report)
    if args.json:
        print(json.dumps(reports, indent=2, allow_nan=False))
    return int(any("error" in report for report in reports))


if __name__ == "__main__":
    sys.exit(main())
