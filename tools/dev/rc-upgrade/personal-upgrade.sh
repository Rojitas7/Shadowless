#!/usr/bin/env bash
set -euo pipefail
exec python3 -I - "$(realpath -- "${BASH_SOURCE[0]}")" "$@" <<'PY'
"""Local Linux AppImage upgrade with a verified, private rollback snapshot."""
import argparse
from collections import Counter
from contextlib import ExitStack, contextmanager, nullcontext
from datetime import datetime, timezone
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
from urllib.parse import unquote


SCRIPT = Path(sys.argv[1])
IMAGE = "Shadowless-0.4.0-linux-x86_64.AppImage"
ENTRY = "io.github.zefth051.Shadowless.desktop"
PAYLOAD = (IMAGE, "profile.tar", "backup.json", "clips.json")
ROLES = {f"shadowless-{name}": name for name in ("core", "app", "overlay")}
CLIP_SUFFIXES = tuple(f".{ext}{sidecar}" for ext in ("mp4", "mkv", "webm")
                      for sidecar in ("", ".inputs.json", ".markers.json"))
SHORTCUTS = {f"shortcut_{name}" for name in ("overlay", "save", "capture", "pause", "marker")}
AUDIO = set("""audio_mode audio_separate audio_routes audio_groups system_audio mic app_audio
    app_audio_disabled isolate_apps output_device input_device system_gain system_mute mic_gain
    mic_mute mic_boost_db audio_codec audio_bitrate_kbps audio_routing audio_rules audio_app_choices
    game_gain game_mute music_gain music_mute""".split())


def require(condition, message):
    if not condition:
        raise ValueError(message)


def present(path):
    return os.path.lexists(path)


def regular(path):
    return path.is_file() and not path.is_symlink()


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def expected_sha(value):
    require(re.fullmatch("[a-fA-F0-9]{64}", value), "Expected a 64-digit SHA-256.")
    return value.lower()


def timestamp():
    return datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S.%fZ")


def settings(path):
    if not path.is_file():
        return {}
    # Core uses split_ascii_whitespace and splits on the first '='.
    return {key: unquote(value, errors="strict")
            for token in re.split(r"[ \t\r\n\x0b\x0c]+", path.read_text())
            if "=" in token for key, value in [token.split("=", 1)]}


def tree_error(error):
    raise error


def file_inventory(root):
    files = {}
    for base, dirs, names in os.walk(root, onerror=tree_error, followlinks=False):
        # Core can create an active capture journal in the output folder on startup.
        dirs[:] = sorted(name for name in dirs if name != ".shadowless-spool")
        for name in sorted(names):
            if not name.lower().endswith(CLIP_SUFFIXES):
                continue
            path = Path(base) / name
            info = path.lstat()
            if stat.S_ISREG(info.st_mode):
                files[path.relative_to(root).as_posix()] = {"size": info.st_size, "mtime_ns": info.st_mtime_ns}
    return files


def exec_field(path):
    if not path.is_file():
        return ""
    in_entry = False
    for line in path.read_text().splitlines():
        if line.startswith("["):
            in_entry = line == "[Desktop Entry]"
        if in_entry and line.startswith("Exec="):
            return line[5:]
    return ""


def exec_target(command):
    # The generated entries in launcher.rs escape these four characters and double '%'.
    if command.startswith('"'):
        match = re.match(r'^"((?:\\[\\"\x60$]|%%|[^"\\%])*)"(?:[ \t]|$)', command)
        if match:
            return re.sub(r"\\(.)|%%", lambda item: item[1] or "%", match[1])
        return ""
    return command.split(maxsplit=1)[0].replace("%%", "%") if command else ""


