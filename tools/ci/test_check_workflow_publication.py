from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


GUARD = Path(__file__).with_name("check_workflow_publication.py")


class WorkflowPublicationTests(unittest.TestCase):
    def run_guard(self, workflows):
        with tempfile.TemporaryDirectory() as directory:
            for name, body in workflows.items():
                Path(directory, name).write_text(body, encoding="utf-8")
            return subprocess.run(
                [sys.executable, "-I", str(GUARD), directory],
                capture_output=True, text=True,
            )

    def test_validation_and_artifact_steps(self):
        result = self.run_guard({"ci.yml": """
# Never run git push here.
jobs:
  build:
    steps:
      - uses: actions/checkout@checkout-ref
      - run: git fetch origin
      - run: python3 tools/check_secrets.py --history
      - uses: actions/upload-artifact@artifact-ref
"""})
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_publication_actions_and_commands(self):
        for step in (
            'uses: actions/create-release@v1',
            'uses: "softprops/action-gh-release@v2"',
            'uses: mathieudutour/github-tag-action@v6',
            'uses: ./.github/workflows/reusable.yml',
            'uses:\n        softprops/action-gh-release@v2',
            'run: gh release create v1',
            'run: |\n          & gh.exe "release" create v1',
            'run: >-\n          gh\n          release upload v1 file',
            'run: git tag -a v1',
            'run: git -C repo push origin HEAD',
            'run: |\n          git \\\n            push origin HEAD',
            '{run: git push origin HEAD}',
            '{uses: ncipollo/release-action@v1}',
        ):
            with self.subTest(step=step):
                result = self.run_guard({
                    "ci.yml": "steps:\n  - run: git status\n",
                    "publish.yml": f"steps:\n  - {step}\n",
                })
                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                self.assertIn("publish.yml:", result.stdout)

    def test_empty_directory_fails_closed(self):
        result = self.run_guard({})
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("No workflows", result.stdout)
