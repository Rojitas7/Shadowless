#!/usr/bin/env python3
"""Guardrails for tools/release/windows/linux-cross/."""

from __future__ import annotations

import pathlib
import unittest

LINUX_CROSS_DIR = pathlib.Path(__file__).resolve().parent
FORBIDDEN_PREFIX = "/" + "home/"


class LinuxCrossHygieneTests(unittest.TestCase):
    def test_no_personal_home_paths(self) -> None:
        offenders: list[str] = []
        for path in sorted(LINUX_CROSS_DIR.rglob("*")):
            if not path.is_file() or "__pycache__" in path.parts:
                continue
            text = path.read_text(encoding="utf-8", errors="replace")
            if FORBIDDEN_PREFIX in text:
                offenders.append(str(path.relative_to(LINUX_CROSS_DIR)))
        self.assertEqual(
            offenders,
            [],
            f"Found hardcoded personal home path in: {offenders}",
        )


if __name__ == "__main__":
    unittest.main()
