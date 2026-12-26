import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from helperctl import FixtureError, HelperStore


class HelperStoreTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory(dir="/tmp")))
        self.store = HelperStore(self.root, owner_uid=os.geteuid())
        self.directory = self.root / "usr/lib/shadowless"
        self.release = self.directory / "release-1"
        self.helper = self.release / "gsr-kms-server"
        self.store.install(1)

    def verify(self, version):
        with self.store.verified_helper(version) as helper:
            return helper.read()

    def test_same_uid_cannot_substitute_helper_and_rehash_manifest(self):
        changed = b"substituted fixture"
        self.helper.write_bytes(changed)
        manifest = self.release / "manifest.json"
        record = json.loads(manifest.read_text())
        record["sha256"] = hashlib.sha256(changed).hexdigest()
        manifest.write_text(json.dumps(record))
        with self.assertRaises(FixtureError):
            self.verify(1)

    def test_wrong_owner_or_writable_ancestor_rejected(self):
        wrong_owner = HelperStore(self.root, owner_uid=os.geteuid() + 1)
        with self.assertRaises(FixtureError), wrong_owner.verified_helper(1):
            self.fail("accepted a fixture with the wrong owner")
        (self.root / "usr").chmod(0o775)
        with self.assertRaises(FixtureError):
            self.verify(1)

    def test_changed_helper_cannot_match_trusted_digest(self):
        self.helper.write_bytes(b"modified fixture")
        with self.assertRaises(FixtureError):
            self.verify(1)

    def test_incorrect_executable_mode_rejected(self):
        for mode in (0o644, 0o777, 0o4755):
            with self.subTest(mode=mode):
                self.helper.chmod(mode)
                with self.assertRaises(FixtureError):
                    self.verify(1)

    def test_missing_capability_rejected(self):
        (self.release / "capability.json").unlink()
        with self.assertRaises(FixtureError):
            self.verify(1)

    def test_capability_must_be_exact(self):
        capability = self.release / "capability.json"
        record = json.loads(capability.read_text())
        record["capability"] = "cap_sys_admin+p"
        capability.write_text(json.dumps(record))
        with self.assertRaises(FixtureError):
            self.verify(1)

    def test_toctou_keeps_the_verified_inode_open(self):
        trusted = self.helper.read_bytes()
        replacement = self.root / "replacement"
        replacement.write_bytes(trusted)
        replacement.chmod(0o755)
        inode = self.helper.stat().st_ino

        with self.store.verified_helper(1) as helper:
            replacement.replace(self.helper)
            self.assertEqual(os.fstat(helper.fileno()).st_ino, inode)
            self.assertEqual(helper.read(), trusted)
        with self.assertRaises(FixtureError):
            self.verify(1)  # Identical bytes on the new inode have no capability.

    def test_symlinked_helper_cannot_verify(self):
        target = self.root / "other-helper"
        self.helper.rename(target)
        self.helper.symlink_to(target)
        with self.assertRaises(FixtureError):
            self.verify(1)

    def test_symlinked_ancestor_cannot_redirect_install(self):
        with tempfile.TemporaryDirectory(dir="/tmp") as outside:
            (self.root / "usr").rename(self.root / "saved")
            (self.root / "usr").symlink_to(outside, target_is_directory=True)
            with self.assertRaises(FixtureError):
                self.store.install(2)
            self.assertEqual(list(Path(outside).iterdir()), [])

    def test_hardlinked_helper_cannot_verify(self):
        os.link(self.helper, self.root / "linked-helper")
        with self.assertRaises(FixtureError):
            self.verify(1)

    def test_downgrade_blocked_even_after_explicit_rollback(self):
        self.store.upgrade(3)
        with self.assertRaises(FixtureError):
            self.store.upgrade(2)
        self.store.rollback(1)
        self.assertEqual(self.verify(1), b"Shadowless KMS fixture release 1\n")
        with self.assertRaises(FixtureError):
            self.store.upgrade(2)
        self.store.upgrade(4)
        self.assertEqual(self.verify(4), b"Shadowless KMS fixture release 4\n")

    def test_rollback_requires_the_exact_previous_release(self):
        self.store.upgrade(2)
        self.store.upgrade(3)
        with self.assertRaises(FixtureError):
            self.store.rollback(1)
        self.store.rollback(2)
        with self.assertRaises(FixtureError):
            self.store.rollback(3)
        self.verify(2)

    def test_stale_helper_after_app_update_is_ineligible(self):
        with self.assertRaises(FixtureError):
            self.verify(2)
        self.store.upgrade(2)
        self.assertEqual(self.verify(2), b"Shadowless KMS fixture release 2\n")
        with self.assertRaises(FixtureError):
            self.verify(1)

    def test_failed_atomic_upgrade_preserves_current_release_and_can_retry(self):
        with patch("helperctl.os.replace", side_effect=OSError("activation failed")):
            with self.assertRaises(FixtureError):
                self.store.upgrade(2)
        self.verify(1)
        self.store.upgrade(2)
        self.verify(2)

    def test_uninstall_is_idempotent_and_removes_all_release_files(self):
        self.store.upgrade(2)
        unrelated = self.directory / "unrelated"
        unrelated.write_text("keep")
        self.store.uninstall()
        self.store.uninstall()
        self.assertEqual(list(self.directory.iterdir()), [unrelated])
        with self.assertRaises(FixtureError):
            self.verify(2)
        self.store.install(2)
        self.verify(2)

    def test_cli_uses_a_private_temp_root(self):
        script = Path(__file__).with_name("helperctl.py")
        command = [sys.executable, "-I", script, "--root"]
        with tempfile.TemporaryDirectory(dir="/tmp") as root:
            for op, args in (("install", ["1"]), ("verify", ["1"]),
                             ("upgrade", ["2"]), ("rollback", ["1"]), ("uninstall", [])):
                result = subprocess.run([*command, root, op, *args], capture_output=True)
                self.assertEqual(result.returncode, 0, result.stderr.decode())
        for root in (str(self.directory), str(self.root / "..")):
            result = subprocess.run([*command, root, "install", "1"], capture_output=True)
            self.assertNotEqual(result.returncode, 0)


if __name__ == "__main__":
    unittest.main()
