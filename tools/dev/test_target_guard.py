"""Regression test: a Cargo target directory outside the checkout is refused (BUILD_INTEGRITY_040.md).
Run: python3 -I -m unittest discover -s tools/dev -p 'test_target_guard.py'"""
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def build(target_env=None, args=()):
    env = {k: v for k, v in os.environ.items() if k not in ("CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR")}
    if target_env:
        env["CARGO_TARGET_DIR"] = target_env
    return subprocess.run(["cargo", "build", "--quiet", "-p", "shadowless-capture-contracts", *args],
                          cwd=ROOT, env=env, capture_output=True, text=True)


class TargetGuard(unittest.TestCase):
    def test_external_target_dir_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            for r in (build(target_env=tmp), build(args=("--target-dir", tmp))):
                self.assertNotEqual(r.returncode, 0)
                self.assertIn("outside this checkout", r.stderr)

    def test_default_target_inside_the_checkout_builds(self):
        r = build()
        self.assertEqual(r.returncode, 0, r.stderr[-2000:])


if __name__ == "__main__":
    unittest.main()
