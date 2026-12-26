#!/usr/bin/env python3
"""Simulate a KMS helper lifecycle in a private Linux /tmp fixture."""

import argparse
from contextlib import ExitStack, contextmanager, suppress
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import uuid


HELPER = "gsr-kms-server"
MANIFEST = "manifest.json"
CAPABILITY = "capability.json"
STATE = "state.json"
CAPABILITY_VALUE = "cap_sys_admin+ep"
DIRECTORY_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
RELEASE_NAME = re.compile(r"release-[1-9][0-9]{0,9}")
STATE_TEMP_NAME = re.compile(r"state-[0-9a-f]{32}\.tmp")


class FixtureError(Exception):
    """The operation cannot safely proceed."""


def _valid_version(version):
    return type(version) is int and 0 < version <= 2**31 - 1


def _fixture_payload(version):
    return f"Shadowless KMS fixture release {version}\n".encode("ascii")


def _digest(payload):
    return hashlib.sha256(payload).hexdigest()


def _json_bytes(record):
    return json.dumps(record, sort_keys=True).encode("ascii") + b"\n"


def _write_file(directory, name, contents, mode=0o644):
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW
    with os.fdopen(os.open(name, flags, 0o600, dir_fd=directory), "wb") as file:
        file.write(contents)
        file.flush()
        os.fchmod(file.fileno(), mode)
        os.fsync(file.fileno())
        return os.fstat(file.fileno())


def _capability_record(info):
    return {"capability": CAPABILITY_VALUE, "device": info.st_dev, "inode": info.st_ino}


