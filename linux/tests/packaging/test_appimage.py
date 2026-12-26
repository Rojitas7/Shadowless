import importlib.util
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest

PACKAGING = Path(__file__).resolve().parents[2] / "packaging"
SPEC = importlib.util.spec_from_file_location("build_appimage", PACKAGING / "build_appimage.py")


class AppImageTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.prebuilt = self.root / "prebuilt"
        self.prebuilt.mkdir()
        self.payload = {
            "shadowless-core": "usr/bin/shadowless-core",
            "shadowless-app": "usr/bin/shadowless-app",
            "shadowless-overlay": "usr/bin/shadowless-overlay",
            "game-catalog.json": "usr/bin/game-catalog.json",
            "gpu-screen-recorder": "usr/engine/gpu-screen-recorder",
            "gsr-source.tar.gz": "usr/share/doc/shadowless/engine/gsr-source.tar.gz",
        }
        for name in self.payload:
            (self.prebuilt / name).write_text(name)
        self.app = self.prebuilt / "shadowless-app"
        self.app.write_bytes(b"\0" + "v0.4.0 · abcdef0".encode() + b"\0")
        self.module = importlib.util.module_from_spec(SPEC)
        SPEC.loader.exec_module(self.module)

    def stage(self, appdir):
        self.module.stage_appdir(self.prebuilt, appdir, "0.4.0")

    def test_staging_installs_unified_payload_and_desktop_assets(self):
        appdir = self.root / "AppDir"
        self.stage(appdir)
        for name, relative_target in self.payload.items():
            with self.subTest(name=name):
                target = appdir / relative_target
                self.assertEqual(target.read_bytes(), (self.prebuilt / name).read_bytes())
                if "." not in name:
                    self.assertEqual(stat.S_IMODE(target.stat().st_mode), 0o755)
        desktop = "io.github.zefth051.Shadowless"
        icon = desktop + ".png"
        self.assertTrue((appdir / (desktop + ".desktop")).is_file())
        self.assertEqual((appdir / "usr/share/icons/hicolor/256x256/apps" / icon).read_bytes(),
                         (appdir / icon).read_bytes())
        self.assertEqual((appdir / "AppRun").read_bytes(), (PACKAGING / "AppRun").read_bytes())

    def test_staging_includes_licenses_and_engine_build_inputs(self):
        appdir = self.root / "AppDir"
        self.stage(appdir)
        docs = appdir / "usr/share/doc/shadowless"
        for name in ["LICENSE", "THIRD_PARTY_NOTICES.md", "APPIMAGE.md", "engine/PROVENANCE.md", "engine/UPSTREAM"]:
            self.assertTrue((docs / name).is_file(), name)
        self.assertTrue(list((docs / "licenses").iterdir()))
        self.assertTrue(list((docs / "engine/patches").glob("*.patch")))

    def test_staging_ignores_legacy_build_outputs(self):
        for name in ["gsr-kms-server", "gpu-screen-recorder.bin", "helper-libs/libdrm.so.2",
                     "plugins/libQt6WaylandClient.so", "lib/libssl.so.3", "lib/libcrypto.so.3",
                     "shadowless-input-setup"]:
            legacy = self.prebuilt / name
            legacy.parent.mkdir(parents=True, exist_ok=True)
            legacy.write_text("legacy output")
        appdir = self.root / "AppDir"
        self.stage(appdir)
        self.assertEqual(list((appdir / "usr/engine").iterdir()),
                         [appdir / "usr/engine/gpu-screen-recorder"])
        self.assertFalse((appdir / "usr/plugins").exists())
        self.assertFalse((appdir / "usr/lib").exists())
        self.assertFalse(list(appdir.rglob("shadowless-input-setup")))
        self.assertFalse((appdir / "usr/share/doc/shadowless/gsr-source").exists())

    def test_missing_input_does_not_create_partial_appdir(self):
        appdir = self.root / "AppDir"
        for name in self.payload:
            with self.subTest(name=name):
                source = self.prebuilt / name
                content = source.read_bytes()
                source.unlink()
                try:
                    with self.assertRaisesRegex(FileNotFoundError, name):
                        self.stage(appdir)
                    self.assertFalse(appdir.exists())
                finally:
                    source.write_bytes(content)

    def test_mismatched_app_version_is_rejected_before_staging(self):
        for label in ["v0.4.1 · abcdef0", "v0.4.0-rc8 · abcdef0"]:
            with self.subTest(label=label):
                self.app.write_bytes(label.encode())
                appdir = self.root / "AppDir"
                with self.assertRaisesRegex(ValueError, "version label"):
                    self.stage(appdir)
                self.assertFalse(appdir.exists())

    def test_dirty_app_version_is_rejected_before_staging(self):
        self.app.write_bytes("v0.4.0 · abcdef0+".encode())
        appdir = self.root / "AppDir"
        with self.assertRaisesRegex(ValueError, "clean"):
            self.stage(appdir)
        self.assertFalse(appdir.exists())

    def test_stripping_writes_debug_links_and_keeps_symbols_outside_appdir(self):
        appdir = self.root / "AppDir"
        self.stage(appdir)
        symbols = self.root / "release.symbols"
        fixture = self.root / "fixture"
        subprocess.run(["cc", "-g", "-x", "c", "-o", str(fixture), "-"],
                       input="int main(void) { return 0; }\n", text=True, check=True)
        for name in ["shadowless-core", "shadowless-app", "shadowless-overlay"]:
            shutil.copyfile(fixture, appdir / "usr/bin" / name)
        self.module.strip_symbols(appdir, symbols)
        for name in ["shadowless-core", "shadowless-app", "shadowless-overlay"]:
            with self.subTest(name=name):
                debug = symbols / (name + ".debug")
                self.assertTrue(debug.read_bytes().startswith(b"\x7fELF"))
                self.assertTrue(debug.name.encode() + b"\0" in (appdir / "usr/bin" / name).read_bytes(),
                                f"{name} is missing its debug link")
        self.assertFalse(list(appdir.rglob("*.debug")))

    def test_absolute_library_references_are_bundled_and_refer_by_name(self):
        # Arch links libmpv to /usr/lib/libmujs.so: without a fix the bundle only starts where that exact file exists.
        tools = PACKAGING.parents[1] / ".qa/appimage-tools"
        patchelf = next(tools.glob("*-extracted/squashfs-root/usr/bin/patchelf"), None)
        if patchelf is None:
            self.skipTest("the pinned linuxdeploy (which ships patchelf) is not extracted in .qa/appimage-tools yet")
        host = self.root / "host"
        host.mkdir()
        subprocess.run(["cc", "-shared", "-fPIC", "-o", str(host / "libdep.so"), "-x", "c", "-"],
                       input="int dep(void) { return 7; }\n", text=True, check=True)
        appdir = self.root / "AppDir"
        (appdir / "usr/lib").mkdir(parents=True)
        user = appdir / "usr/lib/libuser.so"
        subprocess.run(["cc", "-shared", "-fPIC", "-o", str(user), "-x", "c", "-", "-x", "none", str(host / "libdep.so")],
                       input="int dep(void); int user(void) { return dep(); }\n", text=True, check=True)
        needed = lambda: subprocess.run([str(patchelf), "--print-needed", str(user)], capture_output=True, text=True,
                                        check=True).stdout.split()
        self.assertIn(str(host / "libdep.so"), needed(), "fixture must reproduce an absolute NEEDED")
        self.module.bundle_absolute_needed(appdir, patchelf)
        self.assertIn("libdep.so", needed())
        self.assertFalse([name for name in needed() if "/" in name])
        self.assertEqual((appdir / "usr/lib/libdep.so").read_bytes(), (host / "libdep.so").read_bytes())
        # A different library already bundled under the same name must stop the build, not be used silently.
        other = self.root / "other"
        other.mkdir()
        subprocess.run(["cc", "-shared", "-fPIC", "-o", str(other / "libdep.so"), "-x", "c", "-"],
                       input="int dep(void) { return 8; }\n", text=True, check=True)
        subprocess.run([str(patchelf), "--replace-needed", "libdep.so", str(other / "libdep.so"), str(user)], check=True)
        with self.assertRaises(ValueError):
            self.module.bundle_absolute_needed(appdir, patchelf)

    def test_staging_never_merges_into_existing_directory(self):
        appdir = self.root / "existing"
        appdir.mkdir()
        (appdir / "keep").write_text("keep")
        with self.assertRaises(FileExistsError):
            self.stage(appdir)
        self.assertEqual((appdir / "keep").read_text(), "keep")

    def test_invalid_version_is_rejected_before_any_download(self):
        result = subprocess.run([sys.executable, str(PACKAGING / "build_appimage.py"),
                                 "--prebuilt", str(self.prebuilt), "--version", "../../escape"],
                                capture_output=True, text=True)
        self.assertEqual(result.returncode, 2)
        self.assertIn("version must be X.Y.Z", result.stderr)

    def test_packaging_refuses_existing_output_directory(self):
        output = self.root / "release"
        output.mkdir()
        (output / "keep").write_text("keep")
        result = subprocess.run([sys.executable, str(PACKAGING / "build_appimage.py"),
                                 "--prebuilt", str(self.prebuilt), "--version", "0.4.0",
                                 "--output-dir", str(output)], capture_output=True, text=True)
        self.assertEqual(result.returncode, 2)
        self.assertIn("release output already exists", result.stderr)
        self.assertEqual(list(output.iterdir()), [output / "keep"])

    def test_dependency_check_reports_missing_tools_without_starting_capture(self):
        appdir = self.root / "AppDir"
        self.stage(appdir)
        result = subprocess.run([str(appdir / "AppRun"), "--check-dependencies"], env={"PATH": str(self.root)}, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("ffmpeg", result.stderr)
        self.assertNotIn("host tool: gpu-screen-recorder", result.stderr)

    def test_host_ffmpeg_does_not_inherit_bundle_library_or_qt_paths(self):
        appdir = self.root / "AppDir"
        self.stage(appdir)
        host = self.root / "host"
        host.mkdir()
        recorder = host / "ffmpeg"
        recorder.write_text('#!/bin/sh\nprintf "%s|%s" "$LD_LIBRARY_PATH" "${QT_PLUGIN_PATH-unset}"\n')
        recorder.chmod(0o755)
        app = appdir / "usr/bin/shadowless-core"
        app.write_text('#!/bin/sh\nexec ffmpeg\n')
        app.chmod(0o755)
        env = dict(os.environ, PATH=str(host), LD_LIBRARY_PATH=str(host), QT_PLUGIN_PATH="host-qt")
        result = subprocess.run([str(appdir / "AppRun"), "--help"], env=env, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, str(host) + "|unset")

    def test_plasma_dependency_check_does_not_require_hyprctl(self):
        appdir = self.root / "AppDir"
        self.stage(appdir)
        host = self.root / "host"
        host.mkdir()
        for name in ["ffmpeg", "ffprobe", "pactl"]:
            tool = host / name
            tool.write_text("#!/bin/sh\nexit 0\n")
            tool.chmod(0o755)
        for desktop, needs_hyprctl in [("KDE", False), ("KDE:Plasma", False), ("Hyprland", True)]:
            with self.subTest(desktop=desktop):
                result = subprocess.run([str(appdir / "AppRun"), "--check-dependencies"],
                                        env={"PATH": str(host), "XDG_CURRENT_DESKTOP": desktop},
                                        capture_output=True, text=True)
                self.assertEqual("host tool: hyprctl" in result.stderr, needs_hyprctl, result.stderr)

    def test_bundled_recorder_wins_over_conflicting_host_recorder(self):
        appdir = self.root / "AppDir"
        self.stage(appdir)
        host = self.root / "host"
        host.mkdir()
        for target, text in [(host / "gpu-screen-recorder", "host"),
                             (appdir / "usr/engine/gpu-screen-recorder", "managed")]:
            target.write_text('#!/bin/sh\nprintf "' + text + '"\n')
            target.chmod(0o755)
        app = appdir / "usr/bin/shadowless-core"
        app.write_text('#!/bin/sh\nexec gpu-screen-recorder\n')
        app.chmod(0o755)
        result = subprocess.run([str(appdir / "AppRun"), "--help"],
                                env=dict(os.environ, PATH=str(host)), capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "managed")

    def test_dependency_check_reports_missing_managed_engine(self):
        appdir = self.root / "AppDir"
        self.stage(appdir)
        self.assertFalse((appdir / "usr/engine/gsr-kms-server").exists(), "0.4 ships no KMS helper")
        (appdir / "usr/engine/gpu-screen-recorder").unlink()
        result = subprocess.run([str(appdir / "AppRun"), "--check-dependencies"],
                                capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("managed recording engine: gpu-screen-recorder", result.stderr)


if __name__ == "__main__":
    unittest.main()
