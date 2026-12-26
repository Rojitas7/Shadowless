#!/usr/bin/env python3
"""Summarize one bench run directory (bench.json, gpu.csv, clips/) into summary.json. Host side, bounded FFmpeg."""
import csv
import json
from pathlib import Path
import re
import subprocess
import sys

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "e2e-capture"))
from media import RATE, blocks, decode, probe  # noqa: E402
import sync  # noqa: E402


def video_metrics(clip):
    w, h = 160, 90
    proc = subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "info", "-threads", "2", "-copyts", "-i", str(clip),
                           "-map", "0:v:0", "-an", "-vf", f"scale={w}:{h}:flags=area,format=gray,showinfo",
                           "-fps_mode", "passthrough", "-f", "rawvideo", "-"],
                          capture_output=True, timeout=120, check=True)
    frames = np.frombuffer(proc.stdout, dtype=np.uint8).reshape(-1, h * w)
    times = np.array([float(t) for t in re.findall(rb"\bpts_time:([\d.eE+-]+)", proc.stderr)])
    same = np.all(frames[1:] == frames[:-1], axis=1)
    flash = frames.mean(axis=1) > 160                   # the 0.2 s white flash is static by design
    repeat = same & ~flash[1:]
    longest = run = 0
    for r in repeat:
        run = run + 1 if r else 0
        longest = max(longest, run)
    deltas = np.diff(times)
    nominal = float(np.median(deltas)) if len(deltas) else 0
    return {"frames": int(len(frames)), "duration_s": round(float(times[-1] - times[0]), 3) if len(times) else 0,
            "repeated_frames": int(repeat.sum()), "repeated_pct": round(100 * float(repeat.mean()), 3) if len(repeat) else 0,
            "longest_repeat_run": int(longest), "pts_gaps_over_1_5x": int((deltas > 1.5 * nominal).sum()) if nominal else None,
            "frame_interval_ms_median": round(1000 * nominal, 3)}


def audio_metrics(clip, index):
    samples = decode(str(clip), index)
    size = RATE // 100
    chunks = blocks(samples, size)
    tone = np.abs(chunks @ np.exp(2j * np.pi * 440 / RATE * np.arange(size))) * 2 / size
    interior = tone[50:-50] if len(tone) > 100 else tone   # ignore the replay cut edges
    gaps = interior < 0.03                                  # the 440 Hz bed is 0.14 peak, continuous
    frames = probe(str(clip), "-select_streams", str(index), "-show_frames", "-show_entries",
                   "frame=best_effort_timestamp_time,nb_samples").get("frames", [])
    ts = np.array([float(f["best_effort_timestamp_time"]) for f in frames])
    dur = np.array([int(f["nb_samples"]) / 48000 for f in frames])
    jumps = np.abs(ts[1:] - (ts[:-1] + dur[:-1])) if len(ts) > 1 else np.array([])
    return {"seconds": round(len(samples) / RATE, 3), "tone_gap_blocks_10ms": int(gaps.sum()),
            "pts_discontinuities_over_5ms": int((jumps > 0.005).sum())}


def clip_metrics(clip):
    meta = probe(str(clip), "-show_streams", "-show_format")
    audio = [s for s in meta["streams"] if s["codec_type"] == "audio"]
    video = [s for s in meta["streams"] if s["codec_type"] == "video"]
    out = {"file": clip.name, "bytes": clip.stat().st_size, "format_duration_s": float(meta["format"]["duration"]),
           "video_codec": video[0]["codec_name"] if video else None,
           "video_size": f'{video[0]["width"]}x{video[0]["height"]}' if video else None,
           "avg_frame_rate": video[0].get("avg_frame_rate") if video else None,
           "audio_streams": [(s["codec_name"], s.get("channels"), s.get("sample_rate")) for s in audio]}
    try:
        out["video"] = video_metrics(clip)
    except Exception as error:  # noqa: BLE001
        out["video_error"] = str(error)
    if audio:
        try:
            out["audio"] = audio_metrics(clip, audio[0]["index"])
            s = sync.analyze(str(clip), audio[0]["index"])
            out["sync"] = {"median_offset_ms": s["median_offset_ms"], "max_abs_offset_ms": s["max_absolute_offset_ms"],
                           "pairs": len(s["offsets_ms"]), "ok": s["checks"]["A/V sync"]}
        except Exception as error:  # noqa: BLE001
            out["audio_error"] = str(error)
    return out


