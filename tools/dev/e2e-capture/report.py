"""Analyze published files after the private session has shut down."""
import json
from pathlib import Path
import re
import subprocess
import sys

import audio
import health
import overlays
from scenarios import NAMES, entries
import sync

BACKENDS = {
    "gpu": "isolated-hardware (portal+NVIDIA GL+NVENC)",
    "cpu": "isolated-software-encode (portal+NVIDIA GL+x264)",
}
ENCODER_LOGS = {
    "gpu": r"^\[h264_nvenc @ 0x[0-9a-fA-F]+\] Nvenc initialized successfully\s*$",
    "cpu": r"^\[libx264 @ 0x[0-9a-fA-F]+\] profile [^\n]+, level [^\n]+$",
}
UNVERIFIED = "isolated encoder unverified"


def encoder_label(encoder, log):
    initialized = [name for name, pattern in ENCODER_LOGS.items() if re.search(pattern, log, re.M)]
    return BACKENDS[encoder] if initialized == [encoder] else None


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n")


def read_json(path, default):
    return json.loads(path.read_text()) if path.is_file() else default


def analyze_clip(out, entry, actual):
    label = entry["label"]
    if entry["expected_verdict"] == "rejected":
        return {"checks": {
            "outage save rejected": actual.get("actual_verdict") == "rejected",
            "no rejected clip on disk": actual.get("no_clip") is True,
            "engine reported Chat route omission": actual.get("route_omission_evidence") is True,
        }}
    clip = out / "clips" / f"{label}.mp4"
    checks = {"Core published playable candidate": actual.get("actual_verdict") == "published"
              and clip.is_file() and not clip.is_symlink(),
              "Shadowless app playback": actual.get("app_playback") is True,
              "Shadowless app graceful exit": actual.get("app_graceful_exit") is True}
    result = {"checks": checks}
    if not checks["Core published playable candidate"]:
        checks.update(dict.fromkeys(("stream layout and titles", "independent track frequencies",
                                     "audio continuity", "minimum clip duration", "A/V sync"), False))
        return result
    try:
        sound = audio.analyze(clip, entry["expected_tracks"], out / "ffprobe" / f"{label}.json",
                              forbidden_hz=entry.get("forbidden_hz", ()))
        result["audio"] = sound
        checks.update(sound["checks"])
        if entry["scenario"] == 12:
            measured_mute = sound["tracks"].get("Microphone", {}).get("mute_seconds")
            expected_mute = entry["expected_tracks"]["Microphone"]["mute_seconds"]
            checks["Microphone mute window is silent"] = (
                measured_mute is not None and abs(measured_mute - expected_mute) <= audio.MUTE_TOLERANCE)
        checks["minimum clip duration"] = sound["video_duration_seconds"] >= entry["min_duration_seconds"]
        checks["A/V sync"] = False
        game = {7: "osu!", 8: "osu!", 9: "osu!", 10: "App: Game", 12: "PC", 13: "PC"}.get(entry["scenario"], "Game")
        if game in sound["tracks"]:
            result["sync"] = sync.analyze(clip, sound["tracks"][game]["stream_index"])
            checks.update(result["sync"]["checks"])
        if entry["scenario"] == 13:
            checks.update(overlays.inspect_clip(clip))
    except (OSError, ValueError, KeyError, IndexError, subprocess.SubprocessError) as error:
        result["analysis_error"] = str(error)
        checks["analysis completed"] = False
    return result


