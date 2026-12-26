#!/usr/bin/env python3
"""Report PipeWire-Pulse overruns, process lifetime and RSS growth from saved logs."""
import argparse
import json
from pathlib import Path
import re
from statistics import median


def analyze(life, pulse):
    overruns = [line for line in pulse.splitlines() if re.search(r"\boverruns?\b", line, re.I)]
    rss = {}
    for key in ("core_kib", "engine_kib"):
        samples = [row[key] for row in life["rss"] if row.get(key) is not None]
        early, late = samples[1:4], samples[-3:]
        baseline = median(early) if early else None
        growth = median(late) - baseline if baseline is not None else None
        peak = max(samples, default=None)
        rss[key] = {"samples": len(samples), "peak_kib": peak, "late_growth_kib": growth,
                    "within_limit": len(samples) >= 5 and peak <= 1024 * 1024
                    and growth <= max(32 * 1024, baseline * 0.20)}
    return {"pulse_overruns": len(overruns), "pulse_overrun_lines": overruns, "rss": rss,
            "checks": {"zero PipeWire-Pulse overruns": not overruns,
                       "RSS bounded": all(row["within_limit"] for row in rss.values()),
                       "graceful stop and no leaked processes": life["graceful"] and not life["leaked"]}}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lifecycle", type=Path)
    parser.add_argument("pulse_log", type=Path)
    args = parser.parse_args()
    print(json.dumps(analyze(json.loads(args.lifecycle.read_text()), args.pulse_log.read_text(errors="replace")),
                     indent=2))
