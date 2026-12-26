# Targeted independent verification: integrated critical path (read-only)

Repo state: `dev/0.4.0-unified` @ 181d8f6. Review ONLY `git diff d930aa0 181d8f6 -- crates` (Claude-authored):
- 019f805 media recovery: removable rollback when a cross-device backup was created but not journaled.
- 724ff49 core spool: `finish_interrupted_cleanup` (session dir holding only done quarantine journals).
- 3384015 recovery roots: a failing former root no longer hides healthy roots.
- 8267c12 `Command::changes_another_store` → recovery-changed notification.
- 181d8f6 Core adoption of engine contract (`engines/gsr/ENGINE_CONTRACT.md` "Capabilities", "Publication", "Events"):
  gsr-adapter `contract_events.rs`, `process.rs::read_markers`, `lib.rs` (`await_audio_ready`, `take_terminal`,
  drain_markers), `backend.rs` launch; core `spool/mod.rs` (`verify_publication`, `verify_inventory`,
  `engine_cleanup_candidate`, scan), `spool/manifest.rs` receipt parse.

Scenarios to attack (only these):
1. Crash/kill at every step of engine publication (writing/staged/published/receipt/journal retirement) and of
   Core cleanup: can Core delete spool stems that are not provably in the base, or remux stems twice?
2. Receipt forgery/mismatch: wrong dev/ino, symlink or replaced base, base path differing from manifest, partial
   receipt, receipt + contradictory journal.
3. Event parsing: oversized, malformed, incomplete (no newline / EOF), non-UTF-8, duplicate and conflicting
   ready/inventory events, memory bound per line, reader resynchronisation.
4. H1: ready ack timeout and mismatch handling; old engines (bits absent) must keep v1 behaviour and never be
   reported as acknowledged/inventoried.
5. H5: an inventory that passes checks while the saved file lacks or misplaces audio; replay vs recording.
6. The four post-merge fixes: any data loss or retained-forever regression they introduce.

Rules: read-only; do not edit the repo. Use temp dirs, synthetic media and existing fixtures only (no real
desktop, audio, PipeWire, input, sudo). `RUSTUP_TOOLCHAIN=stable cargo test --offline -p <crate>` is allowed.
Report only reproducible findings: for each, severity (high/medium/low), file:line, concrete failure scenario,
and a regression test sketch (Rust, fitting the existing test modules) that fails today. No style nits, no
speculative findings, no broad redesign. If nothing reproducible: say so per scenario in one line. Max ~60 lines.
