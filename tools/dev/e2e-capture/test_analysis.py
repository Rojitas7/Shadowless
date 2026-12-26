import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch

HERE = Path(__file__).resolve().parent


class AnalysisTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.path = Path(self.temp.name)

    def tool(self, name, *args):
        return json.loads(subprocess.check_output(
            [sys.executable, HERE / (name + ".py"), *map(str, args)], timeout=30))

    def fixture(self, delay=0):
        clip = self.path / "fixture.mp4"
        video = "color=black:s=160x90:r=30:d=8,drawbox=c=white:t=fill:enable='lt(mod(t,2),0.20)'"
        sound = (f"aevalsrc='0.15*sin(2*PI*440*t)+0.30*sin(2*PI*2400*t)"
                 f"*lt(mod(t+{2-delay},2),0.20)':s=48000:d=8")
        mic = "aevalsrc='0.15*sin(2*PI*1000*t)*not(between(t,2,4))':s=48000:d=8"
        subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", video,
                        "-f", "lavfi", "-i", sound, "-f", "lavfi", "-i", mic,
                        "-map", "0:v", "-map", "1:a", "-map", "2:a",
                        "-c:v", "libx264", "-threads", "2", "-c:a", "aac",
                        "-metadata:s:a:0", "handler_name=App: Game",
                        "-metadata:s:a:1", "handler_name=Microphone", clip],
                       check=True, timeout=20)
        return clip

    def test_engine_rejects_non_portal_targets_and_probe_bypasses(self):
        for args in ((), ("-w", "focused"), ("-w", "DP-1"), ("-w", "0x123"),
                     ("-w", "portal", "-w", "portal"), ("-w", "DP-1", "-w", "portal"),
                     ("-w", "portal", "-w"), ("--info", "-w", "DP-1")):
            with self.subTest(args=args):
                result = subprocess.run([HERE / "engine.sh", *args], capture_output=True, timeout=5)
                self.assertEqual(result.returncode, 2, result.stderr)
                self.assertIn(b"refusing", result.stderr)

    def test_encoder_label_requires_successful_initialization(self):
        from report import encoder_label

        nvenc = "[h264_nvenc @ 0x1234] Nvenc initialized successfully"
        x264 = "[libx264 @ 0x5678] profile High, level 3.1, 4:2:0, 8-bit"
        self.assertEqual(encoder_label("gpu", nvenc),
                         "isolated-hardware (portal+NVIDIA GL+NVENC)")
        self.assertEqual(encoder_label("cpu", x264),
                         "isolated-software-encode (portal+NVIDIA GL+x264)")
        self.assertIsNone(encoder_label("gpu", "[h264_nvenc @ 0x1234] Cannot load libcuda.so.1"))
        self.assertIsNone(encoder_label("gpu", x264))
        self.assertIsNone(encoder_label("gpu", nvenc + "\n" + x264))

    def test_independent_tracks_and_intentional_silence(self):
        clip = self.fixture()
        expectations = self.path / "tracks.json"
        expectations.write_text(json.dumps({
            "App: Game": {"hz": 440, "pattern": "tone"},
            "Microphone": {"hz": 1000, "pattern": "tone-silence-tone"},
        }))
        result = self.tool("audio", clip, expectations, self.path / "probe.json")
        self.assertTrue(all(result["checks"].values()), result)
        self.assertAlmostEqual(result["tracks"]["Microphone"]["dominant_hz"], 1000, delta=10)

    def test_forbidden_tone_must_be_below_threshold_on_every_track(self):
        import audio

        result = audio.analyze(self.fixture(), {
            "App: Game": {"hz": 440, "pattern": "tone"},
            "Microphone": {"hz": 1000, "pattern": "tone-silence-tone"},
        }, self.path / "probe.json", forbidden_hz=(880, 1000))
        self.assertTrue(result["checks"]["880 Hz below silence threshold on every track"])
        self.assertFalse(result["checks"]["1000 Hz below silence threshold on every track"])

    def test_late_stem_may_omit_edge_packets(self):
        clip = self.path / "late.mp4"
        subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", "color=s=160x90:d=8",
                        "-itsoffset", "2", "-f", "lavfi", "-i", "sine=f=880:r=48000:d=3",
                        "-c:v", "libx264", "-threads", "2", "-c:a", "aac",
                        "-metadata:s:a:0", "handler_name=Music", clip], check=True, timeout=20)
        expected = self.path / "tracks.json"
        expected.write_text('{"Music":{"hz":880,"pattern":"silence-tone-silence"}}')
        result = self.tool("audio", clip, expected, self.path / "probe.json")
        self.assertTrue(result["checks"]["audio continuity"], result)

    def test_unexpected_dropout_and_wrong_track_title_fail(self):
        clip = self.fixture()
        expectations = self.path / "tracks.json"
        expectations.write_text(json.dumps({
            "App: Game": {"hz": 440, "pattern": "tone"},
            "Microphone": {"hz": 1000, "pattern": "tone"},
        }))
        result = self.tool("audio", clip, expectations, self.path / "probe.json")
        self.assertFalse(result["checks"]["audio continuity"])
        expectations.write_text('{"Wrong title":{"hz":440,"pattern":"tone"}}')
        self.assertFalse(self.tool("audio", clip, expectations, self.path / "probe.json")
                         ["checks"]["stream layout and titles"])

    def test_sync_measures_offset_and_rejects_excess(self):
        self.assertAlmostEqual(self.tool("sync", self.fixture(0.12), 1)["median_offset_ms"], 120, delta=35)
        (self.path / "fixture.mp4").unlink()
        self.assertFalse(self.tool("sync", self.fixture(0.38), 1)["checks"]["A/V sync"])

    def test_route_rejection_requires_matching_terminal_omission(self):
        log = self.path / "engine.stderr.log"
        log.write_text('gsr info: shadowless-engine-contract: shadowless-audio-replay-finalized: '
                       '{"success":false,"omitted":[{"title":"Chat","reason":"route-unavailable"}]}\n')
        self.assertTrue(self.tool("route", log, "Chat")["route_omission_evidence"])
        self.assertFalse(self.tool("route", log, "Music")["route_omission_evidence"])

    def test_process_and_pulse_checks(self):
        pulse = self.path / "pulse.log"
        pulse.write_text("normal startup\nclient stream: overrun, skipping 8 bytes\n")
        life = self.path / "life.json"
        life.write_text(json.dumps({"graceful": True, "leaked": [], "rss": [
            {"seconds": i * 3, "core_kib": 1000, "engine_kib": 10000 + i * 12000}
            for i in range(10)
        ]}))
        result = self.tool("health", life, pulse)
        self.assertEqual(result["pulse_overruns"], 1)
        self.assertFalse(result["checks"]["RSS bounded"])
        self.assertTrue(result["checks"]["graceful stop and no leaked processes"])


