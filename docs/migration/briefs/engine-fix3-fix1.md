Stream: engine-fix3, review fix round 1. Worktree: this one (branch duo/engine-fix3-codex, HEAD b6d194b = your patches 0400-0405, committed).
Ownership as before: engines/gsr/** (patch series, tests, ENGINE_CONTRACT.md). Fresh session: rebuild your patched tree from the series
with the documented workflow (engines/gsr/build.sh / README) and amend the series; keep numbering 0400+ (amend in place or add 0406+).

Fix these independent-review findings (static review of b6d194b), each with a hardware-free fixture in engines/gsr/tests:
1. high, patch 0402 (~line 1345) - a transient route failure rejects every later replay save, even after the affected packets aged out.
   Timestamp route failures and compare them against the saved replay window; keep server disconnects sticky.
2. medium, patch 0402 (~line 1545) - replay validation skips video packets and accepts matching audio counts even if muxing shifted
   timestamps outside the expected window. Verify video and audio packet counts and timestamp coverage of the saved file.
3. medium, patch 0403 (~line 164) - closing the exclusive reservation before the muxer reopens the path lets a replacement file be
   overwritten and can leave an empty file on startup failure. Mux through the reserved descriptor (or equivalent no-reopen scheme) and
   remove only the owned file on startup failure.
Contract note: Core (spool owner) currently requires the durable commit.json after a restart; your 0401 "Cleaned" state removes it and
keeps published_dev/published_ino in the manifest. Do not change that behaviour, but make sure ENGINE_CONTRACT.md states precisely which
manifest fields prove publication so Core can adopt them (exact keys, types, when synced).

Rules: offline build and tests only (`engines/gsr/build.sh` offline, `python3 -m unittest discover -s engines/gsr/tests`); never run
the recorder against a real desktop, audio server or recordings; no network, installs or sudo; work only in this worktree; leave changes
uncommitted; end with a short report (changes, files, commands + results, unverified, risks).