class Upgrade:
    def __init__(self):
        home = Path(os.environ.get("HOME", ""))
        require(home.is_absolute() and home.is_dir(), "Set HOME to an absolute home directory.")
        self.home = home.resolve()

        def xdg(name, fallback):
            value = Path(os.environ.get(name, ""))
            return (value if value.is_absolute() else self.home / fallback).resolve()

        self.config = xdg("XDG_CONFIG_HOME", ".config")
        state = xdg("XDG_STATE_HOME", ".local/state")
        data = xdg("XDG_DATA_HOME", ".local/share")
        cache = xdg("XDG_CACHE_HOME", ".cache")
        self.installed = (self.home / ".local/bin").resolve() / IMAGE
        self.backups = self.home / ".local/share/shadowless-backups"
        config = (self.config / "Shadowless").resolve()
        self.settings = config / "core-settings"
        self.entries = (self.config / "autostart" / ENTRY, data / "applications" / ENTRY)
        # Library uses the shared XDG Trash for deletions. Its media stays in place.
        candidates = [config, state / "Shadowless", data / "Shadowless", cache / "Shadowless",
                      self.config / "Captail/LinuxGsrSpike.conf",
                      (self.home / ".config/Shadowless").resolve(),
                      data / "icons/io.github.zefth051.Shadowless.png", *self.entries]
        roots = sorted({p.parent.resolve() / p.name for p in candidates}, key=lambda p: (len(p.parts), p))
        self.roots = [p for p in roots if not any(parent in roots for parent in p.parents)]
        # paths.rs supplies thumbnails() as the generated thumbnail cache.
        self.thumbs = (cache / "Shadowless").resolve() / "thumbs"

    def clip_root(self, tokens):
        output = Path(tokens.get("output_root", ""))
        if output.is_absolute():
            return output.resolve()
        dirs = self.config / "user-dirs.dirs"
        videos = self.home / "Videos"
        if dirs.is_file():
            for line in dirs.read_text().splitlines():
                if line.strip().startswith("XDG_VIDEOS_DIR="):
                    value = line.strip().split("=", 1)[1].strip('"').replace("$HOME", str(self.home))
                    if Path(value).is_absolute():
                        videos = Path(value)
                    break
        preferred, legacy = videos / "Shadowless", videos / "Captail"
        return (legacy if not preferred.is_dir() and legacy.is_dir() else preferred).resolve()

    def processes(self):
        for proc in Path("/proc").glob("[0-9]*"):
            try:
                if proc.stat().st_uid != os.getuid():
                    continue
                exe = Path(os.readlink(proc / "exe").removesuffix(" (deleted)"))
            except (FileNotFoundError, ProcessLookupError, PermissionError):
                continue
            # Tests only: ignore unrelated real processes outside the fake tree.
            scope = os.environ.get("PERSONAL_UPGRADE_TEST_SCOPE")
            if scope and not exe.is_relative_to(scope):
                continue
            role = ROLES.get(exe.name)
            if exe == self.installed or exe.name == IMAGE:
                yield proc.name, "AppImage", exe, exe == self.installed
            if role:
                try:
                    env = dict(item.split(b"=", 1) for item in (proc / "environ").read_bytes().split(b"\0")
                               if b"=" in item)
                except (FileNotFoundError, ProcessLookupError, PermissionError):
                    env = {}
                bundle = Path(os.fsdecode(env.get(b"APPDIR", b"")))
                image = Path(os.fsdecode(env.get(b"APPIMAGE", b"")))
                owned = (bundle.is_absolute() and exe == bundle.resolve() / "usr/bin" / exe.name
                         and image.is_absolute() and image.resolve() == self.installed)
                yield proc.name, role, exe, owned

    def idle(self):
        running = list(self.processes())
        require(not running, "Quit Shadowless from the tray first. Running: "
                + ", ".join(f"{pid} {exe}" for pid, _, exe, _ in running))

    def plan(self, new, expected):
        print(f"Installed: {self.installed} SHA-256 {sha256(self.installed) if regular(self.installed) else 'missing'}")
        print(f"Candidate: {new} SHA-256 {sha256(new)} (expected {expected})")
        clips = self.clip_root(settings(self.settings))

        def report(path):
            if path == clips:
                return 0
            info = path.lstat()
            size = (sum(report(child) for child in sorted(path.iterdir()))
                    if stat.S_ISDIR(info.st_mode) else info.st_size)
            print(f"Profile: {path} ({size} bytes)")
            return size

        for root in self.roots:
            if present(root):
                report(root)
        for path in self.entries:
            print(f"Entry: {path} -> {exec_field(path) or '(no Exec entry)'}")
        for pid, role, exe, _ in list(self.processes()) or [("-", "none", "-", False)]:
            print(f"Process: {pid} {role} {exe}")
        print(f"Clip folder: {clips}")
        print(f"Backup destination: {self.backups / ('rc9-before-rc15-' + timestamp())}")

    def checked_backup(self, folder):
        require(folder.is_dir() and not folder.is_symlink(), f"No verified backup: {folder}")
        manifest = folder / "MANIFEST.sha256"
        require(regular(manifest) and all(regular(folder / name) for name in PAYLOAD),
                f"Incomplete backup: {folder}")
        saved_hashes = manifest.read_text()
        require(saved_hashes == manifest_text(folder), f"Backup checksum mismatch: {folder}")
        metadata = json.loads((folder / "backup.json").read_text())
        require(metadata["installed"] == str(self.installed), "Backup belongs to a different installation.")
        return metadata, saved_hashes.split(maxsplit=1)[0]

    def selected_backup(self):
        selected = self.backups / "current-rc9-before-rc15"
        require(regular(selected), "No verified backup for this upgrade. Run backup first.")
        name = selected.read_text().strip()
        require(re.fullmatch(r"rc9-before-rc15-[0-9TZ.]+", name), "Invalid upgrade backup receipt.")
        return self.backups / name

    def backup(self):
        require(regular(self.installed), f"Missing regular installed AppImage: {self.installed}")
        tokens = settings(self.settings)
        clips = self.clip_root(tokens)
        require(not self.backups.resolve().is_relative_to(clips), "Backup destination is inside the clip folder.")
        self.backups.mkdir(parents=True, exist_ok=True, mode=0o700)
        folder = self.backups / ("rc9-before-rc15-" + timestamp())
        folder.mkdir(mode=0o700)
        subprocess.run(["cp", "--reflink=auto", "-a", "--", self.installed, folder / IMAGE], check=True)
        require(sha256(folder / IMAGE) == sha256(self.installed), "Installed AppImage changed during backup.")
        with tarfile.open(folder / "profile.tar", "w", dereference=False) as archive:
            def include(member):
                path = Path("/") / member.name
                if path.is_relative_to(clips) or path.is_relative_to(self.thumbs):
                    return None
                require(member.isdir() or member.isfile() or member.issym() or member.islnk(),
                        f"Unsupported profile file: {path}")
                return member

            for path in self.roots:
                if present(path):
                    archive.add(path, arcname=str(path).lstrip("/"), filter=include)
        write_json(folder / "backup.json", {"installed": str(self.installed), "settings": tokens,
                                          "roots": [str(path) for path in self.roots]})
        write_json(folder / "clips.json", clip_manifest(clips))
        (folder / "MANIFEST.sha256").write_text(manifest_text(folder))
        self.checked_backup(folder)
        atomic_text(self.backups / "current-rc9-before-rc15", folder.name + "\n")
        print(folder)

    def staged_image(self, source, digest, prepare_replace):
        require(shutil.disk_usage(self.installed.parent).free >= source.stat().st_size + 16 * 1024**2,
                f"Insufficient disk space to stage the AppImage in {self.installed.parent}.")
        fd, name = tempfile.mkstemp(prefix=".shadowless-upgrade-", dir=self.installed.parent)
        os.close(fd)
        staged = Path(name)
        try:
            subprocess.run(["cp", "--reflink=auto", "--preserve=mode", "--", source, staged], check=True)
            staged.chmod(staged.stat().st_mode | 0o111)
            require(sha256(staged) == digest, "Staged AppImage checksum mismatch.")
            with staged.open("rb") as stream:
                os.fsync(stream.fileno())
            self.idle()
            with prepare_replace():
                self.idle()
                subprocess.run(["mv", "-fT", "--", staged, self.installed], check=True)
            require(sha256(self.installed) == digest, "Installed AppImage checksum mismatch.")
        finally:
            staged.unlink(missing_ok=True)

    def install(self, new, digest):
        require(sha256(new) == digest, f"Candidate SHA-256 mismatch: {new}")
        folder = self.selected_backup()
        _, old_digest = self.checked_backup(folder)
        require(regular(self.installed) and sha256(self.installed) == old_digest,
                "Installed AppImage differs from the backup. Run backup for the current installation.")
        self.idle()

        @contextmanager
        def record():
            restore = shlex.join([str(SCRIPT), "rollback", str(folder)])
            atomic_text(folder / "ROLLBACK.txt",
                f"Quit Shadowless from the tray.\n{restore}\n"
                f"To also restore the saved profile, use:\n{restore} --restore-profile\n")
            atomic_text(folder / "installed.json", json.dumps({"expected_sha256": digest}) + "\n")
            yield

        self.staged_image(new, digest, record)
        print(f"Installed {self.installed}\nRollback instructions: {folder / 'ROLLBACK.txt'}")

    def rollback(self, folder, restore):
        self.idle()
        metadata, old_digest = self.checked_backup(folder)

        def restore_if_requested():
            if not restore:
                return nullcontext()
            require(metadata["roots"] == [str(path) for path in self.roots],
                    "Profile paths differ from the backup. Use the original XDG directory settings.")
            original = Path(json.loads((folder / "clips.json").read_text())["root"])
            protected = {original, self.clip_root(settings(self.settings)), self.thumbs}
            return restore_profile(folder / "profile.tar", self.roots, protected, self.idle)

        self.staged_image(folder / IMAGE, old_digest, restore_if_requested)
        print(f"Restored {self.installed}")

    def verify(self):
        folder = self.selected_backup()
        metadata, _ = self.checked_backup(folder)
        before = metadata["settings"]
        receipt = folder / "installed.json"
        require(regular(receipt), "No install receipt. Run install before verify.")
        digest = expected_sha(json.loads(receipt.read_text())["expected_sha256"])
        passed = []

        def check(ok, detail):
            passed.append(ok)
            print(f"{'PASS' if ok else 'FAIL'} {detail}")

        processes = list(self.processes())
        roles = Counter(role for _, role, _, _ in processes)
        check(roles["core"] == 1 and roles["app"] <= 1 and roles["overlay"] <= 1
              and all(owned for _, _, _, owned in processes),
              "processes " + (", ".join(f"{pid} {role} {exe}" for pid, role, exe, _ in processes) or "none"))
        check(regular(self.installed) and sha256(self.installed) == digest, f"installed SHA-256 {digest}")
        target = exec_target(exec_field(self.entries[0]))
        check(Path(target) == self.installed, f"autostart Exec target {target or '(missing)'}")
        check(self.settings.is_file(), f"settings file {self.settings}")
        after = settings(self.settings)
        check(bool(SHORTCUTS & after.keys()), "shortcut keys present")
        check(bool(AUDIO & after.keys()), "audio keys present")
        changed = sorted(key for key in before.keys() | after.keys() if before.get(key) != after.get(key))
        # Shortcut edits made after the upgrade (e.g. assigning F8) are intended; report them, do not fail.
        rebinds = [key for key in changed if key in SHORTCUTS]
        changed = [key for key in changed if key not in SHORTCUTS]
        if rebinds:
            print("INFO shortcuts changed (intended rebinds): " + ", ".join(
                f"{key} {before.get(key, '(default)')} -> {after.get(key, '(default)')}" for key in rebinds))
        check(not changed, "settings tokens" + (" changed: " + ", ".join(changed) if changed else " unchanged"))
        old_clips = json.loads((folder / "clips.json").read_text())
        new_clips = clip_manifest(self.clip_root(after))
        # Every pre-upgrade clip must still exist unchanged; new clips (test saves) are allowed.
        lost = sorted(name for name, info in old_clips["files"].items() if new_clips["files"].get(name) != info)
        added = len(new_clips["files"].keys() - old_clips["files"].keys())
        check(old_clips["root"] == new_clips["root"] and not lost,
              f"clips {new_clips['root']}: {len(old_clips['files'])} existing unchanged, {added} new"
              + (f"; MISSING OR MODIFIED: {', '.join(lost[:10])}" if lost else ""))
        return int(not all(passed))


