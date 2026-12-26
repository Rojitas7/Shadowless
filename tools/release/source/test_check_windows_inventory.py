"""Offline CLI tests for the Windows Portable inventory checker."""

import csv
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).with_name("check_windows_inventory.py")


class WindowsInventoryTests(unittest.TestCase):
    def test_coverage_and_confirmed_hashes(self):
        digest = "a" * 64
        other = "b" * 64
        with tempfile.TemporaryDirectory() as scratch:
            pins = Path(scratch) / "pins.tsv"
            members = Path(scratch) / "SHA256SUMS.txt"
            with pins.open("w", newline="") as output:
                writer = csv.writer(output, delimiter="\t", lineterminator="\n")
                writer.writerows([
                    ("platform", "path", "status", "digest"),
                    ("windows", "app.exe", "CONFIRMED", digest),
                    ("windows", "engine/runtime-*.dll", "CONFIRMED", digest),
                    ("windows", "engine/System.*.dll", "UNRESOLVED", ""),
                    ("windows", "absent.dll", "CONFIRMED", digest),
                    ("linux", "linux-only.dll", "CONFIRMED", digest),
                ])
            command = [sys.executable, "-I", str(SCRIPT), "--pins", str(pins), str(members)]
            valid = (
                f"{digest}  app.exe\n{digest} *engine\\runtime-1.dll\n"
                f"{other}  engine/System.Core.dll\n"
            )
            members.write_text(valid, encoding="utf-8-sig")
            result = subprocess.run(command, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

            invalid = valid.replace(f"{digest}  app.exe", f"{other}  app.exe")
            members.write_text(
                invalid + f"{digest}  linux-only.dll\n{digest}  engine/System.sub/orphan.dll\n",
                encoding="utf-8",
            )
            result = subprocess.run(command, capture_output=True, text=True)
            self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
            self.assertIn("HASH MISMATCH app.exe", result.stdout)
            self.assertIn("ORPHAN engine/System.sub/orphan.dll", result.stdout)
            self.assertIn("ORPHAN linux-only.dll", result.stdout)
