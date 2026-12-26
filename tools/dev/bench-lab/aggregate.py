#!/usr/bin/env python3
"""Aggregate runs/<group>-<rep>/summary.json into a Markdown table (mean ± sd over repetitions, min..max)."""
import json
from pathlib import Path
import re
import statistics
import sys


def fmt(values, digits=1):
    values = [v for v in values if v is not None]
    if not values:
        return "–"
    mean = statistics.fmean(values)
    sd = statistics.stdev(values) if len(values) > 1 else 0
    return f"{mean:.{digits}f} ± {sd:.{digits}f}" if len(values) > 1 else f"{mean:.{digits}f}"


def metrics(s):
    procs = s["processes"]
    role = lambda name, key: sum(e[key] for e in procs.get(name, []))
    clips = s["clips"]
    video = [c["video"] for c in clips if "video" in c]
    sync = [c["sync"] for c in clips if c.get("sync") and c["sync"]["median_offset_ms"] is not None]
    audio = [c["audio"] for c in clips if "audio" in c]
    return {
        "CPU % total": s["totals"].get("cpu_pct"),
        "CPU % engine": role("engine", "cpu_pct"),
        "CPU % app+Core": role("app", "cpu_pct") + role("core", "cpu_pct"),
        "PSS MiB total": s["totals"].get("pss_mib_mean"),
        "RSS MiB total": s["totals"].get("rss_mib_mean"),
        "PSS MiB engine": role("engine", "pss_mib_mean"),
        "PSS MiB app+Core": role("app", "pss_mib_mean") + role("core", "pss_mib_mean"),
        "PSS slope KiB/min (all)": sum(e["pss_slope_kib_per_min"] for v in procs.values() for e in v),
        "ctx switches/s engine": role("engine", "ctx_per_s"),
        "disk write MiB/s": s["totals"].get("write_mib_per_s"),
        "GPU util %": (s.get("gpu_run") or {}).get("gpu_util_pct", {}).get("mean"),
        "NVENC util %": (s.get("gpu_run") or {}).get("enc_util_pct", {}).get("mean"),
        "VRAM over idle MiB": ((s.get("gpu_run") or {}).get("vram_used_mib", {}).get("max") or 0)
                              - ((s.get("gpu_idle") or {}).get("vram_used_mib", {}).get("mean") or 0),
        "GPU temp max °C": (s.get("gpu_run") or {}).get("temp_c", {}).get("max"),
        "repeated frames %": statistics.fmean(v["repeated_pct"] for v in video) if video else None,
        "longest freeze (frames)": max((v["longest_repeat_run"] for v in video), default=None),
        "pts gaps": sum(v["pts_gaps_over_1_5x"] or 0 for v in video) if video else None,
        "audio 440 Hz gaps (10 ms)": sum(a["tone_gap_blocks_10ms"] for a in audio) if audio else None,
        "audio pts jumps": sum(a["pts_discontinuities_over_5ms"] for a in audio) if audio else None,
        "A/V offset median ms": statistics.fmean(x["median_offset_ms"] for x in sync) if sync else None,
        "A/V offset max |ms|": max((x["max_abs_offset_ms"] for x in sync), default=None),
        "clip MB": statistics.fmean(c["bytes"] for c in clips) / 1e6 if clips else None,
        "save latency s (median)": statistics.median(x["seconds"] for x in s["saves"]) if s["saves"] else None,
        "save latency s (max)": max((x["seconds"] for x in s["saves"]), default=None),
        "source mpv drops": (s.get("source_mpv_delta") or {}).get("frame-drop-count"),
        "quit s": s.get("shutdown_s"),
        "leaks (procs+files)": len(s.get("leaked_after_quit") or []) + len(s.get("runtime_leftovers") or []) + len(s.get("tmp_leftovers") or []),
        "errors": len(s["errors"]),
    }


def main(root):
    groups = {}
    for summary in sorted(Path(root).glob("runs/*/summary.json")):
        group = re.sub(r"-\d+$", "", summary.parent.name)
        groups.setdefault(group, []).append(metrics(json.loads(summary.read_text())))
    names = list(groups)
    rows = list(next(iter(groups.values()))[0])
    print("| metric | " + " | ".join(f"{g} (n={len(groups[g])})" for g in names) + " |")
    print("|---|" + "---|" * len(names))
    for row in rows:
        print(f"| {row} | " + " | ".join(fmt([m[row] for m in groups[g]], 3 if "latency" in row or row == "quit s" else 1)
                                       for g in names) + " |")


if __name__ == "__main__":
    main(sys.argv[1])
