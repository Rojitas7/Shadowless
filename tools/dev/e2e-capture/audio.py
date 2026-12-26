#!/usr/bin/env python3
"""Probe layout and independently measure audio spectra, sample counts and gaps."""
import argparse
from collections import Counter, defaultdict
from fractions import Fraction
from itertools import combinations
import json
import math
from pathlib import Path

import numpy as np

from media import RATE, blocks, decode, probe, runs

WINDOW = 0.1
SILENCE_WINDOW = 0.005
DROPOUT_SECONDS = 0.3
MUTE_TOLERANCE = 0.5
SILENCE = 0.008
SOURCES = (440, 550, 660, 880, 1000, 1320)


def window_spectrum(chunks):
    window = np.hanning(chunks.shape[-1])
    spectrum = np.abs(np.fft.rfft(chunks * window, axis=-1))
    rms = np.sqrt(np.mean(chunks ** 2, axis=-1))
    return window, spectrum, rms


def audio_frames(path):
    frames = defaultdict(list)
    for frame in probe(path, "-select_streams", "a", "-show_frames", "-show_entries",
                       "frame=stream_index,best_effort_timestamp_time,nb_samples").get("frames", []):
        if frame.get("best_effort_timestamp_time") not in (None, "N/A") and "nb_samples" in frame:
            frames[frame["stream_index"]].append(frame)
    return frames


def frame_timing(stream, frames):
    starts = np.array([float(frame["best_effort_timestamp_time"]) for frame in frames])
    counts = np.array([int(frame["nb_samples"]) for frame in frames])
    sample_rate = int(stream["sample_rate"])
    return starts, counts, sample_rate, np.diff(starts) - counts[:-1] / sample_rate


def silence_metrics(samples, expected_phases):
    size = round(RATE * SILENCE_WINDOW)
    quiet_blocks = np.mean(blocks(samples, size) ** 2, axis=1) < SILENCE ** 2
    quiet = [(a, b) for silent, a, b in runs(quiet_blocks) if silent]
    intentional = set()
    durations = []
    for label, start, end in expected_phases:
        if label != "silence":
            continue
        lo = round(start * WINDOW / SILENCE_WINDOW)
        hi = round(end * WINDOW / SILENCE_WINDOW)
        overlap, match = max(
            ((min(hi, b) - max(lo, a), i) for i, (a, b) in enumerate(quiet)),
            default=(0, None))
        if overlap > 0:
            intentional.add(match)
            a, b = quiet[match]
            durations.append((b - a) * SILENCE_WINDOW)
    longest = max((b - a for i, (a, b) in enumerate(quiet) if i not in intentional), default=0)
    return longest * SILENCE_WINDOW, durations


