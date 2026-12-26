"""Negative checks for the inert helper store and their weak-check controls."""

import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from helperctl import CAPABILITY, HELPER, MANIFEST, STATE, FixtureError, HelperStore


class NegativeVerificationTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory(dir="/tmp")))
        self.store = HelperStore(self.root)
        self.directory = self.root / "usr/lib/shadowless"
        self.release = self.directory / "release-1"
        self.store.install(1)
        self.verify(1)

    def verify(self, version):
        with self.store.verified_helper(version):
            pass

    def assert_rejected(self, operation, reason, weakened_check):
        def expect_rejection():
            with self.assertRaisesRegex(FixtureError, reason):
                operation()

        expect_rejection()
        # The same assertion must fail because the weakened check admits the fixture.
        with weakened_check, self.assertRaisesRegex(AssertionError, "FixtureError not raised"):
            expect_rejection()

    def test_n01_symlinked_manifest_with_trusted_contents(self):
        manifest = self.release / MANIFEST
        target = self.root / "relocated-manifest.json"
        manifest.rename(target)
        manifest.symlink_to(target)
        real_open = os.open

        def open_following_manifest(path, flags, *args, **kwargs):
            if path == MANIFEST:
                flags &= ~os.O_NOFOLLOW
            return real_open(path, flags, *args, **kwargs)

        self.assert_rejected(
            lambda: self.verify(1), r"manifest\.json",
            patch("helperctl.os.open", side_effect=open_following_manifest),
        )

    def test_n02_identical_replacement_with_old_capability_record(self):
        helper = self.release / HELPER
        old_helper = self.root / "retired-fixture"
        helper.rename(old_helper)
        helper.write_bytes(old_helper.read_bytes())
        helper.chmod(0o755)
        self.assertNotEqual(helper.stat().st_ino, old_helper.stat().st_ino)
        old_record = json.loads((self.release / CAPABILITY).read_bytes())

        self.assert_rejected(
            lambda: self.verify(1), "exact capability record",
            # The weak check trusts the sidecar's identity claim for any inode.
            patch("helperctl._capability_record", return_value=old_record),
        )

    def test_n03_unexpected_capability_metadata(self):
        capability = self.release / CAPABILITY
        record = json.loads(capability.read_bytes())
        record["namespace_root_id"] = 1234
        capability.write_text(json.dumps(record), encoding="ascii")
        read_record = self.store._read_record

        def read_ignoring_namespace(directory, name):
            record = read_record(directory, name)
            if name == CAPABILITY:
                record.pop("namespace_root_id")
            return record

        self.assert_rejected(
            lambda: self.verify(1), "exact capability record",
            patch.object(self.store, "_read_record", side_effect=read_ignoring_namespace),
        )

    def test_n04_staged_release_is_ineligible_after_failed_activation(self):
        with patch("helperctl.os.replace", side_effect=OSError("publication interrupted")):
            with self.assertRaisesRegex(FixtureError, "publication interrupted"):
                self.store.upgrade(2)
        self.verify(1)
        self.assertTrue((self.directory / "release-2" / HELPER).is_file())

        self.assert_rejected(
            lambda: self.verify(2), "version does not match the app",
            # Simulate a verifier that treats the surviving staged release as live.
            patch.object(self.store, "_read_state", return_value={"active": 2}),
        )

    def test_n05_impossible_high_water_state_fails_closed(self):
        state = self.directory / STATE
        record = json.loads(state.read_bytes())
        record["high_water"] = 0
        state.write_text(json.dumps(record), encoding="ascii")

        self.assert_rejected(
            lambda: self.verify(1), "Invalid release state",
            # The weak check accepts any parseable activation record.
            patch.object(self.store, "_read_state", return_value=record),
        )

    def test_n06_failed_rollback_keeps_current_release(self):
        self.store.upgrade(2)
        manifest = self.release / MANIFEST
        original = json.loads(manifest.read_bytes())
        manifest.write_text(json.dumps({**original, "version": 2}), encoding="ascii")
        read_record = self.store._read_record

        def read_with_stale_manifest(directory, name):
            return original if name == MANIFEST else read_record(directory, name)

        # The weak rollback mutates activation state. Check the strict outcome
        # before letting the mutation control attempt that same transition.
        def require_rejection():
            with self.assertRaisesRegex(FixtureError, "Manifest differs"):
                self.store.rollback(1)
            self.verify(2)

        require_rejection()
        with patch.object(self.store, "_read_record", side_effect=read_with_stale_manifest):
            with self.assertRaisesRegex(AssertionError, "FixtureError not raised"):
                require_rejection()
