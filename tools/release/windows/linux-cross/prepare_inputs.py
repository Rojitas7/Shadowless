#!/usr/bin/env python3
"""Prepare third-party runtime files, OBS SDK headers, and COFF import libs."""

from __future__ import annotations

import argparse
import hashlib
import os
import pathlib
import subprocess
import zipfile

FFMPEG_FILES = {
    "ffmpeg.exe",
    "ffprobe.exe",
    "avcodec-63.dll",
    "avdevice-63.dll",
    "avfilter-12.dll",
    "avformat-63.dll",
    "avutil-61.dll",
    "swresample-7.dll",
    "swscale-10.dll",
    "LICENSE.FFmpeg.txt",
}

MPV_FILES = {
    "libmpv-2.dll",
}

OBS_ENGINE_EXACT = {
    "obs.dll",
    "engine/obs.dll",
    "engine/w32-pthreads.dll",
    "engine/libcurl.dll",
    "engine/librist.dll",
    "engine/libx264-164.dll",
    "engine/srt.dll",
    "engine/zlib.dll",
    "engine/avcodec-62.dll",
    "engine/avdevice-62.dll",
    "engine/avfilter-11.dll",
    "engine/avformat-62.dll",
    "engine/avutil-60.dll",
    "engine/swresample-6.dll",
    "engine/swscale-9.dll",
}

DEFAULT_PORTABLE_ZIP = "Shadowless-0.4.0-Portable-win-x64.zip"
OBS_SOURCE_EXPECTED_SHA256 = (
    "f15f001f1fa526405318835f44f9910046502f496ebc3a30d5296a5018b831aa"
)


def is_reusable_third_party(rel: str) -> bool:
    if rel in FFMPEG_FILES or rel in MPV_FILES or rel in OBS_ENGINE_EXACT:
        return True
    if rel.startswith("engine/libobs-") and rel.endswith(".dll"):
        return True
    if rel.startswith("engine/obs-") and rel.endswith(".exe"):
        return True
    if (
        rel.startswith("engine/obs-plugins/64bit/")
        and rel != "engine/obs-plugins/64bit/shadowless-process-audio.dll"
    ):
        return True
    if rel.startswith("engine/data/"):
        return True
    return False


def runtime_target_rel(rel: str) -> str | None:
    """Return the staged destination path for reusable third-party files, or None to skip."""
    base = rel[len("runtime/"):] if rel.startswith("runtime/") else rel
    if base == "LICENSE.FFmpeg.txt":
        return "LICENSE.FFmpeg.txt"
    if base in FFMPEG_FILES or base in MPV_FILES or base == "obs.dll":
        return f"runtime/{base}"
    if is_reusable_third_party(rel):
        return rel
    return None
def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def resolve_pkg_zip(pkg_reuse: str) -> pathlib.Path:
    p = pathlib.Path(pkg_reuse)
    if p.is_dir():
        return p / DEFAULT_PORTABLE_ZIP
    return p


def generate_import_lib(dll_path: pathlib.Path, out_dir: pathlib.Path, stem: str) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    def_path = out_dir / f"{stem}.def"
    lib_path = out_dir / f"{stem}.lib"
    exports_out = subprocess.check_output(
        ["llvm-readobj", "--coff-exports", str(dll_path)],
        text=True,
    )
    names = []
    for line in exports_out.splitlines():
        stripped = line.strip()
        if stripped.startswith("Name:"):
            name = stripped.split("Name:", 1)[1].strip()
            if name:
                names.append(name)
    if not names:
        raise RuntimeError(f"No COFF exports found in {dll_path}")
    def_lines = [f"LIBRARY {dll_path.name}", "EXPORTS", *names, ""]
    def_path.write_text("\n".join(def_lines), encoding="ascii")
    subprocess.check_call(
        [
            "llvm-lib",
            f"/def:{def_path}",
            "/machine:x64",
            f"/out:{lib_path}",
        ]
    )


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--pkg-reuse-dir",
        default=os.environ.get("PKG_REUSE_DIR", ""),
        help="Directory containing (or path to) pinned Portable ZIP to reuse third-party runtime from.",
    )
    parser.add_argument(
        "--obs-source-zip",
        default=os.environ.get("OBS_SOURCE_ZIP", ""),
        help="Path to pinned obs-studio-32.2.2-source.zip.",
    )
    parser.add_argument(
        "--work-dir",
        default=os.environ.get("WORK_DIR", ""),
        help="Working directory for stage/, obs-sdk/, mpv-import/, obs-import/.",
    )
    parser.add_argument(
        "--skip-import-libs",
        action="store_true",
        help="Skip generating mpv.lib and obs.lib via llvm-readobj/llvm-lib.",
    )
    return parser.parse_args()