def inspect_track(path, stream, frames, expected, video_start, video_duration, forbidden_hz=()):
    samples = decode(path, stream["index"]) if frames else np.empty(0)
    if samples.size == 0:
        return {"stream_index": stream["index"], "dominant_hz": None,
                "independent": False, "continuity": False,
                "decoded_samples_at_8khz": 0, "error": "No decoded audio samples"}
    starts, counts, sample_rate, gaps = frame_timing(stream, frames)
    pattern = expected["pattern"].split("-")
    lead = starts[0] - video_start
    tail = video_start + video_duration - (starts[-1] + counts[-1] / sample_rate)
    # Late or departing stems can represent silence by omitting edge packets.
    # Analyze the resulting silence in situ and retain the raw sample counts.
    lead_pad = round(min(150, max(0, lead)) * RATE) if pattern[0] == "silence" else 0
    tail_pad = round(min(150, max(0, tail)) * RATE) if pattern[-1] == "silence" else 0
    padded = np.pad(samples, (lead_pad, tail_pad))
    chunks = blocks(padded, round(WINDOW * RATE))
    window, spectrum, rms = window_spectrum(chunks)
    forbidden_rms = {
        hz: float(spectrum[:, round(hz * WINDOW)].max() * np.sqrt(2) / window.sum())
        for hz in forbidden_hz
    } if len(spectrum) else {}
    frequencies = np.fft.rfftfreq(chunks.shape[1], 1 / RATE)
    audible = rms >= SILENCE
    hz = expected["hz"]
    peaks = frequencies[np.argmax(spectrum[:, :int(2000 * WINDOW)], axis=1)]
    dominant = float(np.median(peaks[audible])) if audible.any() else None
    wanted = spectrum[:, round(hz * WINDOW)] if hz else np.zeros(len(chunks))
    other = np.max([spectrum[:, round(f * WINDOW)] for f in SOURCES if f != hz], axis=0)
    tone = audible & (abs(peaks - (hz or 0)) <= 10) & (wanted > 4 * other)
    # Every lab source whose bin stands out of the noise floor in at least 30 % of the audible windows: shows which
    # sources a (possibly mixed) track really carries, so a source recorded on two tracks is visible.
    # A source counts when its bin is within 40 dB of the window's strongest bin (codec noise sits 65-110 dB below).
    floor = spectrum.max(axis=1) * 0.01
    present = [f for f in SOURCES if audible.any()
               and float((spectrum[audible, round(f * WINDOW)] > floor[audible]).mean()) >= 0.3]
    states = np.where(tone, "tone", np.where(audible, "other", "silence"))
    spans = runs(states)
    # Keep brief silence inside a tone phase for the independent dropout check.
    for i, (label, a, b) in enumerate(spans[1:-1], 1):
        if label == "silence" and b - a < 3 and spans[i - 1][0] == spans[i + 1][0] == "tone":
            states[a:b] = "tone"
    phases = [(label, a, b) for label, a, b in runs(states) if b - a >= 3]
    significant = [label for label, _, _ in phases]
    dropout, silence_durations = silence_metrics(padded, phases if significant == pattern else [])
    mute_seconds = expected.get("mute_seconds")
    mute_ok = (mute_seconds is None or len(silence_durations) == 1
               and abs(silence_durations[0] - mute_seconds) <= MUTE_TOLERANCE)
    # A dropout can straddle two partial buckets. At most one full bucket is lost.
    dropout_ok = pattern == ["silence"] or dropout < expected.get("max_dropout", DROPOUT_SECONDS) - SILENCE_WINDOW
    if pattern == ["tone"]:
        pattern_ok = significant == pattern and bool(len(tone)) and float(tone.mean()) >= 0.92
    elif pattern == ["silence"]:
        pattern_ok = significant == pattern and bool(len(audible)) and float(audible.mean()) <= 0.02
    elif pattern == ["mixed"]:
        pattern_ok = bool(len(audible)) and float(audible.mean()) >= 0.92
    else:
        pattern_ok = significant == pattern
    max_gap = float(max(0.0, gaps.max(initial=0)))
    frame_seconds = float(counts.sum()) / sample_rate
    duration = float(stream.get("duration", frame_seconds))
    lead_limit = video_duration if pattern[0] == "silence" else expected.get("max_lead", 0.25)
    tail_limit = video_duration if pattern[-1] == "silence" else 0.35
    timeline_ok = (len(starts) >= 2 and max_gap <= 0.065
                   and gaps.min(initial=0) >= -0.065
                   and abs(len(samples) / RATE - duration) <= 0.12
                   and abs(frame_seconds - duration) <= 0.12
                   and -0.25 <= lead <= lead_limit and -0.25 <= tail <= tail_limit)
    return {
        "stream_index": stream["index"], "dominant_hz": dominant, "present_hz": present,
        **({"forbidden_tone_rms": forbidden_rms} if forbidden_hz else {}),
        "independent": (set(expected.get("contains", ())) <= set(present) if pattern == ["mixed"] else
                        dominant is None if hz is None else
                        dominant is not None and abs(dominant - hz) <= 10
                        and int(tone.sum()) >= 3 and int((audible & ~tone).sum()) <= max(2, int(tone.sum() * .04))),
        "continuity": bool(timeline_ok and pattern_ok and dropout_ok and mute_ok),
        "max_pts_gap_seconds": max_gap,
        "max_dropout_seconds": None if pattern == ["silence"] else dropout,
        "mute_seconds": silence_durations[0] if mute_seconds is not None and len(silence_durations) == 1 else None,
        "audio_start_minus_video_seconds": float(lead), "video_tail_minus_audio_seconds": float(tail),
        "decoded_samples_at_8khz": len(samples), "source_samples": int(counts.sum()),
        "duration_seconds": duration, "video_duration_seconds": video_duration,
        "runs": [{"state": label, "from": a * WINDOW, "to": b * WINDOW}
                 for label, a, b in spans], "significant_pattern": significant,
    }


