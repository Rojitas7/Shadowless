import re
import unittest
from pathlib import Path


class CollectDiagnosticsTests(unittest.TestCase):
    def test_multi_path_test_path_is_not_used_as_a_condition(self):
        # `Test-Path -LiteralPath A, B` returns one bool per path; a two-element array is always truthy in `if`.
        for script in Path(__file__).parents[1].glob("**/*.ps1"):
            for number, line in enumerate(script.read_text(encoding="utf-8-sig").splitlines(), 1):
                for call in re.findall(r"\(Test-Path -LiteralPath [^()]*,[^()]*\)(.{0,12})", line):
                    self.assertIn("-contains", call, f"{script.name}:{number}")

    def test_raw_settings_read_is_scoped_to_detailed_core_settings(self):
        script = Path(__file__).with_name("Collect-Diagnostics.ps1").read_text(encoding="utf-8")
        reads = re.findall(r"(?im)^.*\bGet-Content\b.*$", script)
        self.assertEqual(len(reads), 1)
        self.assertRegex(script, r"(?s)if \(\$Detailed\) \{\s*Save 'settings\.txt' \{.*?"
                                 r"Get-Content -LiteralPath \$settings -Raw -Encoding UTF8")
        self.assertIn("Join-Path $roaming 'core-settings'", script)
        self.assertIsNone(re.search(
            r"\b(?:Copy-Item|ReadAllBytes|ReadAllLines|ReadAllText|GetEnvironmentVariables)\b|\bEnv:",
            # Named environment lookups are used for paths and redaction. Only
            # disallow accessing the environment provider as a collection.
            re.sub(r"\$env:\w+", "", script, flags=re.IGNORECASE),
            re.IGNORECASE,
        ))
