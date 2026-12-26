"""Shared bounded FFmpeg subprocesses and signal decoding."""
import json
import subprocess

import numpy as np

RATE = 8000


def run(*args, timeout=45, **kwargs):
    return subprocess.run(args, check=True, timeout=timeout, **kwargs)


def output(*args, timeout=45):
    return subprocess.check_output(args, timeout=timeout)


def probe(path, *args):
    return json.loads(output("ffprobe", "-v", "error", "-of", "json", *args, path))


def decode(path, index, *, channels=1, seconds=150):
    limit = ("-t", str(seconds)) if seconds is not None else ()
    return np.frombuffer(output(
        "ffmpeg", "-nostdin", "-v", "error", "-threads", "2", "-i", path,
        "-map", f"0:{index}", *limit, "-ac", str(channels), "-ar", str(RATE),
        "-f", "f32le", "-", timeout=45 if seconds is not None else 600), dtype="<f4")


def blocks(samples, size):
    return samples[:len(samples) // size * size].reshape(-1, size)


def runs(labels):
    """Return (label, start block, end block) for each contiguous run."""
    starts = np.r_[0, np.flatnonzero(labels[1:] != labels[:-1]) + 1, len(labels)]
    return [(labels[a].item(), int(a), int(b)) for a, b in zip(starts[:-1], starts[1:]) if a < b]