def analyze(path, expected, probe_path, forbidden_hz=()):
    metadata = probe(path, "-show_streams", "-show_format")
    probe_path.write_text(json.dumps(metadata, indent=2) + "\n")
    streams = metadata["streams"]
    video = [stream for stream in streams if stream["codec_type"] == "video"]
    audio = [stream for stream in streams if stream["codec_type"] == "audio"]
    titles = [stream.get("tags", {}).get("handler_name", "") for stream in audio]
    layout = (len(video) == 1 and video[0]["codec_name"] == "h264"
              and len(streams) == 1 + len(audio) and Counter(titles) == Counter(expected.keys()))
    frames = audio_frames(path)
    video_duration = float((video[0] if video else {}).get("duration", metadata["format"]["duration"]))
    video_start = float((video[0] if video else {}).get("start_time", 0))
    tracks = {title: inspect_track(path, stream, frames[stream["index"]], expected[title],
                                   video_start, video_duration, forbidden_hz)
              for title, stream in zip(titles, audio) if title in expected}
    carriers = Counter(f for t in tracks.values() for f in t.get("present_hz", ()))
    exclusions = {
        f"{hz} Hz below silence threshold on every track": layout and all(
            track.get("forbidden_tone_rms", {}).get(hz, float("inf")) < SILENCE for track in tracks.values())
        for hz in forbidden_hz
    }
    return {"titles": titles, "tracks": tracks, "video_duration_seconds": video_duration,
            "layout_tag": metadata["format"].get("tags", {}).get("shadowless_audio_layout"),
            "checks": {"no source recorded on two tracks": all(n == 1 for n in carriers.values()),
                       "stream layout and titles": layout,
                       "independent track frequencies": layout and all(t["independent"] for t in tracks.values()),
                       "audio continuity": layout and all(t["continuity"] for t in tracks.values()),
                       **exclusions}}


def seconds(value):
    return float(value) if value not in (None, "N/A") else None


def video_report(path, stream, container):
    start = seconds(stream.get("start_time"))
    duration = seconds(stream.get("duration"))
    if duration is None or start is None:
        # Matroska often has no video stream duration. Use presentation times,
        # since the container duration can include longer audio tracks.
        packets = probe(path, "-select_streams", str(stream["index"]), "-show_packets",
                        "-show_entries", "packet=pts_time,duration_time").get("packets", [])
        spans = [(pts, pts + (seconds(packet.get("duration_time")) or 0))
                 for packet in packets if (pts := seconds(packet.get("pts_time"))) is not None]
        if spans:
            start = min(pts for pts, _ in spans) if start is None else start
            duration = max(end for _, end in spans) - start if duration is None else duration
    rate = stream.get("avg_frame_rate", "0/0")
    if rate in ("0/0", "0/1"):
        rate = stream.get("r_frame_rate", "0/0")
    return {
        "codec": stream.get("codec_name"), "resolution": [stream["width"], stream["height"]],
        "fps": float(Fraction(rate)) if rate not in ("0/0", "0/1") else None,
        "start_seconds": start if start is not None else seconds(container.get("start_time")),
        "duration_seconds": duration,
    }


def volume_dbfs(amplitude):
    return 20 * math.log10(amplitude) if amplitude > 0 else None


def signal_report(samples):
    size = round(WINDOW * RATE)
    full_length = len(samples) // size * size
    chunks = samples[:full_length].T.reshape(samples.shape[1], -1, size)
    audible_count = 0
    tonal_bins = []
    # Bound intermediate FFT arrays even for long recordings.
    for offset in range(0, chunks.shape[-2], 1024):
        _, spectrum, rms = window_spectrum(chunks[..., offset:offset + 1024, :])
        audible = rms.max(axis=0) >= SILENCE
        audible_count += int(audible.sum())
        power = (spectrum[:, audible] ** 2).sum(axis=0)
        power[:, 0] = 0
        peaks = power.argmax(axis=1)
        strongest = power[np.arange(len(peaks)), peaks]
        concentrated = (strongest > 0) & (strongest >= 0.45 * power.sum(axis=1))
        tonal_bins.extend(peaks[concentrated].tolist())
    dominant = None
    if tonal_bins:
        peak = Counter(tonal_bins).most_common(1)[0][0]
        if sum(abs(candidate - peak) <= 1 for candidate in tonal_bins) >= 0.75 * audible_count:
            dominant = peak / WINDOW
    mean = np.sqrt(np.einsum("ij,ij->", samples, samples, dtype=np.float64) / samples.size) if samples.size else 0
    peak = max(samples.max(initial=0), -samples.min(initial=0))
    window_count = chunks.shape[-2]
    tail = samples[full_length:]
    if tail.size:
        window_count += 1
        audible_count += int(np.sqrt((tail ** 2).mean(axis=0)).max() >= SILENCE)
    return {
        "mean_volume_dbfs": volume_dbfs(mean), "max_volume_dbfs": volume_dbfs(peak),
        "near_silent_fraction": (window_count - audible_count) / window_count if window_count else None,
        "dominant_hz": dominant,
    }


