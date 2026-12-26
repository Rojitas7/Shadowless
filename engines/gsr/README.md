# Shadowless engine (patched GPU Screen Recorder)

Preferred Linux capture backend. See `ENGINE_CONTRACT.md` for the interface and `PROVENANCE.md` for sources and licensing.

| Path | Content |
|---|---|
| `UPSTREAM` | pinned upstream tag and commit |
| `patches/` | the applied series: titles, dynamic audio, recording position, managed parent binding, contract + spool dir, spool path check, parent-binding gate, excluded-app silence (0414), overflow exclusions (0415), audible remainder (0416) |
| `deferred/` | legacy patches against 6.1.7 kept for reference, **not applied** (0900 live gain is superseded by patches/0200; 0901 KMS staging dropped) |
| `build.sh` | clone, verify pin, `git am`, build, print hashes. Touches nothing outside its work directory |
| `tests/` | hardware-free tests (`SHADOWLESS_GSR_SRC=<patched tree> python3 -m unittest discover -s engines/gsr/tests`) |

Phase A status and open items: `HANDOFF.md`.
