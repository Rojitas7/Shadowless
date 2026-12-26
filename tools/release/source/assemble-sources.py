#!/usr/bin/env python3
"""Assemble deterministic source archives from a reviewed source pins TSV."""

import argparse
import csv
import gzip
import hashlib
import io
from pathlib import Path, PurePosixPath
import re
import subprocess
import tarfile
import tempfile
import urllib.parse
import urllib.request


PLATFORMS = ("common", "linux", "windows")
ALGORITHMS = {"sha256": 64, "sha512": 128, "blake2b": 128}
METHODS = {"cache-only", "download", "project", "project-file", "git-source", "pkgrel", "pkgrel-no-lf"}
CHUNK_SIZE = 1024 * 1024
FIELDS = (
    "platform", "component", "version", "path", "status", "url", "tag_or_commit",
    "digest_algorithm", "digest", "archive_path", "licence", "binaries",
    "method", "input_sha256",
)


def is_digest(value, algorithm):
    return algorithm in ALGORITHMS and bool(
        re.fullmatch(rf"[a-f0-9]{{{ALGORITHMS[algorithm]}}}", value)
    )


def read_pins(path, platforms):
    with path.open(encoding="utf-8", newline="") as source:
        reader = csv.DictReader(source, delimiter="\t")
        if not set(FIELDS).issubset(reader.fieldnames or ()):
            raise ValueError("pins TSV is missing required columns")
        rows = []
        for row in reader:
            if None in row or any(value is None for value in row.values()):
                raise ValueError(f"malformed TSV row at line {reader.line_num}")
            if row["archive_path"] and row["platform"] in platforms:
                rows.append(row)
    problems = []
    seen = set()
    for row in rows:
        platform, name = row["platform"], row["archive_path"]
        key = (platform, name)
        archive_path = PurePosixPath(name)
        method = row["method"] or "download"
        row["method"] = method
        if name != archive_path.as_posix() or archive_path.is_absolute() or (
            any(part in {".", ".."} for part in name.split("/"))
            or re.search(r"[\\\x00-\x1f\x7f]", name)
            or archive_path.parts[0] == "MANIFEST.tsv"
        ):
            problems.append(f"{platform}/{name}: invalid archive path")
        if key in seen:
            problems.append(f"{platform}/{name}: duplicate archive path")
        seen.add(key)
        if row["status"] != "CONFIRMED":
            problems.append(f"{platform}/{name}: {row['status']} input")
        if not is_digest(row["digest"], row["digest_algorithm"]):
            problems.append(f"{platform}/{name}: unpinned checksum")
        if not all(row[field] for field in ("url", "component", "version", "licence", "binaries")):
            problems.append(f"{platform}/{name}: missing provenance")
        if method not in METHODS:
            problems.append(f"{platform}/{name}: unknown acquisition method {method!r}")
        if method in {"project", "project-file"} and not re.fullmatch(
            r"[0-9a-f]{40}|[0-9a-f]{64}", row["tag_or_commit"]
        ):
            problems.append(f"{platform}/{name}: full project commit required")
        if method == "project-file" and not row["path"]:
            problems.append(f"{platform}/{name}: repository file path required")
        if method == "git-source" and (
            not row["tag_or_commit"] or row["tag_or_commit"].startswith("-")
        ):
            problems.append(f"{platform}/{name}: Git ref required")
        if method.startswith("pkgrel") and not is_digest(row["input_sha256"], "sha256"):
            problems.append(f"{platform}/{name}: unpinned original PKGBUILD")
    for platform in platforms:
        if not any(row["platform"] == platform for row in rows):
            problems.append(f"{platform}: no archive inputs")
    if problems:
        raise ValueError("source pins rejected:\n" + "\n".join(problems))
    return sorted(rows, key=lambda row: (row["platform"], row["archive_path"]))


def digests(path, *algorithms):
    hashes = {algorithm: hashlib.new(algorithm) for algorithm in algorithms}
    with path.open("rb") as source:
        while chunk := source.read(CHUNK_SIZE):
            for digest in hashes.values():
                digest.update(chunk)
    return {algorithm: digest.hexdigest() for algorithm, digest in hashes.items()}


def verify(path, algorithm, expected, name):
    values = digests(path, "sha256", algorithm)
    if values[algorithm] != expected:
        raise ValueError(f"{name}: checksum mismatch ({algorithm}, expected {expected}, got {values[algorithm]})")
    return values["sha256"]


def budget(available):
    if available < 0:
        raise ValueError("source cache disk budget exceeded")
    return available


