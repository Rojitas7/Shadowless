# 0.4.0 audio parity: work streams, ownership and interfaces

Release rule: full legacy parity (`LEGACY_PARITY.md` is the gate). Engine contract: `engines/gsr/ENGINE_CONTRACT.md`.
Review input: `DYNAMIC_AUDIO_REVIEW_PHASE_A.md`. Lead/integrator: Claude. Implementers: Codex via Duo, one worktree per stream.

## Streams and file ownership (no two streams edit the same file)
| Stream | Phase | Owns | Must not touch |
|---|---|---|---|
| engine-stab | A/B/C engine side | `engines/gsr/patches/0100-0199*`, `engines/gsr/ENGINE_CONTRACT.md`, `engines/gsr/tests/*stab*` | anything outside `engines/gsr` |
| engine-gain | D engine side | `engines/gsr/patches/0200-0299*`, `engines/gsr/CONTRACT_GAIN_MIC.md`, `engines/gsr/tests/*gain*` | ENGINE_CONTRACT.md, other streams' patches |
| core-audio | B (+ Core half of D) | `crates/gsr-adapter/**`, `crates/contracts/**`, `crates/core/src/**` except `spool/` and `ipc/recovery.rs`, `docs/migration/CORE_AUDIO_ROUTING.md` | `engines/`, `apps/`, `crates/media/` |
| core-spool | C | `crates/media/src/stems.rs` (+ one `mod` line in `lib.rs`), `crates/core/src/spool/**`, `crates/core/src/ipc/recovery.rs`, `docs/migration/CORE_SPOOL_RECOVERY.md` | all other `crates/core` files (expose a small API; core-audio wires it) |
| ui-mixer | E | `apps/shadowless-app/**` | `crates/`, `engines/` |

Engine streams build the patched tree out of tree: `GSR_UPSTREAM_URL=$HOME/.local/share/dev-artifacts/shadowless/gsr-upstream.git PATH=$HOME/.local/share/dev-artifacts/shadowless/build-tools/venv/bin:$PATH engines/gsr/build.sh --work <fresh dir>`; develop in that git tree, export new patches with `git format-patch --start-number <N>`; the final check is a fresh `build.sh` + `tests`. Never launch the recorder against a real desktop or real audio; hardware behaviour is validated in Phase F.

## Interfaces (frozen unless the lead changes them)
1. **Spool location.** Core creates `<clips_root>/.shadowless-spool/<session-id>/` (mode 0700, same filesystem as the recordings) before launching the engine and passes it as `SHADOWLESS_AUDIO_SPOOL_DIR`. The engine creates `shadowless-audio-XXXXXX/` inside it. Hidden, so the library ignores it.
2. **Spool manifest (engine writes, Core reads).** `<spool>/shadowless-audio-XXXXXX/manifest.json`, written atomically (temp + rename) at start, on every stem registration and when the base file is known: `{"version":1,"base":"<abs path>|null","origin_us":<int>|null,"stems":[{"index":0,"file":"0.mkv","kind":"app|remainder|microphone","name":"App: Discord","app":"Discord","game":false,"stream_index":3,"first_audio_frame_us":<int>}]}`. `name` is the stream title that finalize writes.
3. **Engine events** (log lines, prefix `gsr info: `), additions to the contract: `shadowless-audio-app-failed: {"name":..,"reason":..}` (non-fatal), `shadowless-audio-overflow: {"name":..}`, `shadowless-audio-finalized: {"path":..,"streams":N}`. Existing: `shadowless-audio-app`, `shadowless-audio-finalizing: progress`.
4. **Overflow policy (engine-stab).** At the 64-stem cap the recording continues. Additional applications are routed into the `PC (other)` remainder track (physically mixed) and each one is announced with `shadowless-audio-overflow`; nothing is dropped or recorded twice. Core marks the remainder stream `mixed: true` in the layout with the overflowed names.
5. **Levels file** (engine-gain reads, core-audio writes): one line `system microphone game music\n`, linear gains, atomically replaced; legacy-compatible with the 2-value form. Ranges as in `deferred/0900` (`audio_gain.h`).
6. **Layout** (core-audio produces at finalize, from the manifest and the final file): physical order = base-file audio streams, then stems by manifest `index`. Written with the existing `shadowless_audio_layout` tag (`crates/media/src/audio_layout.rs`); a stream that physically mixes several sources lists all of them and sets `mixed`. Truth is checked against `ffprobe` stream titles, never inferred from the plan.
7. **Recovery** (core-spool): Core journals `session.json` (`launching|capturing|stopping|finalizing|done|failed`, engine pin, mode, base path) in the session spool dir before launch. After a crash or failed finalize, Core remuxes base + stems itself with ffmpeg stream copy (crate `media`), validates stream count/duration, publishes through the Recovery Store (original preserved first), accounts free space before starting, and deletes the spool only after verified publish.

## Merge order
engine-stab, engine-gain -> rebuild series, fresh build + tests; core-audio; core-spool; ui-mixer. Lead cross-reviews each (Sol reviewer or another Codex job) before merging into `dev/0.4.0-unified`.
