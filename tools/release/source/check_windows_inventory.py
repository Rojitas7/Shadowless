#!/usr/bin/env python3
"""Check Portable SHA256SUMS.txt against the Windows rows of the source pins."""

import argparse
import csv
from fnmatch import fnmatchcase
from pathlib import Path
import re


PINS = Path(__file__).resolve().parents[3] / "docs/release/source-pins-040.tsv"


def read_members(path):
    members = {}
    for number, line in enumerate(path.read_text(encoding="utf-8-sig").splitlines(), 1):
        digest, separator, member = line.partition(" ")
        member = member.lstrip().removeprefix("*").replace("\\", "/")
        if not separator or not re.fullmatch(r"[0-9a-fA-F]{64}", digest) or not member:
            raise ValueError(f"{path}:{number}: invalid SHA-256 member line")
        if member in members:
            raise ValueError(f"{path}:{number}: duplicate member {member}")
        members[member] = digest.lower()
    if not members:
        raise ValueError(f"{path}: empty member list")
    return members


def matching_members(pattern, members):
    if not any(character in pattern for character in "*?["):
        return [pattern] if pattern in members else []
    parts = pattern.split("/")
    matches = []
    for member in members:
        segments = member.split("/")
        if len(parts) == len(segments) and all(
            fnmatchcase(segment, part) for segment, part in zip(segments, parts)
        ):
            matches.append(member)
    return matches


def check_inventory(members, pins):
    covered = set()
    mismatches = []
    with pins.open(encoding="utf-8", newline="") as source:
        for row in csv.DictReader(source, delimiter="\t"):
            if row["platform"] != "windows":
                continue
            matches = matching_members(row["path"], members)
            covered.update(matches)
            if row["status"] == "CONFIRMED":
                for member in matches:
                    expected = row["digest"].lower()
                    if expected != members[member]:
                        mismatches.append(
                            f"HASH MISMATCH {member} (pin {row['path']}: "
                            f"{expected or '<missing>'}, shipped: {members[member]})"
                        )
    return sorted(members.keys() - covered), sorted(mismatches)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("members", type=Path, help="Portable package SHA256SUMS.txt")
    parser.add_argument("--pins", type=Path, default=PINS, help="source pins TSV")
    args = parser.parse_args()
    try:
        members = read_members(args.members)
        orphans, mismatches = check_inventory(members, args.pins)
    except (OSError, ValueError, KeyError) as error:
        parser.error(str(error))

    for member in orphans:
        print(f"ORPHAN {member}")
    for mismatch in mismatches:
        print(mismatch)
    print(f"Windows inventory: {len(members)} members, {len(orphans)} orphans, "
          f"{len(mismatches)} confirmed hash mismatches")
    return int(bool(orphans or mismatches))


if __name__ == "__main__":
    raise SystemExit(main())
