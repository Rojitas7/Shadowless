"""Expected published MP4 tracks and outcomes for every scenario."""
REPLAY_SECONDS = 16
MIC_MUTE_SECONDS = 3
RECORD_SECONDS = 65
NAMES = {
    1: "instant-replay",
    2: "microphone-mute",
    3: "app-join-leave",
    4: "route-interruption",
    5: "continuous-under-load",
    6: "repeated-saves",
    7: "owner-dynamic-selected-output",
    8: "owner-auto-selected-output",
    9: "owner-reconnect-unplug",
    10: "excluded-app-low-disk",
    11: "excluded-app-overflow",
    12: "dual-device-switch",
    13: "capture-overlays",
}
OVERFLOW_APP = "Overflow"
OVERFLOW_HZ = 1320
EXCLUDED_HZ = 880
# Scenario 10: Groups mode with Music explicitly excluded and a 256 MiB clips filesystem, so Core cannot combine the
# tracks and keeps the recorder's per-application original. The excluded app must be silent there (engine patch 0414).
EXCLUDED_TRACKS = {
    "App: Game": {"hz": 440, "pattern": "tone"},
    "App: Chat": {"hz": 660, "pattern": "tone"},
    "App (off): Music": {"hz": None, "pattern": "silence"},
    "PC (other)": {"hz": None, "pattern": "silence"},
}
# Scenarios 7 and 8 mirror a migrated 0.3.7 owner profile: real application names (no group rules), an explicitly
# selected output device, a second output device, a browser joining and leaving, a stream moved between outputs.
OWNER_APPS = {"osu!": 440, "WEBRTC VoiceEngine": 660, "discord": 1320, "spotify": 880, "Zen": 550}
OWNER_MIC_HZ = 1000
BASE_TRACKS = {
    "Game": {"hz": 440, "pattern": "tone"},
    "Chat": {"hz": 660, "pattern": "tone"},
    "Music": {"hz": 880, "pattern": "tone"},
    "PC (other)": {"hz": None, "pattern": "silence"},
}


def owner_tracks(number):
    # 7 (explicit dynamic) and 8 (automatic routing) expect the same per-application clip: 0.3 parity. RC9 6fec74b
    # recorded Microphone + one "PC" track for 8, holding only the apps left on the selected output.
    tracks = {name: {"hz": hz, "pattern": "tone"} for name, hz in OWNER_APPS.items()}
    tracks["Zen"]["pattern"] = "silence-tone-silence"
    tracks["Microphone"] = {"hz": OWNER_MIC_HZ, "pattern": "tone"}
    tracks["PC (other)"] = {"hz": None, "pattern": "silence"}
    return tracks


def reconnect_tracks():
    # 9: the selected output is a device that is unplugged and replugged (spotify plays on it), the microphone device
    # disappears and returns, and Discord's voice engine restarts its stream. Every source keeps its own track.
    tracks = owner_tracks(9)
    del tracks["Zen"]
    tracks["WEBRTC VoiceEngine"]["pattern"] = "tone-silence-tone"
    tracks["Microphone"]["pattern"] = "tone-silence-tone"
    tracks["spotify"]["max_dropout"] = 1.0   # the stream is moved off the vanished device and back
    return tracks


def entries(number):
    if number == 13:
        return [
            {"scenario": 13, "label": f"13-capture-overlays-{mode}", "expected_verdict": "published",
             "min_duration_seconds": 5, "expected_tracks": {"PC": {"hz": 440, "pattern": "tone"}}}
            for mode in ("replay", "recording")
        ]
    if number == 12:
        return [{
            "scenario": 12, "label": "12-dual-device-switch", "expected_verdict": "published",
            "min_duration_seconds": REPLAY_SECONDS - 2,
            "expected_tracks": {
                "PC": {"hz": 440, "pattern": "tone"},
                "Microphone": {"hz": OWNER_MIC_HZ, "pattern": "tone-silence-tone", "mute_seconds": MIC_MUTE_SECONDS},
            },
        }]
    if number == 11:
        return [
            {"scenario": number, "label": f"11-{NAMES[number]}-{suffix}",
             "expected_verdict": "published", "min_duration_seconds": 5,
             "expected_tracks": {
                 "Game": {"hz": 440, "pattern": "tone"},
                 "Chat": {"hz": 660, "pattern": "tone"},
                 "PC (other)": remainder,
             },
             "forbidden_hz": forbidden}
            for suffix, remainder, forbidden in (
                ("before-toggle", {"hz": OVERFLOW_HZ, "pattern": "tone"}, [EXCLUDED_HZ]),
                ("after-toggle", {"hz": None, "pattern": "silence"}, [EXCLUDED_HZ, OVERFLOW_HZ]),
            )
        ]
    tracks = ({key: value.copy() for key, value in EXCLUDED_TRACKS.items()} if number == 10
              else {key: value.copy() for key, value in BASE_TRACKS.items()} if number < 7
              else reconnect_tracks() if number == 9 else owner_tracks(number))
    if number == 2:
        tracks["Microphone"] = {"hz": 1000, "pattern": "tone-silence-tone",
                                "mute_seconds": MIC_MUTE_SECONDS}
    if number == 3:
        tracks["Music"]["pattern"] = "silence-tone-silence"
    if number == 5:
        # A recording starts with capture: app stems attach after their first dynamic
        # route (engine 0.5 s debounce plus link setup), so allow that bounded lead.
        for track in tracks.values():
            track["max_lead"] = 0.75
    prefix = f"{number:02d}-{NAMES[number]}"
    variants = {4: [("outage", "rejected"), ("recovered", "published")],
                6: [("save-1", "published"), ("save-2", "published"), ("save-3", "published")]}
    return [
        {"scenario": number, "label": prefix + ("-" + suffix if suffix else ""),
         "expected_verdict": verdict, "expected_tracks": tracks if verdict == "published" else {},
         "min_duration_seconds": RECORD_SECONDS - 1 if number == 5 else 5}
        for suffix, verdict in variants.get(number, [("", "published")])
    ]
