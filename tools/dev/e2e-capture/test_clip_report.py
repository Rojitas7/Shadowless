import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


CLI = Path(__file__).resolve().parents[1] / "clip-report.py"


class ClipReportTests(unittest.TestCase):
    def test_untuned_stereo_is_audible_with_opposing_channels(self):
        with tempfile.TemporaryDirectory() as folder:
            clip = Path(folder) / "stereo.mp4"
            subprocess.run([
                "ffmpeg", "-nostdin", "-v", "error",
                "-f", "lavfi", "-i", "testsrc2=s=96x64:r=20:d=1",
                "-f", "lavfi", "-i", "anoisesrc=duration=1:seed=123",
                "-af", "pan=stereo|c0=c0|c1=-1*c0",
                "-c:v", "libx264", "-threads", "1", "-c:a", "aac",
                "-metadata:s:a:0", "handler_name=PC", clip,
            ], check=True, timeout=20)
            first, = json.loads(subprocess.check_output(
                [sys.executable, "-I", CLI, clip, "--json", "--expect-titles", "PC"], timeout=30))
            track, = first["audio"]
            self.assertEqual(track["channels"], 2)
            self.assertEqual(track["title"], "PC")
            self.assertEqual(track["near_silent_fraction"], 0)
            self.assertIsNone(track["dominant_hz"])
            self.assertEqual(first["silent_tracks"], [])
            self.assertEqual(first["missing_titles"], [])

    def test_reports_streams_flags_and_timing_without_changing_inputs(self):
        with tempfile.TemporaryDirectory() as folder:
            clip = Path(folder) / "fixture [acceptance].mkv"
            subprocess.run([
                "ffmpeg", "-nostdin", "-v", "error",
                "-f", "lavfi", "-i", "testsrc2=s=96x64:r=20:d=3",
                "-f", "lavfi", "-i", "sine=frequency=440:duration=3",
                "-f", "lavfi", "-i", "anullsrc=r=48000:cl=mono:d=3",
                "-itsoffset", "0.25", "-f", "lavfi", "-i", "sine=frequency=880:duration=1.5",
                "-filter_complex", "[3:a]aselect='not(between(t,0.4,0.6))'[gap]",
                "-map", "0:v", "-map", "1:a", "-map", "1:a", "-map", "2:a", "-map", "[gap]",
                "-c:v", "libx264", "-threads", "1", "-c:a", "flac",
                "-metadata:s:a:0", "title=PC", "-metadata:s:a:1", "title=Game",
                "-metadata:s:a:2", "title=Music", "-metadata:s:a:3", "title=Microphone",
                clip,
            ], check=True, timeout=20)
            digest = hashlib.sha256(clip.read_bytes()).hexdigest()
            command = [sys.executable, "-I", CLI, clip, "--expect-titles", "PC,Game,Chat,Music,Microphone"]
            reports = subprocess.check_output([*command, clip, "--json"], timeout=30)
            self.assertEqual(reports, subprocess.check_output([*command, clip, "--json"], timeout=30))
            first, second = json.loads(reports)
            self.assertEqual(first, second)
            self.assertIn("matroska", first["container"])
            self.assertAlmostEqual(first["duration_seconds"], 3, delta=0.02)
            self.assertEqual(first["video"]["codec"], "h264")
            self.assertEqual(first["video"]["resolution"], [96, 64])
            self.assertEqual(first["video"]["fps"], 20)
            pc, game, music, mic = first["audio"]
            self.assertEqual([track["index"] for track in first["audio"]], [1, 2, 3, 4])
            self.assertEqual([track["title"] for track in first["audio"]], ["PC", "Game", "Music", "Microphone"])
            self.assertEqual((game["codec"], game["channels"]), ("flac", 1))
            self.assertEqual(pc["dominant_hz"], 440)
            self.assertLess(pc["mean_volume_dbfs"], pc["max_volume_dbfs"])
            self.assertEqual(pc["near_silent_fraction"], 0)
            self.assertEqual(music["near_silent_fraction"], 1)
            self.assertIsNone(music["dominant_hz"])
            self.assertAlmostEqual(mic["duration_seconds"], 1.5, delta=0.04)
            self.assertAlmostEqual(mic["audio_start_minus_video_seconds"], 0.25, delta=0.04)
            self.assertAlmostEqual(mic["start_offset_seconds"], 0.25, delta=0.04)
            self.assertGreater(mic["max_pts_gap_seconds"], 0.15)
            self.assertEqual(first["max_pts_gap_seconds"], mic["max_pts_gap_seconds"])
            self.assertEqual(first["silent_tracks"], [3])
            self.assertEqual(first["short_tracks"], [4])
            self.assertEqual(first["missing_titles"], ["Chat"])
            self.assertEqual(first["duplicate_tracks"][0]["indices"], [1, 2])
            human = subprocess.check_output(command, text=True, timeout=30)
            self.assertIn("Missing title: Chat", human)
            self.assertEqual(hashlib.sha256(clip.read_bytes()).hexdigest(), digest)
            self.assertEqual(list(Path(folder).iterdir()), [clip])