class ClipRegressionTests(unittest.TestCase):
    def inspect(self, quiet_start, duration, expected, *, frame_count=160):
        import audio
        import numpy as np

        sample_times = np.arange(frame_count * 800) / 8000
        pcm = 0.15 * np.sin(2 * np.pi * 1000 * sample_times)
        pcm[(sample_times >= quiet_start) & (sample_times < quiet_start + duration)] = 0
        frames = [{"best_effort_timestamp_time": i / 10, "nb_samples": 800}
                  for i in range(frame_count)]
        with patch.object(audio, "decode", return_value=pcm):
            return audio.inspect_track(None, {"index": 1, "sample_rate": 8000}, frames,
                                       expected, 0, 16)

    def test_dropout_duration_across_window_alignment(self):
        expected = {"pattern": "tone", "hz": 1000}
        for start, duration, passes in [(4.1, 0.1, True), (0.052, 0.3, False),
                                        (4.052, 0.3, False)]:
            with self.subTest(start=start, duration=duration):
                self.assertEqual(self.inspect(start, duration, expected)["continuity"], passes)

    def test_empty_expected_track_fails_analysis(self):
        import audio

        meta = {"streams": [
            {"index": 0, "codec_type": "video", "codec_name": "h264"},
            {"index": 1, "codec_type": "audio", "tags": {"handler_name": "Game"}},
        ], "format": {"duration": "16"}}
        with (patch.object(audio, "probe", side_effect=[meta, {}]),
              patch.object(audio, "decode") as decode):
            result = audio.analyze(None, {"Game": {"pattern": "tone", "hz": 440}},
                                   SimpleNamespace(write_text=lambda _: None))
        decode.assert_not_called()
        self.assertTrue(result["checks"]["stream layout and titles"])
        self.assertFalse(result["tracks"]["Game"]["continuity"])
        self.assertFalse(result["checks"]["independent track frequencies"])
        self.assertFalse(result["checks"]["audio continuity"])

    def test_forbidden_tone_uses_silence_threshold_even_under_another_tone(self):
        import audio
        import numpy as np

        time = np.arange(8000) / 8000
        frames = [{"best_effort_timestamp_time": i / 10, "nb_samples": 800} for i in range(10)]
        stream = {"index": 1, "sample_rate": 8000}
        expected = {"pattern": "tone", "hz": 440}
        for rms in (audio.SILENCE / 2, audio.SILENCE * 2):
            pcm = .15 * np.sin(2 * np.pi * 440 * time) + np.sqrt(2) * rms * np.sin(2 * np.pi * 880 * time)
            with patch.object(audio, "decode", return_value=pcm):
                result = audio.inspect_track(None, stream, frames, expected, 0, 1, forbidden_hz=(880,))
            self.assertAlmostEqual(result["forbidden_tone_rms"][880], rms, delta=1e-5)

    def test_scenario_mute_requires_three_second_phase(self):
        from scenarios import entries

        expected = entries(2)[0]["expected_tracks"]["Microphone"]
        for duration, passes in [(3.0, True), (0.4, False), (4.0, False)]:
            with self.subTest(duration=duration):
                self.assertEqual(self.inspect(4.0, duration, expected)["continuity"], passes)

    def test_scenario_13_expects_device_dual(self):
        import report
        from scenarios import entries

        for entry in entries(13):
            self.assertEqual(entry["expected_tracks"], {"PC": {"hz": 440, "pattern": "tone"}})
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory)
            (out / "measurements").mkdir()
            _, result = report.scenario(out, 13, "gpu")
            self.assertIn("Core confirmed live device Dual", result["checks"])
            self.assertNotIn("Core confirmed live dynamic capture", result["checks"])

    def test_malformed_shutdown_reply_still_cleans_up_and_logs(self):
        import session

        for payload in ("{", "null", "{}"):
            with self.subTest(payload=payload):
                written = {}
                stopped = []
                target = session.Session.__new__(session.Session)
                child = SimpleNamespace(proc=SimpleNamespace(poll=lambda: None),
                                        stop=lambda: stopped.append(True) or True)
                target.core = child
                target.children = [child]
                target.finished = SimpleNamespace(set=lambda: None)
                target.event_stream = target.events = None
                target.baseline = {}
                target.samples = []
                target.result = {"errors": []}
                class Logs:
                    def __truediv__(self, name):
                        return SimpleNamespace(write_text=lambda value: written.update({name: json.loads(value)}))
                target.logs = Logs()
                with (patch.multiple(target, setup=lambda: None, start_sources=lambda: None,
                                     start_core=lambda: None, exercise=lambda: None,
                                     req=lambda *_: f"capture-state {payload}"),
                      patch.object(session, "processes", return_value={})):
                    target.execute()
                self.assertEqual(stopped, [True])
                self.assertFalse(written["lifecycle.json"]["graceful"])
                self.assertIn("Core shutdown", written["outcome.json"]["errors"][0])


if __name__ == "__main__":
    unittest.main()