def main() -> None:
    args = parse_args()
    if not args.pkg_reuse_dir:
        raise SystemExit("PKG_REUSE_DIR or --pkg-reuse-dir is required")
    if not args.obs_source_zip:
        raise SystemExit("OBS_SOURCE_ZIP or --obs-source-zip is required")
    if not args.work_dir:
        raise SystemExit("WORK_DIR or --work-dir is required")

    pkg_zip = resolve_pkg_zip(args.pkg_reuse_dir)
    obs_src_zip = pathlib.Path(args.obs_source_zip)
    work_dir = pathlib.Path(args.work_dir)
    stage = work_dir / "stage"
    obs_sdk = work_dir / "obs-sdk" / "include"

    if not pkg_zip.is_file():
        raise FileNotFoundError(f"Reusable Portable ZIP not found: {pkg_zip}")
    if not obs_src_zip.is_file():
        raise FileNotFoundError(f"OBS source ZIP not found: {obs_src_zip}")

    obs_actual = sha256_file(obs_src_zip)
    if obs_actual != OBS_SOURCE_EXPECTED_SHA256:
        raise RuntimeError(
            f"OBS source ZIP SHA-256 mismatch: expected {OBS_SOURCE_EXPECTED_SHA256}, got {obs_actual}"
        )

    stage.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(pkg_zip, "r") as zf:
        sums_text = zf.read("Shadowless-0.4.0/SHA256SUMS.txt").decode("utf-8")
        expected_hashes = {}
        for line in sums_text.splitlines():
            line = line.strip()
            if not line:
                continue
            digest, path = line.split(None, 1)
            path = path.lstrip("*").replace("\\", "/")
            expected_hashes[path] = digest.lower()

        prefix = "Shadowless-0.4.0/"
        extracted = 0
        for info in zf.infolist():
            if info.is_dir() or not info.filename.startswith(prefix):
                continue
            rel = info.filename[len(prefix) :]
            dest_rel = runtime_target_rel(rel)
            if dest_rel is None:
                continue
            data = zf.read(info.filename)
            actual = sha256_bytes(data)
            exp = expected_hashes.get(rel)
            if exp is None:
                raise RuntimeError(f"Missing hash in SHA256SUMS.txt for {rel}")
            if actual != exp:
                raise RuntimeError(f"Hash mismatch for {rel}: expected {exp}, got {actual}")
            out_path = stage / dest_rel
            out_path.parent.mkdir(parents=True, exist_ok=True)
            out_path.write_bytes(data)
            extracted += 1

    print(f"Extracted and SHA-256 verified {extracted} third-party runtime files into {stage}")

    obs_sdk.mkdir(parents=True, exist_ok=True)
    header_count = 0
    with zipfile.ZipFile(obs_src_zip, "r") as zf:
        prefix = "obs-studio-32.2.2/libobs/"
        for info in zf.infolist():
            if info.is_dir() or not info.filename.startswith(prefix):
                continue
            rel = info.filename[len(prefix) :]
            if not (rel.endswith(".h") or rel.endswith(".hpp")):
                continue
            out_path = obs_sdk / rel
            out_path.parent.mkdir(parents=True, exist_ok=True)
            out_path.write_bytes(zf.read(info.filename))
            header_count += 1
    (obs_sdk / "obsconfig.h").write_text(
        "#pragma once\n#define OBS_RELEASE_CANDIDATE 0\n#define OBS_BETA 0\n",
        encoding="ascii",
    )
    print(f"Extracted {header_count} OBS SDK headers + obsconfig.h into {obs_sdk}")

    if not args.skip_import_libs:
        generate_import_lib(stage / "runtime" / "libmpv-2.dll", work_dir / "mpv-import", "mpv")
        generate_import_lib(stage / "engine" / "obs.dll", work_dir / "obs-import", "obs")
        print(f"Generated mpv.lib and obs.lib under {work_dir}")


if __name__ == "__main__":
    main()
