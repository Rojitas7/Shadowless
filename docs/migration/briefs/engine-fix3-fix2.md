Stream: engine-fix3, review fix round 2. Branch duo/engine-fix3-codex, HEAD 20f2d1f (patch 0406). Ownership engines/gsr/**.
Fresh session. Build: PATH=$HOME/.local/share/dev-artifacts/shadowless/build-tools/venv/bin:$PATH bash engines/gsr/build.sh --work <tmp>
(build.sh is not executable in git; meson lives in that venv). Tests: SHADOWLESS_GSR_SRC=<tmp>/src python3 -m unittest discover -s
engines/gsr/tests (without that variable every test silently skips - never report skipped runs as passing). Rebuild only when C
changed; iterate on the single test module. Amend 0406 in place (or add 0407). Each fix needs a fixture that fails before the fix.

Independent re-review findings on 0406:
1. high, CONFIRMED (~438): renameat2(..RENAME_NOREPLACE) publishes the staged file even when success is false (failed mux, inventory
   or validation). Gate the rename on success; on failure remove only the owned stage. Test: forced validation failure -> no final file.
2. high (~231): route validation can reject a replay after its final file is visible. Decide route omissions before publishing and use
   the same result for the terminal event and the saved-path callback.
3. medium (~112): an overlapping outage under 500 ms counts while active but is forgotten on recovery, so timing changes the verdict
   for identical packets. One outage policy for active and closed intervals.
4. medium (~156): the combined eviction range rejects healthy windows between disjoint outages. Keep per-interval outages for as long
   as their packets stay saveable. Test: two disjoint outages, save a window between them -> accepted.
Rules: offline only; never run the recorder against a real desktop, audio server or recordings; no network/installs/sudo; leave changes
uncommitted; short report (per finding: fix, fixture name, failed-before yes/no, test counts with skips).
