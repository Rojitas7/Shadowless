import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import unittest


TOOL = Path(__file__).resolve().parents[1] / "personal-upgrade.sh"
IMAGE = "Shadowless-0.4.0-linux-x86_64.AppImage"
ENTRY = "io.github.zefth051.Shadowless.desktop"


class PersonalUpgradeTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="sl-personal-upgrade-")
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        self.home = self.base / "my home"
        self.env = {key: value for key, value in os.environ.items()
                    if not key.startswith(("XDG_", "APPIMAGE", "SHADOWLESS_"))}
        self.env.update(HOME=str(self.home), TMPDIR=str(self.base), PERSONAL_UPGRADE_TEST_SCOPE=str(self.base))
        self.installed = self.home / ".local/bin" / IMAGE
        self.write(self.installed, "RC9")
        self.installed.chmod(0o755)
        self.new = self.base / IMAGE
        self.write(self.new, "RC15")
        self.sha = hashlib.sha256(self.new.read_bytes()).hexdigest()
        self.settings = self.home / ".config/Shadowless/core-settings"
        self.tokens = "shortcut_save=Ctrl%2BF9 mic=on audio_routing=dynamic"
        self.write(self.settings, self.tokens + "\n")
        self.legacy = self.home / ".config/Shadowless/Shadowless.conf"
        self.write(self.legacy, "[General]\n")
        self.write(self.home / ".config/Captail/LinuxGsrSpike.conf", "legacy\n")
        self.write(self.home / ".local/state/Shadowless/portal-tokens/portal", "token")
        self.write(self.home / ".local/share/Shadowless/ui", "ui")
        self.write(self.home / ".cache/Shadowless/thumbs/tile", "thumbnail")
        self.write(self.home / ".cache/Shadowless/other", "keep")
        self.clip = self.home / "Videos/Shadowless/A Game/clip.mkv"
        self.write(self.clip, "clip")
        self.entries = [self.home / ".config/autostart" / ENTRY,
                        self.home / ".local/share/applications" / ENTRY]
        for path in self.entries:
            self.write(path, f'[Desktop Entry]\nExec="{self.installed}" --background\n')

    def write(self, path, value):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(value)

    def command(self, *args, succeeds=True):
        result = subprocess.run(["bash", TOOL, *args], env=self.env, text=True,
                                capture_output=True, timeout=20)
        output = result.stdout + result.stderr
        self.assertEqual(result.returncode == 0, succeeds, output)
        return output

    def backup(self):
        return Path(self.command("backup").strip())

    def install(self):
        self.command("install", self.new, self.sha)

    def start_process(self, name="shadowless-core", image=None):
        appdir = self.base / ".mount_fixture"
        exe = appdir / "usr/bin" / name
        exe.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(shutil.which("sleep"), exe)
        process = subprocess.Popen([exe, "30"], env=dict(self.env, APPDIR=str(appdir),
                                   APPIMAGE=str(image or self.installed)))
        self.addCleanup(self.stop_process, process)
        return process

    @staticmethod
    def stop_process(process):
        process.terminate()
        process.wait(timeout=3)

    def test_plan_and_backup(self):
        with self.start_process() as core:
            output = self.command(self.new, self.sha)
            for value in (str(self.installed), str(self.settings), str(core.pid), str(self.legacy),
                          str(self.clip.parent.parent), *map(str, self.entries)):
                self.assertIn(value, output)
            self.assertIn(hashlib.sha256(b"RC9").hexdigest(), output)
            self.assertFalse((self.home / ".local/share/shadowless-backups").exists())
            self.stop_process(core)
        backup = self.backup()
        subprocess.run(["sha256sum", "-c", "MANIFEST.sha256"], cwd=backup, env=self.env,
                       check=True, capture_output=True)
        self.assertEqual((backup / IMAGE).read_text(), "RC9")
        with tarfile.open(backup / "profile.tar") as archive:
            names = archive.getnames()
        for suffix in ("core-settings", "Shadowless.conf", "LinuxGsrSpike.conf", "portal-tokens/portal",
                       "Shadowless/ui", "Shadowless/other", ENTRY):
            self.assertTrue(any(name.endswith(suffix) for name in names), suffix)
        self.assertFalse(any(name.endswith(("clip.mkv", "thumbs/tile")) for name in names))
        manifest = json.loads((backup / "clips.json").read_text())
        self.assertEqual(manifest["file_count"], 1)
        self.assertEqual(manifest["total_bytes"], 4)
        self.assertIn("A Game/clip.mkv", str(manifest))

    def test_custom_xdg_layout_and_legacy_videos_location(self):
        config, data = self.base / "xdg config", self.base / "xdg data"
        self.env.update(XDG_CONFIG_HOME=str(config), XDG_STATE_HOME=str(self.base / "state"),
                        XDG_DATA_HOME=str(data), XDG_CACHE_HOME="relative-is-ignored")
        settings = config / "Shadowless/core-settings"
        clip = self.home / "Library/Captail/old.mkv"
        self.write(settings, self.tokens + "\n")
        self.write(config / "user-dirs.dirs", 'XDG_VIDEOS_DIR="$HOME/Library"\n')
        self.write(clip, "legacy clip")
        self.write(self.base / "state/Shadowless/portal-tokens/portal", "custom token")
        self.write(data / "icons/io.github.zefth051.Shadowless.png", "icon")
        backup = self.backup()
        with tarfile.open(backup / "profile.tar") as archive:
            names = archive.getnames()
        for path in (settings, self.legacy, data / "icons/io.github.zefth051.Shadowless.png"):
            self.assertIn(str(path).lstrip("/"), names)
        manifest = json.loads((backup / "clips.json").read_text())
        self.assertEqual(manifest["root"], str(clip.parent))
        self.assertEqual(manifest["file_count"], 1)

    def test_install_refusals(self):
        self.assertIn("backup", self.command("install", self.new, self.sha, succeeds=False))
        backup = self.backup()
        self.assertIn("SHA-256", self.command("install", self.new, "0" * 64, succeeds=False))
        core = self.start_process()
        self.assertIn("tray", self.command("install", self.new, self.sha, succeeds=False))
        self.assertIn("tray", self.command("rollback", backup, succeeds=False))
        self.stop_process(core)
        (backup / "profile.tar").write_text("damaged")
        self.assertIn("checksum", self.command("install", self.new, self.sha, succeeds=False))
        self.assertEqual(self.installed.read_text(), "RC9")

    def test_install_and_image_only_rollback(self):
        backup = self.backup()
        before = [path.stat().st_mtime_ns for path in self.entries]
        self.install()
        self.assertEqual(self.installed.read_text(), "RC15")
        self.assertTrue(os.access(self.installed, os.X_OK))
        self.assertEqual([path.stat().st_mtime_ns for path in self.entries], before)
        self.assertIn("rollback", (backup / "ROLLBACK.txt").read_text())
        self.settings.write_text("mic=off\n")
        self.command("rollback", backup)
        self.assertEqual(self.installed.read_text(), "RC9")
        self.assertEqual(self.settings.read_text(), "mic=off\n")

    def test_profile_rollback_preserves_nested_clips_and_displaced_profile(self):
        nested = self.settings.parent / "custom clips" / "clip.mkv"
        self.write(nested, "original")
        tokens = self.tokens + " output_root=" + str(nested.parent).replace(" ", "%20")
        self.settings.write_text(tokens + "\n")
        backup = self.backup()
        self.install()
        self.settings.write_text("mic=off\n")
        self.write(nested, "newer clip")
        self.command("rollback", backup, "--restore-profile")
        self.assertEqual(self.installed.read_text(), "RC9")
        self.assertEqual(self.settings.read_text(), tokens + "\n")
        self.assertEqual(nested.read_text(), "newer clip")
        self.assertTrue(any(path.read_text() == "mic=off\n"
                            for path in self.home.rglob("core-settings") if path != self.settings))

    def test_profile_rollback_preserves_symlinks_without_writing_their_targets(self):
        external = self.base / "external"
        self.write(external, "keep")
        link = self.settings.parent / "profile-link"
        link.symlink_to(external)
        backup = self.backup()
        self.install()
        link.unlink()
        self.write(link, "new local file")
        self.command("rollback", backup, "--restore-profile")
        self.assertEqual(link.readlink(), external)
        self.assertEqual(external.read_text(), "keep")

    def test_autostart_quoted_path(self):
        renamed = self.home.with_name("has $ and ` signs")
        self.home.rename(renamed)
        self.env["HOME"] = str(renamed)
        self.installed = renamed / self.installed.relative_to(self.home)
        auto = renamed / self.entries[0].relative_to(self.home)
        quoted = str(self.installed).replace("$", "\\$").replace("`", "\\`")
        auto.write_text(f'[Desktop Entry]\nExec="{quoted}" --background\n')
        self.backup()
        self.install()
        self.start_process()
        self.assertIn("PASS autostart", self.command("verify"))

    def test_verify_reports_changed_key_and_removed_clip(self):
        self.backup()
        self.install()
        self.assertIn("FAIL processes", self.command("verify", succeeds=False))
        self.start_process()
        self.start_process("shadowless-app")
        self.write(self.clip.parent.parent / ".shadowless-spool/active/part.mkv", "active journal")
        self.assertIn("PASS clips", self.command("verify"))
        overlay = self.start_process("shadowless-overlay", image=self.new)
        self.assertIn("FAIL processes", self.command("verify", succeeds=False))
        self.stop_process(overlay)
        # Intended rebind (F8) and a new test clip do not fail verification.
        self.settings.write_text("audio_routing=dynamic mic=on shortcut_save=F8\n")
        self.write(self.clip.parent / "new-test-clip.mkv", "new")
        output = self.command("verify")
        self.assertIn("INFO shortcuts changed (intended rebinds): shortcut_save Ctrl+F9 -> F8", output)
        self.assertIn("1 new", output)
        self.settings.write_text("audio_routing=dynamic\n mic=off shortcut_save=Ctrl%2bF9\n")
        self.clip.unlink()
        output = self.command("verify", succeeds=False)
        self.assertIn("changed: mic", output)
        self.assertNotIn("changed: shortcut_save", output)
        self.assertIn("FAIL clips", output)


if __name__ == "__main__":
    unittest.main()