def write_json(path, data):
    path.write_text(json.dumps(data, sort_keys=True, indent=2) + "\n")


def atomic_text(path, value):
    with tempfile.NamedTemporaryFile(mode="w", dir=path.parent, delete=False) as stream:
        staged = Path(stream.name)
        try:
            stream.write(value)
            stream.flush()
            os.fsync(stream.fileno())
            staged.replace(path)
        finally:
            staged.unlink(missing_ok=True)


def clip_manifest(root):
    files = file_inventory(root)
    return {"root": str(root), "exists": root.is_dir(), "file_count": len(files),
            "total_bytes": sum(info["size"] for info in files.values()), "files": files}


def manifest_text(folder):
    return "".join(f"{sha256(folder / name)}  {name}\n" for name in PAYLOAD)


@contextmanager
def restore_profile(archive_path, roots, protected, require_idle):
    # Stage next to each live entry for same-filesystem moves with custom XDG bases.
    with tarfile.open(archive_path) as archive, ExitStack() as cleanup:
        members = archive.getmembers()
        by_name = {member.name: member for member in members}
        require(len(by_name) == len(members), "Duplicate paths in profile archive.")
        plans = []

        def stage_entry(live, staged):
            if any(live.is_relative_to(path) for path in protected):
                return
            if any(path.is_relative_to(live) for path in protected):
                if present(live):
                    require(live.is_dir() and not live.is_symlink(), f"Clip ancestor is not a directory: {live}")
                if present(staged):
                    require(staged.is_dir() and not staged.is_symlink(), f"Archived clip ancestor is not a directory: {live}")
                if live.is_dir():
                    names = {path.name for path in live.iterdir()}
                    if staged.is_dir():
                        names.update(path.name for path in staged.iterdir())
                    for name in sorted(names):
                        stage_entry(live / name, staged / name)
                    return
            if present(live) or present(staged):
                plans.append((live, staged))

        scratch = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="shadowless-profile-")))
        for member in members:
            name = Path(member.name)
            require(not name.is_absolute() and str(name) == member.name and ".." not in name.parts
                    and any((Path("/") / name).is_relative_to(root) for root in roots),
                    f"Unexpected profile archive path: {name}")
            require(not any(str(parent) in by_name and not by_name[str(parent)].isdir()
                            for parent in name.parents), f"Unsafe profile archive path: {name}")
            # Symlinks may point outside the profile. Recreate them as leaves after extracting
            # all other entries, with no traversal and no writes to their targets.
            require(not member.islnk() or (member.linkname in by_name and by_name[member.linkname].isfile()),
                    f"Unsafe profile hard link: {name}")
        def safe_metadata(member, destination):
            checked = tarfile.data_filter(member, destination)
            return checked.replace(mode=member.mode & 0o777)

        archive.extractall(scratch, members=[member for member in members if not member.issym()],
                           filter=safe_metadata)
        for member in members:
            if member.issym():
                link = scratch / member.name
                link.parent.mkdir(parents=True, exist_ok=True)
                link.symlink_to(member.linkname)
        for root in roots:
            stage_entry(root, scratch / str(root).lstrip("/"))

        staging = {}
        displaced = {}
        undo = []
        for live, staged in plans:
            live.parent.mkdir(parents=True, exist_ok=True)
            if live.parent not in staging:
                staging[live.parent] = Path(cleanup.enter_context(tempfile.TemporaryDirectory(
                    prefix=".shadowless-restore-", dir=live.parent)))
            if present(staged):
                subprocess.run(["cp", "-a", "--reflink=auto", "--", staged, staging[live.parent] / live.name],
                               check=True)
        require_idle()
        try:
            for live, staged in plans:
                if present(live):
                    if live.parent not in displaced:
                        displaced[live.parent] = Path(tempfile.mkdtemp(prefix="shadowless-profile-before-rollback-",
                                                                      dir=live.parent))
                    aside = displaced[live.parent] / live.name
                    live.rename(aside)
                    undo.append((aside, live))
                replacement = staging[live.parent] / live.name
                if present(replacement):
                    replacement.rename(live)
                    undo.append((live, replacement))
                    require(profile_signature(live) == profile_signature(staged),
                            f"Restored profile checksum mismatch: {live}")
            yield
        except BaseException:
            for source, target in reversed(undo):
                source.rename(target)
            for path in displaced.values():
                path.rmdir()
            raise
        for path in displaced.values():
            print(f"Displaced profile saved in {path}")