def tree_size(directory):
    return sum(path.stat().st_size for path in directory.rglob("*") if path.is_file())


def copy_bounded(source, target, limit):
    with target.open("wb") as output:
        while chunk := source.read(CHUNK_SIZE):
            limit = budget(limit - len(chunk))
            output.write(chunk)


def check_url(url, allow_local=False):
    scheme = urllib.parse.urlsplit(url).scheme
    if scheme not in {"https", "http"} and not (allow_local and scheme == "file"):
        raise ValueError(f"unsupported source URL {url!r}")


def fetch(row, target, limit):
    check_url(row["url"], allow_local=True)
    with urllib.request.urlopen(row["url"], timeout=60) as source:
        check_url(source.geturl(), allow_local=row["url"].startswith("file:"))
        if source.headers.get("Content-Length", "").isdigit():
            budget(limit - int(source.headers["Content-Length"]))
        copy_bounded(source, target, limit)


def run_git_to_file(command, target, limit, watch=None):
    with subprocess.Popen(
        ["git", "-c", "core.abbrev=no", "-c", "tar.umask=0002",
         "-c", "protocol.ext.allow=never", *command],
        stdout=subprocess.PIPE if target else subprocess.DEVNULL,
    ) as process:
        try:
            if target:
                copy_bounded(process.stdout, target, limit)
            else:
                while process.poll() is None:
                    budget(limit - tree_size(watch))
                    try:
                        process.wait(timeout=0.2)
                    except subprocess.TimeoutExpired:
                        continue
                budget(limit - tree_size(watch))
            if process.wait():
                raise ValueError(f"git {command[-1]!r} failed with exit status {process.returncode}")
        finally:
            if process.poll() is None:
                process.kill()


def acquire(row, target, limit, args):
    method = row["method"]
    ref = row["tag_or_commit"]
    if method == "project":
        run_git_to_file(["-C", str(args.repo), "archive", "--format=tar", ref], target, limit)
    elif method == "git-source":
        check_url(row["url"], allow_local=True)
        with tempfile.TemporaryDirectory(prefix=".git-source-", dir=args.cache) as temp:
            repository = Path(temp)
            subprocess.run(["git", "init", "--quiet", "--bare", temp], check=True)
            budget(limit - tree_size(repository))
            run_git_to_file(
                ["-C", temp, "fetch", "--depth=1", "--no-tags", "--no-recurse-submodules",
                 "--quiet", "--", row["url"], ref],
                None, limit, watch=repository,
            )
            run_git_to_file(
                ["-C", temp, "archive", "--format=tar", "FETCH_HEAD"],
                target, budget(limit - tree_size(repository)),
            )
    elif method == "project-file":
        run_git_to_file(
            ["-C", str(args.repo), "cat-file", "blob", f"{ref}:{row['path']}"], target, limit
        )
    else:
        fetch(row, target, limit)
        if method.startswith("pkgrel"):
            verify(target, "sha256", row["input_sha256"], row["archive_path"] + " original")
            data = target.read_bytes()
            release = row["version"].rsplit("-", 1)[1].encode("ascii")
            data, count = re.subn(rb"(?m)^pkgrel=[^\r\n]+", b"pkgrel=" + release, data)
            if count != 1:
                raise ValueError(f"{row['archive_path']}: expected one pkgrel assignment")
            if method == "pkgrel-no-lf":
                if not data.endswith(b"\n"):
                    raise ValueError(f"{row['archive_path']}: expected a final LF")
                data = data[:-1]
            budget(limit - len(data))
            target.write_bytes(data)


def resolve(row, args, available):
    algorithm, expected = row["digest_algorithm"], row["digest"]
    cached = args.cache / f"{algorithm}-{expected}"
    matching = args.local.get((row["platform"], row["archive_path"]))
    if matching is None and args.local_tree is not None:
        candidate = args.local_tree / row["archive_path"]
        if candidate.is_file():
            matching = candidate
    if matching is not None:
        return matching, verify(matching, algorithm, expected, row["archive_path"]), available
    if cached.is_file():
        return cached, verify(cached, algorithm, expected, row["archive_path"]), available
    if row["method"] == "cache-only" or (
        args.offline and row["method"] not in {"project", "project-file"}
    ):
        raise ValueError(f"{row['archive_path']}: pinned source is absent from the cache")
    with tempfile.NamedTemporaryFile(prefix=".input-", dir=args.cache, delete=False) as temporary:
        staged = Path(temporary.name)
    try:
        acquire(row, staged, available, args)
        checksum = verify(staged, algorithm, expected, row["archive_path"])
        available = budget(available - staged.stat().st_size)
        staged.replace(cached)
    finally:
        staged.unlink(missing_ok=True)
    return cached, checksum, available


