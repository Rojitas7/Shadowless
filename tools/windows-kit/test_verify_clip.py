import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


@unittest.skipUnless(shutil.which("ffmpeg") and shutil.which("ffprobe"), "requires ffmpeg and ffprobe")
class VerifyClipTests(unittest.TestCase):
    def check_clip(self, source, *options, duration="3"):
        with tempfile.TemporaryDirectory() as directory:
            clip = Path(directory) / "fixture.mp4"
            subprocess.run([
                "ffmpeg", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", source,
                *options, "-t", duration, "-c:v", "mpeg4", str(clip),
            ], check=True, capture_output=True)
            verifier = Path(__file__).with_name("verify-clip.py")
            result = subprocess.run([sys.executable, "-I", str(verifier), str(clip)], capture_output=True, text=True)
            self.assertTrue(result.stdout, result.stderr)
            return result.returncode, json.loads(result.stdout)

    def test_changing_video_passes(self):
        code, report = self.check_clip("testsrc2=size=96x64:rate=10")
        self.assertEqual(code, 0, report)
        self.assertGreaterEqual(report["distinct_frame_count"], 3)
        self.assertEqual(report["black_ratio"], 0)

    def test_black_video_fails(self):
        code, report = self.check_clip("color=black:size=96x64:rate=10")
        self.assertEqual(code, 1, report)
        self.assertEqual(report["reason"], "black")
        self.assertEqual(report["black_ratio"], 1)

    def test_frozen_nonblack_frame_fails(self):
        code, report = self.check_clip(
            "testsrc2=size=96x64:rate=10", "-vf", "trim=end_frame=1,tpad=stop_mode=clone:stop_duration=3",
        )
        self.assertEqual(code, 1, report)
        self.assertEqual(report["reason"], "frozen")
        self.assertLess(report["distinct_frame_count"], 3)

    def test_two_seconds_fails(self):
        code, report = self.check_clip("testsrc2=size=96x64:rate=10", duration="2")
        self.assertEqual(code, 1, report)
        self.assertEqual(report["reason"], "too-short")

    def test_audio_only_fails(self):
        code, report = self.check_clip("sine=frequency=440", "-vn")
        self.assertEqual(code, 1, report)
        self.assertEqual(report["reason"], "no-video")
