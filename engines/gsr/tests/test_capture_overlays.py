"""Exercise the ported decoder and scene update logic without a GPU."""
import importlib.util
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import unittest


ENGINE = os.environ.get("SHADOWLESS_GSR_SRC")


@unittest.skipUnless(ENGINE and Path(ENGINE).is_dir(), "set SHADOWLESS_GSR_SRC")
class CaptureOverlays(unittest.TestCase):
    def test_scene_alpha_aspect_and_gif_timing_and_loop(self):
        lab = Path(__file__).resolve().parents[3] / "tools/dev/e2e-capture"
        sys.path.insert(0, str(lab))
        self.addCleanup(sys.path.remove, str(lab))
        spec = importlib.util.spec_from_file_location("overlay_fixtures", lab / "overlays.py")
        fixtures = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(fixtures)
        with tempfile.TemporaryDirectory() as temp:
            executable = Path(temp) / "capture-overlay-fixture"
            png, gif = fixtures.fixtures(temp)
            flags = shlex.split(subprocess.check_output(
                ["pkg-config", "--cflags", "--libs", "libavformat", "libavcodec", "libavutil", "libswscale"],
                text=True))
            subprocess.run([
                "cc", "-Wall", "-Wextra", "-Werror", "-ffunction-sections", "-fdata-sections",
                "-Wl,--gc-sections", "-I", f"{ENGINE}/src", str(Path(__file__).with_name("capture_overlay_fixture.c")),
                f"{ENGINE}/src/log.c", *flags, "-lpthread", "-lm", "-o", str(executable),
            ], check=True, timeout=30)
            subprocess.run([executable, png, gif], check=True, timeout=10)
