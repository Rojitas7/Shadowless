"""End-to-end tests of audit_publish.py on a throwaway repository: exceptions waive only the exact reviewed
blob, check and literal; real sensitive content is still rejected. Run: python3 -I -m unittest discover -s tools/ci"""
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
AUDIT = HERE / "audit_publish.py"
SECRETS = HERE.parent / "check_secrets.py"
KEY = "-----BEGIN OPENSSH " + "PRIVATE KEY-----"


def git(repo, *args):
    return subprocess.run(["git", *args], cwd=repo, check=True, capture_output=True, text=True).stdout.strip()


class Repo(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.repo = Path(tmp.name) / "repo"
        self.repo.mkdir()
        git(self.repo, "init", "-q", "-b", "mirror")
        git(self.repo, "config", "user.name", "t")
        git(self.repo, "config", "user.email", "t@users.noreply.github.com")
        (self.repo / "tools").mkdir()
        shutil.copy(SECRETS, self.repo / "tools/check_secrets.py")
        wf = self.repo / ".github/workflows"
        wf.mkdir(parents=True)
        (wf / "ci.yml").write_text("on: workflow_dispatch\npermissions:\n  contents: read\njobs: {}\n")
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "-m", "base")
        # The published state and the development ref both sit at the base commit.
        git(self.repo, "update-ref", "refs/remotes/pub/mirror", "HEAD")
        git(self.repo, "branch", "devref")
        self.exceptions = Path(tmp.name) / "exceptions.tsv"
        self.exceptions.write_text("")

    def publish(self, files):
        for name, data in files.items():
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data if isinstance(data, bytes) else data.encode())
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "-m", "change")

    def blob(self, name):
        return git(self.repo, "rev-parse", f"HEAD:{name}")

    def allow(self, *rows):
        self.exceptions.write_text("".join("\t".join(r) + "\n" for r in rows))

    def audit(self):
        r = subprocess.run([sys.executable, "-I", str(AUDIT), "--dev", "devref", "--remote", "pub",
                            "--exceptions", str(self.exceptions), str(self.repo)],
                           capture_output=True, text=True, env={**os.environ, "RUSTUP_TOOLCHAIN": "stable"})
        return r.returncode, [l for l in r.stdout.splitlines() if l.startswith("BLOCKER")], r.stdout


