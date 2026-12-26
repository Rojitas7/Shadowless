Stream: core-recovery, review fix round 1. Worktree: this one (branch duo/core-recovery-codex, HEAD 2dbce89 = your previous work, committed).
Same ownership as before: crates/core/src/spool/**, crates/core/src/ipc/recovery.rs, crates/media/src/recovery* and stems.rs,
docs/migration/CORE_SPOOL_RECOVERY.md. Not ipc/capture.rs or ipc/core.rs (the integration owner wires the root-journal hook and
updates the lifecycle fixture). Fresh session: read `git show --stat HEAD` and the files below; do not redo earlier work.

Fix these independent-review findings (static review of 2dbce89), each with a focused test:
1. high, crates/media/src/recovery/spool.rs:164 - a crash after moving a file into quarantine leaves a directory that retry treats as
   unexpected; during stage cleanup this can block the whole Recovery Store. Journal quarantine moves and reconcile them before checking
   directory contents. Test: crash (simulated kill point) right after the quarantine rename, then reopen/retry.
2. high, crates/media/src/recovery.rs:999 - a missing or externally replaced recording makes spool repair fail on every store open,
   blocking history and restore for unrelated clips. Defer the conflicted transaction (preserve all its files, report it) and keep
   other entries usable. Test: replaced/missing target, then list/restore an unrelated clip.
3. medium, crates/media/src/recovery/spool.rs:313 - cancellation or I/O failure during a cross-volume backup copy leaves an unindexed
   `.clip` that retention never removes. Journal the copy identity before writing and remove only that verified partial copy on rollback.
   Test: cancel mid-copy (cross-device path forced in the test).
4. medium, crates/core/src/ipc/recovery.rs:469 - roots are journaled only at startup. Make the journaling entry point idempotent and cheap
   so the integration owner can call it on every validated output-root change and before the first spool in a root; document the call
   contract in CORE_SPOOL_RECOVERY.md. Test: switch output twice, restart, orphans of both roots found (call the entry point directly).
Also known, decide and document (no large redesign): renameat2(RENAME_EXCHANGE) has no fallback, so publication on filesystems without
it (exFAT, ntfs3, FUSE, NFS) can never complete; it fails safe. Either add a safe fallback or return a clear, classified error that Core
can show ("this drive does not support safe recovery replacement") and add a test with a forced EINVAL.

Rules: never delete anything unverified; originals only via the Recovery Store transaction. Offline focused tests only
(RUSTUP_TOOLCHAIN=stable, `cargo test --offline -p shadowless-media` and the spool tests of shadowless-core-proto; use crate::test_serial
against fork/flock flakes). Known pre-existing flake, not yours: recovery::tests::boot_and_session_expiry_require_explicit_policies.
Safety: no real desktop/audio/recordings/config, no network, no installs, no sudo; work only in this worktree; leave changes
uncommitted; end with a short report (changes, files, commands + results, unverified, risks).
