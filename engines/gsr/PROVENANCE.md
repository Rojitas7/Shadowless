# Engine provenance and distribution

* Upstream: GPU Screen Recorder, `UPSTREAM` pins tag **6.2.1**, commit `663efa8d52ec9c4914d521be82f67769a456fdc7`.
* Modification: the ordered series in `patches/` (git `format-patch`, applied with `git am` by `build.sh`).
  The source is therefore always *exactly* pinned upstream + these files. Patches carry the modification notices
  required by GPL-3.0 section 5(a); upstream copyright and `LICENSE` remain untouched in the tree.
* Previous fork: 6.1.7 (`1d4946a`) with local changes, ported here. Differences from that fork:
  live gain and KMS-helper staging are **not applied** (`deferred/`); upstream clock-drift compensation (6.2.0) and
  replay-save error reporting (6.2.1) are kept; the parent-death binding no longer depends on the launcher.
* License: GPL-3.0-only. The engine runs as a separate process; Core talks to it through its command line,
  environment, log lines and IPC only.
* Distribution obligations when a binary is shipped: ship or offer, for as long as the binary is distributed,
  the corresponding source (`build.sh --source-tarball` produces the exact patched tree), the build recipe
  (`build.sh`, `UPSTREAM`, `patches/`), the GPL-3.0 text, and the licenses/sources of the bundled libraries
  (the Linux FFmpeg is GPL-3.0). Record the binary SHA-256 and the patched tree hash with each release.
  This is an engineering checklist, not legal advice.
* Reproducibility: `build.sh` prints the patched tree hash (`git rev-parse HEAD^{tree}`); equal inputs give an equal hash.