class AuditExceptions(Repo):
    def test_personal_path_blocks_without_an_exception(self):
        self.publish({"t.rs": 'let p = "/home/u/x";\n'})
        code, blockers, _ = self.audit()
        self.assertEqual(code, 1)
        self.assertTrue(any("personal/local data in t.rs" in b for b in blockers))

    def test_exact_exception_waives_only_that_literal(self):
        self.publish({"t.rs": 'let p = "/home/u/x";\n'})
        self.allow(("t.rs", self.blob("t.rs"), "personal", "/home/u", "fictional home in a test fixture"))
        code, blockers, out = self.audit()
        self.assertEqual((code, blockers), (0, []), out)
        self.assertIn("exception personal t.rs", out)

    def test_another_home_in_the_same_reviewed_file_still_blocks(self):
        self.publish({"t.rs": 'let p = "/home/u/x"; let q = "/home/realperson/y";\n'})
        self.allow(("t.rs", self.blob("t.rs"), "personal", "/home/u", "fictional home in a test fixture"))
        code, blockers, _ = self.audit()
        self.assertEqual(code, 1)
        self.assertTrue(any("/home/realperson" in b for b in blockers))

    def test_changed_content_is_audited_again(self):
        self.publish({"t.rs": 'let p = "/home/u/x";\n'})
        old = self.blob("t.rs")
        git(self.repo, "update-ref", "refs/remotes/pub/mirror", "HEAD")  # the reviewed version is already public
        self.publish({"t.rs": 'let p = "/home/u/y";\n'})
        self.allow(("t.rs", old, "personal", "/home/u", "fictional home in a test fixture"))
        code, blockers, out = self.audit()
        self.assertEqual(code, 1)
        self.assertTrue(any("personal/local data in t.rs" in b for b in blockers))
        self.assertIn("not applied", out)

    def test_secret_in_a_file_with_a_personal_exception_still_blocks(self):
        self.publish({"t.py": f'HOME = "/home/u"\nKEY = """{KEY}"""\n'})
        self.allow(("t.py", self.blob("t.py"), "personal", "/home/u", "fictional home in a test fixture"))
        code, blockers, _ = self.audit()
        self.assertEqual(code, 1)
        self.assertTrue(any("secret-looking string in t.py" in b for b in blockers))

    def test_security_wording_and_secrets_cannot_be_excepted(self):
        self.publish({"a.rs": "// runs pkexec\n"})
        for check in ("security", "secrets", "token", "history"):
            self.allow(("a.rs", self.blob("a.rs"), check, "", "an attempt to waive a protected check"))
            code, blockers, _ = self.audit()
            self.assertEqual(code, 1)
            self.assertTrue(any("invalid exception line" in b for b in blockers), check)
            self.assertTrue(any("unreleased-security wording in a.rs" in b for b in blockers), check)

    def test_globs_directories_and_short_justifications_are_rejected(self):
        self.publish({"assets/x.bin": b"\0\1\2"})
        h = self.blob("assets/x.bin")
        for row in (("assets/*", h, "binary", "", "first-party asset reviewed"),
                    ("assets/", h, "binary", "", "first-party asset reviewed"),
                    ("assets/x.bin", h, "binary", "", "ok")):
            self.allow(row)
            code, blockers, _ = self.audit()
            self.assertEqual(code, 1)
            self.assertTrue(any("invalid exception line" in b for b in blockers), row)

    def test_binary_needs_its_exact_blob(self):
        self.publish({"assets/x.png": b"\x89PNG\0\0data"})
        code, blockers, _ = self.audit()
        self.assertTrue(any("binary content in assets/x.png" in b for b in blockers))
        self.allow(("assets/x.png", self.blob("assets/x.png"), "binary", "", "first-party icon, same artwork as the public .ico"))
        code, blockers, out = self.audit()
        self.assertEqual((code, blockers), (0, []), out)


class PrivateTarget(Repo):
    def audit_private(self):
        r = subprocess.run([sys.executable, "-I", str(AUDIT), "--private-target", "--dev", "devref", "--remote", "pub",
                            "--exceptions", str(self.exceptions), str(self.repo)], capture_output=True, text=True)
        return r.returncode, [l for l in r.stdout.splitlines() if l.startswith("BLOCKER")], r.stdout

    def test_private_target_only_downgrades_security_wording(self):
        self.publish({"a.rs": "// runs pkexec\n"})
        code, blockers, out = self.audit_private()
        self.assertEqual((code, blockers), (0, []), out)
        self.assertIn("WARN:    unreleased-security wording in a.rs", out)

    def test_private_target_still_blocks_personal_data_and_secrets(self):
        self.publish({"a.rs": '// pkexec\nlet p = "/home/realperson/x";\n', "k.txt": KEY + "\n"})
        code, blockers, _ = self.audit_private()
        self.assertEqual(code, 1)
        self.assertTrue(any("personal/local data in a.rs" in b for b in blockers))
        self.assertTrue(any("check_secrets --history" in b for b in blockers))


class SecretHistoryScope(Repo):
    def test_secret_in_published_history_blocks_even_after_removal(self):
        self.publish({"k.txt": KEY + "\n"})
        self.publish({"k.txt": "gone\n"})
        code, blockers, _ = self.audit()
        self.assertEqual(code, 1)
        self.assertTrue(any("check_secrets --history" in b for b in blockers))

    def test_secret_only_on_an_unpublished_private_branch_is_not_part_of_this_push(self):
        git(self.repo, "checkout", "-q", "-b", "private")
        self.publish({"k.txt": KEY + "\n"})
        git(self.repo, "checkout", "-q", "mirror")
        self.publish({"ok.txt": "fine\n"})
        code, blockers, out = self.audit()
        self.assertEqual((code, blockers), (0, []), out)


if __name__ == "__main__":
    unittest.main()
