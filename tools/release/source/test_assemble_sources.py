"""Offline CLI tests. Run with python3 -I -B tools/release/source/test_assemble_sources.py."""

import csv
import hashlib
import io
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import unittest


SCRIPT = Path(__file__).with_name("assemble-sources.py")
COLUMNS = (
    "platform", "kind", "component", "version", "path", "status", "url",
    "tag_or_commit", "digest_algorithm", "digest", "evidence", "archive_path",
    "licence", "binaries", "method", "input_sha256", "payload_sha256",
)
PLATFORMS = ("common", "linux", "windows")


class AssembleTests(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.pins = self.root / "pins.tsv"
        self.cache = self.root / "cache"
        self.out = self.root / "out"
        self.upstream = self.root / "source.tar"
        self.upstream.write_bytes(b"fake upstream source\n")
        self.digest = hashlib.sha256(self.upstream.read_bytes()).hexdigest()
        self.rows = [
            {
                "platform": platform, "kind": "bundle-input", "component": "fake",
                "version": "1.0", "status": "CONFIRMED", "url": self.upstream.as_uri(),
                "digest_algorithm": "sha256", "digest": self.digest,
                "archive_path": "fake/source.tar", "licence": "GPL-2.0-only",
                "binaries": f"{platform}/fake",
            }
            for platform in PLATFORMS
        ]

    def assemble(self, *options):
        with self.pins.open("w", encoding="utf-8", newline="") as stream:
            writer = csv.DictWriter(stream, COLUMNS, delimiter="\t")
            writer.writeheader()
            writer.writerows(self.rows)
        return subprocess.run(
            [
                sys.executable, "-I", "-B", str(SCRIPT), "--pins", str(self.pins),
                "--version", "0.4.0", "--cache", str(self.cache), "--out", str(self.out),
                *options,
            ],
            text=True,
            capture_output=True,
            check=False,
        )

    def check_refused(self, result, error):
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(error, result.stderr)
        self.assertFalse(list(self.out.glob("*.tar.gz")))

    def test_rejects_upstream_hash_mismatch(self):
        self.upstream.write_bytes(b"wrong file")
        self.check_refused(self.assemble(), "checksum mismatch")

    def test_rejects_corrupt_cache(self):
        result = self.assemble()
        self.assertEqual(result.returncode, 0, result.stderr)
        for path in self.cache.iterdir():
            path.write_bytes(b"corrupt")
        for path in self.out.iterdir():
            path.unlink()
        self.check_refused(self.assemble("--offline"), "checksum mismatch")

    def test_local_tree_supplies_offline_input_with_explicit_override_and_cache_fallback(self):
        local_tree = self.root / "prefetch"
        local_file = local_tree / "fake/source.tar"
        local_file.parent.mkdir(parents=True)
        data = self.upstream.read_bytes()
        local_file.write_bytes(data)
        self.cache.mkdir()
        (self.cache / f"sha256-{self.digest}").write_bytes(data)
        self.rows[0]["archive_path"] = "fake/cached.tar"
        self.rows[1]["method"] = "cache-only"
        self.rows[2]["archive_path"] = "fake/override.tar"
        (local_tree / self.rows[2]["archive_path"]).write_bytes(b"wrong file")

        result = self.assemble(
            "--offline", "--local-tree", str(local_tree),
            "--local", f"windows/fake/override.tar={self.upstream}",
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        for row in self.rows:
            with tarfile.open(self.out / f"Shadowless-0.4.0-source-{row['platform']}.tar.gz") as tar:
                self.assertEqual(tar.extractfile(row["archive_path"]).read(), data)

    def test_rejects_local_tree_hash_mismatch_even_with_valid_cache(self):
        local_tree = self.root / "prefetch"
        local_file = local_tree / "fake/source.tar"
        local_file.parent.mkdir(parents=True)
        local_file.write_bytes(b"wrong file")
        self.cache.mkdir()
        (self.cache / f"sha256-{self.digest}").write_bytes(self.upstream.read_bytes())
        self.check_refused(
            self.assemble("--offline", "--local-tree", str(local_tree)), "checksum mismatch"
        )

    def test_rejects_unpinned_input(self):
        self.rows[1]["digest"] = ""
        self.check_refused(self.assemble(), "unpinned")

    def test_rejects_unresolved_input_even_with_digest(self):
        self.rows[1]["status"] = "UNRESOLVED"
        self.check_refused(self.assemble(), "UNRESOLVED")

    def test_budget_is_enforced_before_archive_creation(self):
        self.check_refused(self.assemble("--max-cache-bytes", "5"), "budget")

    def test_checks_original_and_adjusted_pkgbuild(self):
        original = b"pkgname=fake\npkgver=1.0\npkgrel=1\n"
        changed = original.replace(b"pkgrel=1", b"pkgrel=1.1")[:-1]
        for row in self.rows:
            row.update(
                archive_path="fake/PKGBUILD", version="1.0-1.1", method="pkgrel-no-lf",
                digest=hashlib.sha256(changed).hexdigest(),
                input_sha256=hashlib.sha256(original).hexdigest(),
            )
        self.upstream.write_bytes(original + b"# different original")
        self.check_refused(self.assemble(), "original: checksum mismatch")
        self.upstream.write_bytes(original)
        result = self.assemble()
        self.assertEqual(result.returncode, 0, result.stderr)
        with tarfile.open(self.out / "Shadowless-0.4.0-source-linux.tar.gz") as tar:
            self.assertEqual(tar.extractfile("fake/PKGBUILD").read(), changed)

    def test_git_source_matches_makepkg_archive_format(self):
        repo = self.root / "upstream-repo"
        repo.mkdir()

        def git(*args):
            return subprocess.check_output(
                ["git", "-C", str(repo), "-c", "core.abbrev=no", *args],
                stderr=subprocess.PIPE,
            )

        git("init", "--quiet")
        (repo / "code.c").write_text("int main(void) { return 0; }\n", encoding="utf-8")
        git("add", "code.c")
        git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
            "commit", "--quiet", "-m", "Test source")
        git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
            "tag", "-a", "v1.0", "-m", "Test tag")
        expected = git("archive", "--format=tar", "v1.0")
        for row in self.rows:
            row.update(
                url=repo.as_uri(), method="git-source", tag_or_commit="v1.0",
                digest=hashlib.sha256(expected).hexdigest(),
            )
        result = self.assemble()
        self.assertEqual(result.returncode, 0, result.stderr)
        with tarfile.open(self.out / "Shadowless-0.4.0-source-linux.tar.gz") as tar:
            self.assertEqual(tar.extractfile("fake/source.tar").read(), expected)

    def test_archive_is_deterministic_and_documents_correspondence(self):
        for platform in PLATFORMS:
            row = next(row for row in self.rows if row["platform"] == platform)
            self.rows.append(dict(row, archive_path="aaa/source.tar"))
        result = self.assemble()
        self.assertEqual(result.returncode, 0, result.stderr)
        first = {path.name: path.read_bytes() for path in self.out.iterdir()}
        self.assertEqual(len(first), 3)

        self.upstream.unlink()
        self.rows.reverse()
        result = self.assemble("--offline")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(first, {path.name: path.read_bytes() for path in self.out.iterdir()})

        with tarfile.open(fileobj=io.BytesIO(first["Shadowless-0.4.0-source-linux.tar.gz"])) as tar:
            self.assertEqual(tar.getnames(), ["MANIFEST.tsv", "aaa/source.tar", "fake/source.tar"])
            self.assertTrue(all((member.mtime, member.uid, member.gid) == (0, 0, 0) for member in tar))
            manifest = tar.extractfile("MANIFEST.tsv").read().decode()
            self.assertIn(f"fake/source.tar\t{self.digest}\t{self.upstream.as_uri()}\tGPL-2.0-only\tlinux/fake", manifest)


if __name__ == "__main__":
    unittest.main()