def manifest_bytes(items):
    stream = io.StringIO(newline="")
    writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
    writer.writerow(("path", "sha256", "origin_url", "licence", "shipped_binary", "component", "version"))
    for row, _, checksum in items:
        writer.writerow((
            row["archive_path"], checksum, row["url"], row["licence"], row["binaries"],
            row["component"], row["version"],
        ))
    return stream.getvalue().encode("utf-8")


def add_member(archive, name, size, source):
    member = tarfile.TarInfo(name)
    member.size = size
    member.mode = 0o644
    archive.addfile(member, source)


class DigestReader:
    def __init__(self, source):
        self.source = source
        self.digest = hashlib.sha256()

    def read(self, size):
        data = self.source.read(size)
        self.digest.update(data)
        return data


def write_archive(destination, items):
    manifest = manifest_bytes(items)
    members = [(row["archive_path"], path, checksum) for row, path, checksum in items]
    with destination.open("wb") as raw, gzip.GzipFile(
        filename="", fileobj=raw, mode="wb", compresslevel=6, mtime=0
    ) as compressed, tarfile.open(fileobj=compressed, mode="w|", format=tarfile.PAX_FORMAT) as archive:
        for name, path, checksum in sorted([("MANIFEST.tsv", None, None), *members]):
            if path is None:
                add_member(archive, name, len(manifest), io.BytesIO(manifest))
            else:
                with path.open("rb") as source:
                    reader = DigestReader(source)
                    add_member(archive, name, path.stat().st_size, reader)
                    if reader.digest.hexdigest() != checksum or source.read(1):
                        raise ValueError(f"{name}: source changed while writing archive")


def assemble(args):
    rows = read_pins(args.pins, args.platform)
    unused = args.local.keys() - {(row["platform"], row["archive_path"]) for row in rows}
    if unused:
        raise ValueError("local override has no pin: " + ", ".join("/".join(key) for key in sorted(unused)))
    args.cache.mkdir(parents=True, exist_ok=True)
    available = budget(args.max_cache_bytes - tree_size(args.cache))
    args.out.mkdir(parents=True, exist_ok=True)
    items = {platform: [] for platform in args.platform}
    for row in rows:
        path, checksum, available = resolve(row, args, available)
        items[row["platform"]].append((row, path, checksum))

    with tempfile.TemporaryDirectory(prefix=".source-archives-", dir=args.out) as temp:
        outputs = []
        for platform in args.platform:
            name = f"Shadowless-{args.version}-source-{platform}.tar.gz"
            staged = Path(temp) / name
            write_archive(staged, items[platform])
            outputs.append((staged, staged.stat().st_size, digests(staged, "sha256")["sha256"]))
        for staged, size, checksum in outputs:
            target = staged.replace(args.out / staged.name)
            print(f"{target}\t{size}\t{checksum}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pins", type=Path, required=True)
    parser.add_argument("--version", required=True)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--repo", type=Path, default=Path.cwd())
    parser.add_argument("--platform", action="append", choices=PLATFORMS)
    parser.add_argument("--offline", action="store_true")
    parser.add_argument("--local", action="append", default=[], metavar="PLATFORM/ARCHIVE_PATH=FILE",
                        help="use a checksum-verified, already available file")
    parser.add_argument("--local-tree", type=Path, metavar="DIR",
                        help="look up pinned files under DIR by archive path before checking the cache")
    parser.add_argument("--max-cache-bytes", type=int, default=8_000_000_000)
    args = parser.parse_args()
    if not re.fullmatch(r"[0-9]+(?:\.[0-9]+)+(?:-[A-Za-z0-9.]+)?", args.version):
        parser.error("invalid release version")
    if args.local_tree is not None and not args.local_tree.is_dir():
        parser.error(f"local tree is not a directory: {args.local_tree}")
    args.platform = tuple(sorted(set(args.platform))) if args.platform else PLATFORMS
    overrides = {}
    for entry in args.local:
        key, separator, filename = entry.partition("=")
        platform, slash, name = key.partition("/")
        if not separator or not slash or not filename or platform not in PLATFORMS:
            parser.error("local inputs must use PLATFORM/ARCHIVE_PATH=FILE")
        if (platform, name) in overrides:
            parser.error(f"duplicate local input {key}")
        overrides[(platform, name)] = Path(filename)
    args.local = overrides
    try:
        assemble(args)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
