#!/usr/bin/env python3
"""Re-pin the first-party project archive and binary payload digests in source-pins-040.tsv to a final build.

  linux:   repin_release.py --platform linux   --commit C --tree SQUASHFS_ROOT
  windows: repin_release.py --platform windows --commit C --members PORTABLE_SHA256SUMS.txt

The project archive is `git archive --format=tar C` (what assemble-sources.py's `project` method produces).
Payload rows are re-hashed from the shipped files; a third-party payload whose digest changes is reported,
never silently accepted (exit 1), unless --accept-third-party is given after review.
"""
import argparse, csv, hashlib, re, subprocess, sys
from pathlib import Path

PINS = Path(__file__).resolve().parents[3] / "docs/release/source-pins-040.tsv"


def git_archive(repo, commit):
    data = subprocess.run(["git", "-C", str(repo), "archive", "--format=tar", commit],
                          check=True, capture_output=True).stdout
    return hashlib.sha256(data).hexdigest(), len(data)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--platform", choices=["linux", "windows"], required=True)
    ap.add_argument("--commit", required=True)
    ap.add_argument("--tree", type=Path, help="extracted AppImage root (linux)")
    ap.add_argument("--members", type=Path, help="Shadowless-0.4.0/SHA256SUMS.txt from the Portable zip (windows)")
    ap.add_argument("--repo", type=Path, default=PINS.parents[2])
    ap.add_argument("--url-base", help="default: keep the existing row's repository")
    ap.add_argument("--evidence", required=True, help="text for the project row's evidence column")
    ap.add_argument("--accept-third-party", action="store_true")
    ap.add_argument("--expect", action="append", default=[], help="payload path whose change is expected (e.g. the engine)")
    ap.add_argument("--dry-run", action="store_true")
    a = ap.parse_args()
    commit = subprocess.run(["git", "-C", str(a.repo), "rev-parse", "--verify", a.commit + "^{commit}"],
                            check=True, capture_output=True, text=True).stdout.strip()
    with PINS.open(newline="") as f:
        reader = csv.DictReader(f, delimiter="\t")
        fields, rows = reader.fieldnames, list(reader)
    p = a.platform
    project = [r for r in rows if r["platform"] == p and r["kind"] == "bundle-input" and r["method"] == "project"]
    if len(project) != 1:
        sys.exit(f"expected one {p} project row, found {len(project)}")
    row = project[0]
    old_commit = row["tag_or_commit"]
    digest, size = git_archive(a.repo, commit)
    name = f"shadowless-{commit[:7]}.tar"
    repo_url = a.url_base or row["url"].rsplit("/tree/", 1)[0]
    row.update(path=name, archive_path=name, url=f"{repo_url}/tree/{commit}", tag_or_commit=commit,
               digest=digest, size_bytes=str(size), evidence=a.evidence)
    print(f"project {old_commit[:7]} -> {commit[:7]} {name} sha256={digest} size={size}")

    if p == "windows":
        if not a.members:
            sys.exit("--members is required for windows")
        shipped = {}
        for line in a.members.read_text().splitlines():
            h, path = line.split(None, 1)
            shipped[path.strip().lstrip("*").replace("\\", "/")] = h
        payload = [r for r in rows if r["platform"] == p and r["kind"] == "manifest-path" and r["digest"]]
        key = "digest"
    else:
        if not a.tree:
            sys.exit("--tree is required for linux")
        payload = [r for r in rows if r["platform"] == p and r["kind"].endswith("elf-source")]
        shipped = {}
        for r in payload:
            f = a.tree / r["path"]
            if f.is_file():
                shipped[r["path"]] = hashlib.sha256(f.read_bytes()).hexdigest()
        key = "payload_sha256"
    bad = 0
    for r in payload:
        if r["path"].startswith("("):
            continue  # descriptive row (e.g. the AppImage runtime prefix), not a file
        new = shipped.get(r["path"])
        if new is None:
            print(f"MISSING {r['path']}"); bad += 1; continue
        first_party = r["tag_or_commit"] == old_commit or r["component"].lower().startswith("shadowless")
        if r[key] != new:
            if not first_party and r["path"] not in a.expect and not a.accept_third_party:
                print(f"THIRD-PARTY CHANGED {r['path']} {r[key][:12]} -> {new[:12]}"); bad += 1; continue
            print(f"{'first-party' if first_party else 'third-party'} {r['path']} {r[key][:12]} -> {new[:12]}")
            r[key] = new
        if first_party or p == "linux":
            r["tag_or_commit"] = commit
        # Point first-party source entries at this platform's project archive (it sits at the archive root).
        entry = re.sub(r"^(?:common|linux|windows)/shadowless-[0-9a-f]{7}\.tar#", f"{p}/{name}#", r["source_entry"])
        if entry != r["source_entry"]:
            print(f"source-entry {r['path']} -> {entry}")
            r["source_entry"] = entry
    if bad:
        sys.exit(f"{bad} problem(s); nothing written")
    if a.dry_run:
        print("dry run: nothing written"); return
    with PINS.open("w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=fields, delimiter="\t", lineterminator="\n")
        w.writeheader(); w.writerows(rows)
    print(f"wrote {PINS}")


if __name__ == "__main__":
    main()