class HelperStore:
    def __init__(self, root, owner_uid=None):
        self.root = Path(root)
        self.owner_uid = os.geteuid() if owner_uid is None else owner_uid

    def _check_owner(self, info, name):
        if info.st_uid != self.owner_uid or info.st_mode & 0o022:
            raise FixtureError(f"Untrusted owner or write permissions: {name}")

    @contextmanager
    def _directory(self, parent, name, create=False):
        if create:
            try:
                os.mkdir(name, 0o755, dir_fd=parent)
            except FileExistsError:
                pass
            else:
                os.fsync(parent)
        fd = os.open(name, DIRECTORY_FLAGS, dir_fd=parent)
        try:
            self._check_owner(os.fstat(fd), name)
            yield fd
        finally:
            os.close(fd)

    @contextmanager
    def _store(self, *, create=False, read_only=False, missing_ok=False):
        if self.root.parent != Path("/tmp") or self.root.name == "..":
            raise FixtureError("--root must be a private temporary directory directly under /tmp")
        if self.owner_uid != os.geteuid() and not read_only:
            raise FixtureError("A fixture can only be written by its selected owner")

        try:
            with ExitStack() as stack:
                tmp = os.open("/tmp", DIRECTORY_FLAGS)
                stack.callback(os.close, tmp)
                root = stack.enter_context(self._directory(tmp, self.root.name))
                if stat.S_IMODE(os.fstat(root).st_mode) != 0o700:
                    raise FixtureError("--root must have mode 0700")
                fcntl.flock(root, fcntl.LOCK_SH if read_only else fcntl.LOCK_EX)
                directory = root
                try:
                    for name in ("usr", "lib", "shadowless"):
                        directory = stack.enter_context(self._directory(directory, name, create))
                except FileNotFoundError:
                    if not missing_ok:
                        raise
                    directory = None
                yield directory
        except OSError as error:
            raise FixtureError(str(error)) from error

    @contextmanager
    def _file(self, directory, name, mode):
        flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
        with os.fdopen(os.open(name, flags, dir_fd=directory), "rb") as file:
            info = os.fstat(file.fileno())
            self._check_owner(info, name)
            if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
                raise FixtureError(f"Expected a regular file with one link: {name}")
            if stat.S_IMODE(info.st_mode) != mode:
                raise FixtureError(f"Unexpected file mode: {name}")
            yield file, info

    def _read_record(self, directory, name):
        with self._file(directory, name, 0o644) as (file, _):
            contents = file.read(4097)
        try:
            if len(contents) <= 4096:
                record = json.loads(contents)
                if isinstance(record, dict):
                    return record
        except (ValueError, RecursionError):
            pass
        raise FixtureError(f"Invalid record: {name}")

    def _read_state(self, directory):
        try:
            state = self._read_record(directory, STATE)
        except FileNotFoundError:
            return None
        active = state.get("active")
        previous = state.get("previous")
        high_water = state.get("high_water")
        if (not _valid_version(active) or not _valid_version(high_water)
                or active > high_water
                or (previous is not None and (not _valid_version(previous) or previous >= active))):
            raise FixtureError("Invalid release state")
        return state

    def _activate(self, directory, active, previous, high_water):
        state = {"active": active, "previous": previous, "high_water": high_water}
        temporary = f"state-{uuid.uuid4().hex}.tmp"
        try:
            _write_file(directory, temporary, _json_bytes(state))
            os.replace(temporary, STATE, src_dir_fd=directory, dst_dir_fd=directory)
            os.fsync(directory)
        finally:
            with suppress(FileNotFoundError):
                os.unlink(temporary, dir_fd=directory)

    @contextmanager
    def _verified_release(self, directory, version):
        with self._directory(directory, f"release-{version}") as release:
            with self._file(release, HELPER, 0o755) as (helper, info):
                manifest = self._read_record(release, MANIFEST)
                trusted_hash = _digest(_fixture_payload(version))
                if type(manifest.get("version")) is not int or manifest != {
                    "version": version, "sha256": trusted_hash
                }:
                    raise FixtureError("Manifest differs from the trusted fixture release")
                capability = self._read_record(release, CAPABILITY)
                if capability != _capability_record(info):
                    raise FixtureError("Helper lacks the exact capability record for its inode")
                payload = helper.read(4097)
                after = os.fstat(helper.fileno())
                if (_digest(payload) != trusted_hash
                        or (after.st_mtime_ns, after.st_ctime_ns) != (info.st_mtime_ns, info.st_ctime_ns)):
                    raise FixtureError("Helper SHA-256 mismatch or helper changed during verification")
                helper.seek(0)
                yield helper

    @contextmanager
    def verified_helper(self, app_version):
        """Hold the verified inode open for the caller. Never execute it."""
        with self._store(read_only=True) as directory:
            state = self._read_state(directory)
            if state is None:
                raise FixtureError("No active helper")
            if not _valid_version(app_version) or state["active"] != app_version:
                raise FixtureError("Helper version does not match the app")
            with self._verified_release(directory, app_version) as helper:
                yield helper

    def _remove_release(self, directory, name):
        with self._directory(directory, name) as release:
            for file in (HELPER, MANIFEST, CAPABILITY):
                with suppress(FileNotFoundError):
                    os.unlink(file, dir_fd=release)
        os.rmdir(name, dir_fd=directory)

    def _stage_release(self, directory, version):
        name = f"release-{version}"
        # An earlier attempt may have staged this version without activating it.
        with suppress(FileNotFoundError):
            self._remove_release(directory, name)
        with self._directory(directory, name, create=True) as release:
            payload = _fixture_payload(version)
            info = _write_file(release, HELPER, payload, 0o755)
            _write_file(release, MANIFEST, _json_bytes({"version": version, "sha256": _digest(payload)}))
            _write_file(release, CAPABILITY, _json_bytes(_capability_record(info)))
            os.fsync(release)
        with self._verified_release(directory, version):
            pass

    def install(self, version):
        self._publish(version, upgrade=False)

    def upgrade(self, version):
        self._publish(version, upgrade=True)

    def _publish(self, version, *, upgrade):
        if not _valid_version(version):
            raise FixtureError("Version must be a positive 32-bit signed integer")
        with self._store(create=not upgrade) as directory:
            state = self._read_state(directory)
            if upgrade:
                if state is None or version <= state["high_water"]:
                    raise FixtureError("Upgrade must exceed the installed high-water version")
                previous = state["active"]
            else:
                if state is not None:
                    raise FixtureError("A helper is already installed; use upgrade")
                previous = None
            self._stage_release(directory, version)
            self._activate(directory, version, previous, version)

    def rollback(self, version):
        with self._store() as directory:
            state = self._read_state(directory)
            if state is None or not _valid_version(version) or version != state["previous"]:
                raise FixtureError("Rollback requires the exact previous installed version")
            with self._verified_release(directory, version):
                self._activate(directory, version, None, state["high_water"])

    def uninstall(self):
        with self._store(missing_ok=True) as directory:
            if directory is None:
                return
            with suppress(FileNotFoundError):
                os.unlink(STATE, dir_fd=directory)
            os.fsync(directory)
            for name in os.listdir(directory):
                if RELEASE_NAME.fullmatch(name):
                    self._remove_release(directory, name)
                elif STATE_TEMP_NAME.fullmatch(name):
                    os.unlink(name, dir_fd=directory)
            os.fsync(directory)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", required=True, help="existing mode-0700 directory directly under /tmp")
    parser.add_argument("--owner-uid", type=int, default=os.geteuid(), help="fixture owner in place of UID 0")
    commands = parser.add_subparsers(dest="command", required=True)
    for operation in ("install", "verify", "upgrade", "rollback"):
        commands.add_parser(operation).add_argument("version", type=int)
    commands.add_parser("uninstall")
    args = parser.parse_args()

    store = HelperStore(args.root, args.owner_uid)
    try:
        if args.command == "verify":
            with store.verified_helper(args.version):
                pass
        elif args.command == "uninstall":
            store.uninstall()
        else:
            getattr(store, args.command)(args.version)
    except FixtureError as error:
        parser.exit(1, f"helperctl: {error}\n")


if __name__ == "__main__":
    main()
