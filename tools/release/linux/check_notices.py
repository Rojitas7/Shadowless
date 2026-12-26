#!/usr/bin/env python3
"""Release gate: the notices packaged in an AppImage match the licence inventory.
1. The packaged usr/share/doc/shadowless/licenses/linux/0.4 is byte-identical to the repo's licenses/linux/0.4.
2. The shipped files, components and versions found in the AppDir now (gen_notices.py into a temp dir) are exactly
   the rows of the repo's INVENTORY.tsv (licence/source columns are hand-verified, so only the first 3 are compared).
3. The engine notice names the sha256 of the GSR source tarball actually packaged.
usage: check_notices.py --appdir squashfs-root [--repo .]"""
import argparse, csv, filecmp, hashlib, re, subprocess, sys, tempfile
from pathlib import Path


def tree_diff(a, b):
    c = filecmp.dircmp(a, b)
    out = [f"only in package: {x}" for x in c.left_only] + [f"only in repo: {x}" for x in c.right_only]
    out += [f"differs: {x}" for x in filecmp.cmpfiles(a, b, c.common_files, shallow=False)[1:] for x in x]
    for d in c.common_dirs:
        out += [f"{d}/{x}" for x in tree_diff(Path(a) / d, Path(b) / d)]
    return out


def rows(p):
    return {tuple(r[:3]) for r in csv.reader(open(p, encoding="utf-8"), delimiter="\t")}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--appdir", required=True)
    ap.add_argument("--repo", default=".")
    a = ap.parse_args()
    repo, appdir = Path(a.repo).resolve(), Path(a.appdir).resolve()
    want = repo / "licenses/linux/0.4"
    problems = tree_diff(appdir / "usr/share/doc/shadowless/licenses/linux/0.4", want)
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run([sys.executable, "-I", str(repo / "tools/release/linux/gen_notices.py"), "--appdir", str(appdir),
                        "--repo", str(repo), "--out", f"{tmp}/n"], check=True, capture_output=True)
        found, listed = rows(f"{tmp}/n/INVENTORY.tsv"), rows(want / "INVENTORY.tsv")
    problems += [f"shipped but not in inventory: {r}" for r in sorted(found - listed)]
    problems += [f"in inventory but not shipped: {r}" for r in sorted(listed - found)]
    tar = appdir / "usr/share/doc/shadowless/engine/gsr-source.tar.gz"
    note = (want / "gpu-screen-recorder/SOURCE.txt").read_text(encoding="utf-8")
    named = re.search(r"^gsr-source\.tar\.gz sha256: ([0-9a-f]{64})$", note, re.M)
    actual = hashlib.sha256(tar.read_bytes()).hexdigest()
    if not named or named.group(1) != actual:
        problems.append(f"gpu-screen-recorder/SOURCE.txt names {named and named.group(1)}, packaged tarball is {actual}")
    for p in problems:
        print("MISMATCH:", p)
    print(f"notices: {len(listed)} inventory rows, {len(problems)} mismatch(es)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