def scenario(out, number, encoder):
    logs = out / "logs" / str(number)
    observed = read_json(logs / "outcome.json", {})
    capture_check = "Core confirmed live device Dual" if number in (12, 13) else "Core confirmed live dynamic capture"
    expected_checks = ["patched Wayland portal engine probed", capture_check,
                       "Core reports capture stopped"]
    if number == 3:
        expected_checks.append("Music left cleanly")
    elif number == 5:
        expected_checks.append("CPU workers sustained recording")
    elif number == 6:
        expected_checks.append("all saves used one engine process")
    elif number == 12:
        expected_checks += ["PC tone moved to new default output", "GSR observed the default-output switch"]
    elif number == 13:
        expected_checks += ["Core returns the saved overlay scene", "Capture overlays absent from compositor screenshots"]
    checks = dict.fromkeys(expected_checks, False)
    checks.update(observed.get("checks", {}))
    engine_log = logs / "engine.stderr.log"
    backend = None
    if checks["patched Wayland portal engine probed"] and checks[capture_check]:
        if engine_log.is_file():
            backend = encoder_label(encoder, engine_log.read_text(errors="replace"))
    checks["requested encoder verified in engine log"] = backend is not None
    lifecycle = read_json(logs / "lifecycle.json", {"graceful": False, "leaked": {}, "rss": []})
    pulse = logs / "pipewire-pulse.log"
    process_metrics = health.analyze(lifecycle, pulse.read_text(errors="replace") if pulse.is_file() else "")
    process_metrics["checks"]["zero PipeWire-Pulse overruns"] &= pulse.is_file()
    checks.update(process_metrics["checks"])
    result = {"scenario": number, "backend": backend or UNVERIFIED, "encoder_requested": encoder,
              "checks": checks,
              "health": process_metrics, "errors": observed.get("errors", []), "attempts": []}
    exit_file = logs / "session.exit"
    if exit_file.is_file() and exit_file.read_text().strip() != "0":
        result["errors"].append("Sandbox exited with status " + exit_file.read_text().strip())
    if not observed:
        result["errors"].append("No session outcome. See scenario session.log or logs/preflight.log.")
    manifest = entries(number)
    for entry in manifest:
        actual = observed.get("attempts", {}).get(entry["label"], {})
        entry.update(backend=result["backend"], clip=actual.get("clip"),
                     actual_verdict=actual.get("actual_verdict", "not observed"))
        measurement = analyze_clip(out, entry, actual)
        result["attempts"].append({"label": entry["label"], "observed": actual, **measurement})
    result["passed"] = (not result["errors"] and all(checks.values())
                        and all(all(attempt["checks"].values()) for attempt in result["attempts"]))
    write_json(out / "measurements" / f"{number:02d}-{NAMES[number]}.json", result)
    return manifest, result


def verdict(passed):
    return "PASS" if passed else "FAIL"


def report(out, numbers, encoder):
    manifest = {"capture_path": "Wayland ScreenCast portal / private headless sway", "entries": [],
                "encoder_requested": encoder}
    results = []
    for number in numbers:
        items, result = scenario(out, number, encoder)
        manifest["entries"].extend(items)
        results.append(result)
    backend = BACKENDS[encoder] if all(item["backend"] == BACKENDS[encoder] for item in results) else UNVERIFIED
    manifest["backend"] = backend
    write_json(out / "manifest.json", manifest)
    passed = all(item["passed"] for item in results)
    write_json(out / "measurements" / "summary.json", {
        "backend": backend, "encoder_requested": encoder, "passed": passed,
        "scenarios": {item["scenario"]: verdict(item["passed"]) for item in results},
    })
    lines = [f"# Capture results ({backend})", "", f"**{verdict(passed)}**", "",
             f"Requested H.264 encoder mode `{encoder}` through the private Wayland ScreenCast portal.", "",
             "| Scenario | Check | Result |", "| --- | --- | --- |"]
    for item in results:
        name = f'{item["scenario"]} {NAMES[item["scenario"]]}'
        lines.extend(f"| {name} | {check} | {verdict(ok)} |" for check, ok in item["checks"].items())
        for attempt in item["attempts"]:
            lines.extend(f'| {attempt["label"]} | {check} | {verdict(ok)} |'
                         for check, ok in attempt["checks"].items())
        if item["errors"]:
            lines.append(f"| {name} | session completed | FAIL |")
    lines.extend(["", "See the per-scenario JSON and logs for failure details and measured values.", "",
                  "## Remaining hardware validation", "",
                  "- Real Hyprland session with xdg-desktop-portal-hyprland and its interactive picker UI.",
                  "- Physical microphone devices.",
                  "- KMS capture, which requires privileges unavailable to the harness.",
                  "- Real games and applications.", ""])
    (out / "RESULTS.md").write_text("\n".join(lines))
    print(f"{verdict(passed)} ({backend}) — {out / 'RESULTS.md'}")
    return passed


if __name__ == "__main__":
    sys.exit(0 if report(Path(sys.argv[1]), [int(value) for value in sys.argv[3:]], sys.argv[2]) else 1)