def duplicate_tracks(tracks, signals, silent):
    duplicates = []
    active = [track for track in tracks if track["index"] not in silent and track["start_seconds"] is not None]
    for left, right in combinations(active, 2):
        a, b = (signals[track["index"]] for track in (left, right))
        shift = round((right["start_seconds"] - left["start_seconds"]) * RATE)
        a_start, b_start = max(0, shift), max(0, -shift)
        overlap = min(len(a) - a_start, len(b) - b_start)
        if overlap < max(RATE / 4, 0.5 * max(len(a), len(b))):
            continue
        a, b = a[a_start:a_start + overlap], b[b_start:b_start + overlap]
        if a.shape[1] != b.shape[1]:
            a, b = a.mean(axis=1, keepdims=True), b.mean(axis=1, keepdims=True)
        a, b = a - a.mean(axis=0), b - b.mean(axis=0)
        norm = np.linalg.norm(a) * np.linalg.norm(b)
        if norm:
            score = float(np.clip(np.vdot(a, b) / norm, -1, 1))
            if score >= 0.98:
                duplicates.append({"indices": [left["index"], right["index"]], "correlation": round(score, 5)})
    return duplicates


def clip_report(path, expected_titles):
    metadata = probe(path, "-show_streams", "-show_format")
    container = metadata["format"]
    streams = metadata["streams"]
    video_stream = next((stream for stream in streams if stream["codec_type"] == "video"
                         and not stream.get("disposition", {}).get("attached_pic")), None)
    video = video_report(path, video_stream, container) if video_stream else None
    video_start = video["start_seconds"] if video else None
    video_duration = video["duration_seconds"] if video else None
    clip_start = seconds(container.get("start_time"))
    frames = audio_frames(path)
    tracks, signals, silent, short = [], {}, [], []
    for stream in (stream for stream in streams if stream["codec_type"] == "audio"):
        index, channels = stream["index"], stream["channels"]
        samples = decode(path, index, channels=channels, seconds=None).reshape(-1, channels)
        signals[index] = samples
        starts, counts, rate, gaps = frame_timing(stream, frames[index])
        start = float(starts[0]) if len(starts) else seconds(stream.get("start_time"))
        duration = seconds(stream.get("duration"))
        if duration is None and len(starts):
            duration = float(starts[-1] + counts[-1] / rate - starts[0])
        tags = {key.casefold(): value for key, value in stream.get("tags", {}).items()}
        title = tags.get("title") or tags.get("handler_name", "")
        metrics = signal_report(samples)
        if metrics["near_silent_fraction"] in (None, 1):
            silent.append(index)
        if video_duration and duration is not None and video_duration - duration > max(0.5, video_duration * 0.2):
            short.append(index)
        tracks.append({
            "index": index, "title": title if title != "SoundHandler" else "", "codec": stream["codec_name"],
            "channels": channels, "duration_seconds": duration, "start_seconds": start,
            "start_offset_seconds": start - clip_start if start is not None and clip_start is not None else None,
            "audio_start_minus_video_seconds": start - video_start if start is not None and video_start is not None else None,
            "max_pts_gap_seconds": float(gaps.max(initial=0)) if len(starts) >= 2 else None,
            **metrics,
        })
    offsets = [track["audio_start_minus_video_seconds"] for track in tracks
               if track["audio_start_minus_video_seconds"] is not None]
    gaps = [track["max_pts_gap_seconds"] for track in tracks if track["max_pts_gap_seconds"] is not None]
    return {
        "clip": str(path), "container": container.get("format_name"),
        "duration_seconds": seconds(container.get("duration")), "video": video, "audio": tracks,
        "max_pts_gap_seconds": max(gaps, default=None),
        "audio_start_minus_video_seconds": min(offsets, default=None),
        "silent_tracks": silent, "short_tracks": short,
        "duplicate_tracks": duplicate_tracks(tracks, signals, silent),
        "missing_titles": list((Counter(expected_titles) - Counter(track["title"] for track in tracks)).elements()),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("clip", type=Path)
    parser.add_argument("expected_tracks", type=Path)
    parser.add_argument("ffprobe_out", type=Path)
    args = parser.parse_args()
    print(json.dumps(analyze(args.clip, json.loads(args.expected_tracks.read_text()), args.ffprobe_out), indent=2))