def profile_signature(path):
    if path.is_symlink():
        return ("link", os.readlink(path))
    if path.is_dir():
        return {child.name: profile_signature(child) for child in path.iterdir()}
    return sha256(path)


def main():
    parser = argparse.ArgumentParser(prog=SCRIPT.name,
                                     description="Plan by default; run backup before install.")
    commands = parser.add_subparsers(dest="command", required=True)
    for command in ("plan", "install"):
        sub = commands.add_parser(command)
        sub.add_argument("new_appimage", type=Path)
        sub.add_argument("expected_sha256", type=expected_sha)
    commands.add_parser("backup", help="create and select a new rollback snapshot")
    commands.add_parser("verify", help="verify the installed upgrade against its snapshot")
    rollback = commands.add_parser("rollback")
    rollback.add_argument("backup_dir", type=Path)
    rollback.add_argument("--restore-profile", action="store_true")
    argv = sys.argv[2:]
    if argv and not argv[0].startswith("-") and argv[0] not in commands.choices:
        argv.insert(0, "plan")
    args = parser.parse_args(argv)
    upgrade = Upgrade()
    if args.command == "plan":
        upgrade.plan(args.new_appimage, args.expected_sha256)
        return 0
    if args.command == "verify":
        return upgrade.verify()
    # Lock the stable directory inode across backup/install/rollback without a lock file.
    fd = os.open(upgrade.installed.parent, os.O_RDONLY | os.O_DIRECTORY)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        if args.command == "backup":
            upgrade.backup()
        elif args.command == "install":
            upgrade.install(args.new_appimage, args.expected_sha256)
        else:
            upgrade.rollback(args.backup_dir, args.restore_profile)
    finally:
        os.close(fd)
    return 0


try:
    os.umask(0o077)
    sys.exit(main())
except (OSError, ValueError, KeyError, tarfile.TarError, subprocess.CalledProcessError) as error:
    prefix = "FAIL verify" if sys.argv[2:3] == ["verify"] else "personal-upgrade.sh"
    print(f"{prefix}: {error}", file=sys.stderr)
    sys.exit(1)
PY