def process_metrics(samples):
    roles = {}
    for row in samples:
        for key, value in row["procs"].items():
            roles.setdefault(key, []).append((row["t"], value))
    per_role, totals = {}, {}
    for key, rows in roles.items():
        role = key.split(":")[0]
        t = np.array([r[0] for r in rows])
        if len(t) < 2:
            continue
        get = lambda name: np.array([r[1][name] for r in rows], dtype=float)
        span = t[-1] - t[0]
        entry = {"seconds": round(float(span), 1),
                 "cpu_pct": round(100 * float(get("cpu_s")[-1] - get("cpu_s")[0]) / span, 2),
                 "rss_mib_mean": round(float(get("rss_kib").mean()) / 1024, 1), "rss_mib_max": round(float(get("rss_kib").max()) / 1024, 1),
                 "pss_mib_mean": round(float(get("pss_kib").mean()) / 1024, 1), "pss_mib_max": round(float(get("pss_kib").max()) / 1024, 1),
                 "pss_slope_kib_per_min": round(float(np.polyfit(t, get("pss_kib"), 1)[0]) * 60, 1),
                 "ctx_per_s": round(float((get("vol_ctx")[-1] + get("invol_ctx")[-1] - get("vol_ctx")[0] - get("invol_ctx")[0]) / span), 1),
                 "threads": int(get("threads")[-1]),
                 "write_mib_per_s": round(float(get("write_bytes")[-1] - get("write_bytes")[0]) / span / 2**20, 3),
                 "read_mib_per_s": round(float(get("read_bytes")[-1] - get("read_bytes")[0]) / span / 2**20, 3)}
        per_role.setdefault(role, []).append(entry)
    for role, entries in per_role.items():
        for name in ("cpu_pct", "rss_mib_mean", "pss_mib_mean", "write_mib_per_s"):
            totals[name] = round(totals.get(name, 0) + sum(e[name] for e in entries), 3)
    return per_role, totals


def gpu_metrics(path, start, end):
    rows = []
    with open(path) as stream:
        for row in csv.reader(stream):
            if not row or row[0].startswith("timestamp"):
                continue
            try:
                epoch = float(row[0])
            except ValueError:
                continue
            if start <= epoch <= end:
                rows.append([float(x) if re.fullmatch(r"\s*[\d.]+\s*", x) else np.nan for x in row[1:6]])
    if not rows:
        return None
    a = np.array(rows)
    names = ["temp_c", "gpu_util_pct", "enc_util_pct", "vram_used_mib", "power_w"]
    return {n: {"mean": round(float(np.nanmean(a[:, i])), 1) if not np.isnan(a[:, i]).all() else None,
                "max": round(float(np.nanmax(a[:, i])), 1) if not np.isnan(a[:, i]).all() else None} for i, n in enumerate(names)} | {"samples": len(a)}


def main(run):
    run = Path(run)
    bench = json.loads((run / "bench.json").read_text()) if (run / "bench.json").exists() else None
    if bench is None:
        print(json.dumps({"error": "no bench.json"}))
        return
    per_role, totals = process_metrics(bench["samples"])
    mpv = [r["mpv"] for r in bench["samples"] if r.get("mpv")]
    window = json.loads((run / "window.json").read_text()) if (run / "window.json").exists() else None
    summary = {"subject": bench["subject"], "config": bench["config"], "errors": bench["errors"],
               "processes": per_role, "totals": totals,
               "source_mpv_delta": {k: mpv[-1][k] - mpv[0][k] for k in mpv[0]} if len(mpv) > 1 and None not in mpv[0].values() else None,
               "saves": bench["saves"], "shutdown_s": bench.get("shutdown_s"),
               "leaked_after_quit": bench.get("leaked_after_quit"), "runtime_leftovers": bench.get("runtime_leftovers"),
               "tmp_leftovers": bench.get("tmp_leftovers"),
               "gpu_idle": gpu_metrics(run / "gpu.csv", window["idle"][0], window["idle"][1]) if window else None,
               "gpu_run": gpu_metrics(run / "gpu.csv", window["run"][0], window["run"][1]) if window else None,
               "clips": [clip_metrics(c) for c in sorted((run / "clips").glob("*.mp4"))]}
    (run / "summary.json").write_text(json.dumps(summary, indent=1))
    print(json.dumps({"subject": summary["subject"], "totals": totals, "errors": summary["errors"]}))


if __name__ == "__main__":
    main(sys.argv[1])
