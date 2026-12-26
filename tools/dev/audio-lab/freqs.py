#!/usr/bin/env python3
"""Which synthetic tones does an audio stream contain? usage: freqs.py <file> [stream-index] -> JSON {hz: level_db} for the lab tones."""
import json, subprocess, sys, numpy as np
TONES = {"Discord": 440, "Spotify": 660, "Celeste": 880, "Firefox": 1100, "Mic": 220, "System": 1320, "Other": 1540}
def analyse(path, stream=0, start=0.0, dur=None):
    cmd = ["ffmpeg", "-v", "error", "-ss", str(start)] + (["-t", str(dur)] if dur else []) + ["-i", path, "-map", f"0:a:{stream}", "-ac", "1", "-ar", "48000", "-f", "f32le", "-"]
    raw = subprocess.run(cmd, capture_output=True).stdout
    x = np.frombuffer(raw, dtype=np.float32)
    if len(x) < 4800: return {n: -120.0 for n in TONES}, 0.0
    w = np.hanning(len(x)); spec = np.abs(np.fft.rfft(x * w)) / (len(x) / 4)
    freqs = np.fft.rfftfreq(len(x), 1 / 48000); out = {}
    for name, hz in TONES.items():
        band = (freqs > hz - 15) & (freqs < hz + 15)
        out[name] = round(20 * np.log10(max(spec[band].max(), 1e-6)), 1)
    return out, len(x) / 48000
if __name__ == "__main__":
    a = sys.argv
    levels, secs = analyse(a[1], int(a[2]) if len(a) > 2 else 0, float(a[3]) if len(a) > 3 else 0.0, float(a[4]) if len(a) > 4 else None)
    print(json.dumps({"seconds": round(secs, 2), "tones_db": levels, "present": [n for n, v in levels.items() if v > -40]}))
