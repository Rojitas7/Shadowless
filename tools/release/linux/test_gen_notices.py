import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gen_notices as g  # noqa: E402

QI = {
    "libfoo": "Name : libfoo\nVersion : 1.2-1\nURL : https://foo.example\nLicenses : MIT\n",
    "libbar": "Name : libbar\nVersion : 3.0-2\nURL : https://bar.example\nLicenses : LGPL-2.1-or-later AND GPL-2.0-or-later\n",
}
META = {
    "packages": [
        {"id": "p#app@0.1.0", "name": "app", "version": "0.1.0", "source": None, "license": "GPL-2.0-or-later",
         "manifest_path": "/nonexistent/app/Cargo.toml"},
        {"id": "r#dep@1.0.0", "name": "dep", "version": "1.0.0", "source": "registry+https://github.com/rust-lang/crates.io-index",
         "license": "MIT", "manifest_path": "@DEP@/Cargo.toml"},
        {"id": "r#devonly@1.0.0", "name": "devonly", "version": "1.0.0", "source": "registry+x", "license": "MIT",
         "manifest_path": "/nonexistent/devonly/Cargo.toml"},
    ],
    "workspace_members": ["p#app@0.1.0"],
    "resolve": {"nodes": [
        {"id": "p#app@0.1.0", "deps": [
            {"pkg": "r#dep@1.0.0", "dep_kinds": [{"kind": None}]},
            {"pkg": "r#devonly@1.0.0", "dep_kinds": [{"kind": "dev"}]}]},
        {"id": "r#dep@1.0.0", "deps": []}, {"id": "r#devonly@1.0.0", "deps": []}]},
}


class GenTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        t = Path(self.tmp.name)
        self.app, self.repo, self.host, self.lic, self.crate = (t / n for n in ("app", "repo", "host", "lic", "crate"))
        for d in (self.app / "usr/lib", self.app / "usr/bin", self.app / "usr/engine", self.app / "usr/share/doc/shadowless/engine",
                  self.app / LEGACY, self.repo, self.host, self.lic / "libfoo", self.lic / "spdx", self.crate):
            d.mkdir(parents=True, exist_ok=True)
        elf = b"\x7fELF" + b"\0" * 12
        for n in ("libfoo.so.1", "libbar.so.2", "libgone.so.9"):
            (self.app / "usr/lib" / n).write_bytes(elf + n.encode())
        (self.host / "libfoo.so.1").write_bytes(elf + b"libfoo.so.1")
        (self.host / "libbar.so.2").write_bytes(elf + b"different")
        (self.app / "usr/bin/shadowless-core").write_bytes(elf)
        (self.app / "usr/engine/gpu-screen-recorder").write_bytes(elf)
        (self.app / LEGACY / "old.txt").write_text("legacy")
        (self.app / "usr/share/doc/shadowless/engine/UPSTREAM").write_text("url=https://u.example/gsr\ntag=6.2.1\ncommit=abc\nlicense=GPL-3.0-only\n")
        (self.app / "usr/bin/game-catalog.json").write_text("{}")
        (self.lic / "libfoo/LICENSE").write_text("MIT text (c) Foo")
        (self.lic / "spdx/LGPL-2.1-or-later.txt").write_text("LGPL text")
        (self.lic / "spdx/GPL-2.0-or-later.txt").write_text("GPL text")
        (self.crate / "LICENSE-MIT").write_text("MIT (c) dep")
        (self.crate / "Cargo.toml").write_text("")
        (self.repo / "LICENSE").write_text("repo licence")
        meta = json.dumps(META).replace("@DEP@", str(self.crate))
        self.calls = []

        def run(cmd, cwd=None, env=None):
            self.calls.append(cmd)
            if cmd[0] == "pacman" and cmd[1] == "-Qoq":
                name = Path(cmd[2]).name
                return {"libfoo.so.1": (0, "libfoo\n"), "libbar.so.2": (0, "libbar\n")}.get(name, (1, ""))
            if cmd[0] == "pacman" and cmd[1] == "-Qi":
                return (0, QI[cmd[2]]) if cmd[2] in QI else (1, "")
            if cmd[0] == "cargo":
                return 0, meta
            return 127, ""
        self.run = run

    def tearDown(self):
        self.tmp.cleanup()

    def generate(self, out):
        gen = g.Gen(self.app, self.repo, out, run=self.run, host_lib_dirs=[self.host], licenses_dir=self.lic,
                    manifests=["Cargo.toml"])
        gen.run_all()
        return gen

    def test_generation(self):
        out = Path(self.tmp.name) / "out"
        out.mkdir()
        gen = self.generate(out)
        self.assertEqual(gen.unresolved, ["usr/lib/libgone.so.9"])
        self.assertTrue((out / "libfoo/LICENSE").is_file())
        self.assertTrue((out / "libbar/NOTICE-FALLBACK.txt").is_file())
        self.assertTrue((out / "libbar/spdx/GPL-2.0-or-later.txt").is_file())
        rows = [l.split("\t") for l in (out / "INVENTORY.tsv").read_text().splitlines()]
        by_file = {r[0]: r for r in rows}
        self.assertEqual(by_file["usr/lib/libfoo.so.1"][1:4], ["libfoo", "1.2-1", "MIT"])
        self.assertEqual(by_file["usr/lib/libbar.so.2"][5], "spdx-fallback")
        self.assertEqual(by_file["usr/lib/libgone.so.9"][1], "UNRESOLVED")
        self.assertNotIn(LEGACY + "/old.txt", by_file)
        crates = (out / "CRATES.md").read_text()
        self.assertIn("| dep | 1.0.0 | MIT |", crates)
        self.assertNotIn("devonly", crates)
        self.assertIn("MIT (c) dep", crates)
        self.assertTrue((out / "gpu-screen-recorder/SOURCE.txt").is_file())

    def test_deterministic_and_clean(self):
        outs = []
        for n in ("a", "b"):
            out = Path(self.tmp.name) / n
            out.mkdir()
            self.generate(out)
            outs.append(out)
        files = lambda o: sorted(p.relative_to(o).as_posix() for p in o.rglob("*") if p.is_file())
        self.assertEqual(files(outs[0]), files(outs[1]))
        for f in files(outs[0]):
            self.assertEqual((outs[0] / f).read_bytes(), (outs[1] / f).read_bytes(), f)
        for f in ("INVENTORY.tsv", "CRATES.md", "README.md"):
            self.assertNotIn("/home/", (outs[0] / f).read_text())

    def test_license_tokens(self):
        self.assertEqual(g.license_tokens("LGPL-2.1-or-later AND (MIT OR GPL-2.0-only WITH X)"),
                         ["GPL-2.0-only", "LGPL-2.1-or-later", "MIT", "X"])


LEGACY = g.LEGACY_LICENSES

if __name__ == "__main__":
    unittest.main()
