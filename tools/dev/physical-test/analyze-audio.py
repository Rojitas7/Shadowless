#!/usr/bin/env python3
"""Per-stream audio report for physical acceptance clips (Linux or Windows clips; runs on Linux).

usage: python3 -I analyze-audio.py CLIP [CLIP...] [--expect "PC,Game,Chat,Music,Microphone"] [--json]

For each audio stream: title, codec, duration, integrated loudness proxy (RMS dBFS), peak dBFS, silent fraction,
clipped sample count, and the start/end offset against the video stream. `--expect` checks the stream titles in order.
Needs ffprobe and ffmpeg on PATH. Reads only the given files; writes nothing.
"""
import argparse, json, math, re, subprocess, sys

SILENCE_DB = -60.0


def probe(path):
    out = subprocess.run(["ffprobe", "-v", "error", "-show_streams", "-show_format", "-of", "json", path],
                         capture_output=True, text=True, check=True).stdout
    return json.loads(out)


def stream_window(stream, fmt):
    start = float(stream.get("start_time") or 0.0)
    duration = stream.get("duration") or (stream.get("tags") or {}).get("DURATION") or fmt.get("duration") or 0
    if isinstance(duration, str) and ":" in duration:
        h, m, s = duration.split(":")
        duration = int(h) * 3600 + int(m) * 60 + float(s)
    return start, start + float(duration)


def levels(path, audio_index):
    """RMS/peak/silence/clipping of one audio stream, via astats (overall) and silencedetect."""
    cmd = ["ffmpeg", "-nostats", "-hide_banner", "-v", "info", "-i", path, "-map", f"0:a:{audio_index}",
           "-af", f"astats=measure_overall=RMS_level+Peak_level+Number_of_samples+Flat_factor:measure_perchannel=none,"
                  f"silencedetect=noise={SILENCE_DB}dB:d=0.5", "-f", "null", "-"]
    err = subprocess.run(cmd, capture_output=True, text=True).stderr
    def last(key):
        found = re.findall(rf"{key}: (-?[\d.]+|-?inf)", err)
        return float(found[-1]) if found else float("nan")
    rms, peak, samples = last("RMS level dB"), last("Peak level dB"), last("Number of samples")
    silent = sum(float(x) for x in re.findall(r"silence_duration: ([\d.]+)", err))
    # astats has no direct clip counter in every build: count samples at full scale with a second pass.
    clip_cmd = ["ffmpeg", "-nostats", "-hide_banner", "-i", path, "-map", f"0:a:{audio_index}",
                "-af", "astats=measure_overall=Max_level+Min_level+Peak_count:measure_perchannel=none", "-f", "null", "-"]
    clip_err = subprocess.run(clip_cmd, capture_output=True, text=True).stderr
    peaks = re.findall(r"Peak count: ([\d.]+)", clip_err)
    clipped = int(float(peaks[-1])) if peaks and peak >= -0.01 else 0
    return {"rms_db": rms, "peak_db": peak, "samples": samples, "silent_s": round(silent, 2), "clipped_samples": clipped}


def analyze(path, expect):
    info = probe(path)
    fmt = info.get("format", {})
    video = next((s for s in info["streams"] if s.get("codec_type") == "video"), None)
    v_start, v_end = stream_window(video, fmt) if video else (0.0, 0.0)
    audio = [s for s in info["streams"] if s.get("codec_type") == "audio"]
    report = {"clip": path, "duration_s": round(float(fmt.get("duration", 0)), 3), "audio_streams": len(audio), "streams": []}
    for i, s in enumerate(audio):
        tags = s.get("tags") or {}
        title = tags.get("title") or tags.get("handler_name") or ""
        a_start, a_end = stream_window(s, fmt)
        entry = {"index": i, "title": title, "codec": s.get("codec_name"), "channels": s.get("channels"),
                 "start_offset_ms": round((a_start - v_start) * 1000), "end_offset_ms": round((a_end - v_end) * 1000)}
        entry.update(levels(path, i))
        duration = max(a_end - a_start, 1e-6)
        entry["silent_fraction"] = round(min(entry["silent_s"] / duration, 1.0), 3)
        report["streams"].append(entry)
    problems = []
    if expect is not None:
        titles = [s["title"] for s in report["streams"]]
        if titles != expect:
            problems.append(f"titles {titles} != expected {expect}")
    for s in report["streams"]:
        if s["clipped_samples"]:
            problems.append(f"stream {s['index']} ({s['title']}): {s['clipped_samples']} samples at full scale")
        if video and max(abs(s["start_offset_ms"]), abs(s["end_offset_ms"])) > 250:
            problems.append(f"stream {s['index']} ({s['title']}): A/V offset start {s['start_offset_ms']} ms end {s['end_offset_ms']} ms")
    report["problems"] = problems
    return report


def show(report):
    print(f"{report['clip']}  ({report['duration_s']} s, {report['audio_streams']} audio streams)")
    for s in report["streams"]:
        rms = "silent" if math.isinf(s["rms_db"]) or s["rms_db"] < SILENCE_DB else f"{s['rms_db']:.1f} dB rms"
        print(f"  a:{s['index']}  {s['title'] or '(no title)':<24} {s['codec']:<5} {rms:<14} peak {s['peak_db']:.1f} dB"
              f"  silent {s['silent_fraction']:.0%}  A/V {s['start_offset_ms']:+d}/{s['end_offset_ms']:+d} ms")
    for p in report["problems"]:
        print(f"  PROBLEM: {p}")
    if not report["problems"]:
        print("  OK")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("clips", nargs="+")
    ap.add_argument("--expect", help="comma-separated expected audio stream titles, in order")
    ap.add_argument("--json", action="store_true")
    a = ap.parse_args()
    expect = [t.strip() for t in a.expect.split(",")] if a.expect else None
    reports = [analyze(c, expect) for c in a.clips]
    if a.json:
        json.dump(reports, sys.stdout, indent=1, default=lambda x: None if isinstance(x, float) and math.isnan(x) else x)
        print()
    else:
        for r in reports:
            show(r)
    return 1 if any(r["problems"] for r in reports) else 0


if __name__ == "__main__":
    sys.exit(main())
