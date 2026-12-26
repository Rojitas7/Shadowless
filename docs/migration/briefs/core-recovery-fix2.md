Stream: core-recovery, review fix round 2. Branch duo/core-recovery-codex, HEAD 1e2a77f (round 1, committed). Same ownership as round 1
(crates/core/src/spool/**, crates/core/src/ipc/recovery.rs, crates/media/src/recovery*, docs/migration/CORE_SPOOL_RECOVERY.md).
Fresh session: read `git show --stat HEAD HEAD~1` and only the code around the lines below. Do not re-read unrelated files; run only the
focused tests while iterating (`cargo test --offline -p shadowless-media recovery::spool`, `-p shadowless-core-proto spool`), the full
crates once at the end. Each fix needs a regression test that FAILS before the fix (state that it did).

Independent re-review findings (confirmed by the integration owner where marked):
1. high, CONFIRMED, crates/media/src/recovery/spool.rs ~749: entries.push + clear_journal happen before save(); if save() fails the
   in-memory index keeps the entry and a retry/reconcile pushes it again -> duplicate id -> store unreadable. Make finalization
   idempotent (reload durable index or check id before push; keep the journal until the index is durable). Test: inject a save failure.
2. medium, crates/core/src/spool/mod.rs ~657: retry calls list(), which can expire the backup that authorizes spool cleanup after a
   restart. Pin it until cleanup completes. Test: restart with retention expiry due.
3. medium, crates/core/src/spool/mod.rs ~990: crash after deleting commit.json leaves a cleanup journal that retry rejects because the
   commit is missing. Persist a verified final cleanup phase before removing commit.json. Test: kill point right after removal.
4. medium, crates/core/src/spool/mod.rs ~1038: pre-upgrade publish receipts lack inventory/proof so interrupted remuxes with intact
   originals can never retry. Add a legacy read path that revalidates original + sources before issuing a new proof, or document why
   retention-for-review is the deliberate outcome (then test that it is retained and reported, not stuck).
5. medium, crates/core/src/ipc/recovery.rs ~428: an unreadable historical-root journal blocks list/recover/dismiss for the healthy
   current root. Degrade: keep current root usable and report the unreadable history. Test: corrupt roots.json.
Rules as round 1: never delete unverified data; offline tests only (RUSTUP_TOOLCHAIN=stable, crate::test_serial); known flake
recovery::tests::boot_and_session_expiry_require_explicit_policies is not yours; the lifecycle fixture
durable_engine_commit_is_retained_when_core_cannot_verify_cleanup is the integration owner's. No real desktop/audio/recordings/config,
no network/installs/sudo; leave changes uncommitted; short report (per finding: fix, test name, failed-before yes/no).
