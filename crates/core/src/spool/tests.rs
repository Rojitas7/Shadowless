use super::*;
use std::io::Write as _;

#[test]
fn spool_session_is_private_and_live_sessions_are_skipped() {
    let _serial = crate::test_serial();
    let clips = tempfile::tempdir().unwrap();
    let mut session = open_session(clips.path()).unwrap();
    assert_eq!(
        fs::metadata(session.env_value()).unwrap().mode() & 0o777,
        0o700
    );
    session
        .set_context("test-pin", CaptureMode::Recording)
        .unwrap();
    session.transition(State::Capturing, None).unwrap();
    assert!(scan(clips.path()).unwrap().is_empty());
    drop(session);
    assert_eq!(
        scan(clips.path()).unwrap()[0].class,
        Class::NothingToRecover
    );
}

#[test]
fn spool_refuses_symlinked_roots_and_reports_partial_data() {
    let _serial = crate::test_serial();
    let clips = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), clips.path().join(ROOT)).unwrap();
    assert!(open_session(clips.path()).is_err());
    assert!(fs::read_dir(outside.path()).unwrap().next().is_none());
    fs::remove_file(clips.path().join(ROOT)).unwrap();

    let session = open_session(clips.path()).unwrap();
    let engine = session.env_value().join("shadowless-audio-test");
    fs::create_dir(&engine).unwrap();
    fs::write(engine.join("manifest.json"), br#"{"version":1,"stems":["#).unwrap();
    fs::write(engine.join("0.mkv"), b"retained").unwrap();
    drop(session);
    assert_eq!(
        scan(clips.path()).unwrap()[0].class,
        Class::UnrecoverableKeep
    );
    assert_eq!(fs::read(engine.join("0.mkv")).unwrap(), b"retained");
}

fn fixture(clips: &Path) -> Option<(SpoolSession, PathBuf, PathBuf)> {
    use std::process::Command;

    if !["ffmpeg", "ffprobe"].iter().all(|name| {
        Command::new(name)
            .arg("-version")
            .output()
            .is_ok_and(|out| out.status.success())
    }) {
        return None;
    }
    let mut session = open_session(clips).unwrap();
    let base = clips.join("base.mkv");
    session
        .set_context("test-pin", CaptureMode::Recording)
        .unwrap();
    session.transition(State::Capturing, Some(&base)).unwrap();

    let engine_name = OsStr::new("shadowless-audio-test");
    session.dir.create(engine_name).unwrap();
    let engine = session.engine(engine_name.to_str().unwrap()).unwrap();
    let stem = engine.path.join("0.mkv");
    let ffmpeg = |args: &[&str], output: &Path| {
        assert!(Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i"])
            .args(args)
            .arg(output)
            .status()
            .unwrap()
            .success());
    };
    ffmpeg(
        &["testsrc2=s=96x64:r=12", "-t", "3", "-c:v", "mpeg4"],
        &base,
    );
    ffmpeg(&["sine=frequency=440", "-t", "1", "-c:a", "aac"], &stem);
    // Old manifest: journal supplies the base and continuous zero origin.
    fs::write(engine.path.join(manifest::NAME), br#"{"stems":[{"index":3,"file":"0.mkv","name":"App: Synthetic","first_audio_frame_us":1000000}]}"#).unwrap();
    session.transition(State::Stopping, None).unwrap();
    Some((session, base, stem))
}

#[test]
fn spool_space_preflight_and_cancellation_preserve_the_original_and_sources() {
    let _serial = crate::test_serial();
    use shadowless_media::recovery::Retention;

    let clips = tempfile::tempdir().unwrap();
    let Some((mut session, base, stem)) = fixture(clips.path()) else {
        return;
    };
    let directory = session.env_value().to_path_buf();
    let outputs = (fs::read(&base).unwrap(), fs::read(&stem).unwrap());
    let store = RecoveryStore::new(clips.path(), None, Retention::Manual)
        .unwrap()
        .with_free_space(|_| Ok(0));
    let tools = ToolPaths {
        ffmpeg: "unused-ffmpeg".into(),
        ffprobe: "unused-ffprobe".into(),
    };
    let result = session.finalize(&store, &tools, None, &CancellationToken::new());
    assert!(
        matches!(
            result,
            Err(MediaError::InsufficientSpace { available: 0, .. })
        ),
        "{result:?}"
    );
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert!(matches!(
        session.finalize(&store, &tools, None, &cancel),
        Err(MediaError::Cancelled)
    ));
    assert_eq!(fs::read(&base).unwrap(), outputs.0);
    assert_eq!(fs::read(&stem).unwrap(), outputs.1);
    assert!(!clips.path().join(".shadowless-recovery").exists());
    drop(session);
    assert!(directory.is_dir());
    assert_eq!(scan(clips.path()).unwrap()[0].class, Class::Recoverable);
}

#[test]
fn spool_missing_stem_is_kept() {
    let _serial = crate::test_serial();
    let clips = tempfile::tempdir().unwrap();
    let Some((session, base, stem)) = fixture(clips.path()) else {
        return;
    };
    let dir = session.env_value().to_path_buf();
    fs::rename(stem, dir.join("detached.mkv")).unwrap();
    let id = session.id.clone();
    drop(session);
    assert_eq!(
        scan(clips.path()).unwrap()[0].class,
        Class::UnrecoverableKeep
    );
    let store = RecoveryStore::new(clips.path(), None, Default::default()).unwrap();
    let original = fs::read(&base).unwrap();
    assert!(recover(
        clips.path(),
        &id,
        &store,
        &ToolPaths::default(),
        &CancellationToken::new()
    )
    .is_err());
    assert_eq!(fs::read(base).unwrap(), original);
    assert!(dir.join("detached.mkv").exists());
}

fn committed_fixture(session: &SpoolSession, base: &Path, stem: &Path, state: &str) -> Vec<u8> {
    let original = fs::metadata(base).unwrap();
    let payload = session
        .payload(&session.journal().unwrap())
        .unwrap()
        .unwrap();
    let output = base.with_file_name("base.mkv.dynamic-abc123");
    stems::remux(
        &ToolPaths::default(),
        base,
        &test_stems(&payload),
        payload.origin_us,
        &output,
        None,
        &CancellationToken::new(),
    )
    .unwrap();
    fs::rename(&output, base).unwrap();
    let published = fs::metadata(base).unwrap();
    fs::write(
        stem.with_file_name(manifest::NAME),
        json!({
            "version": 1, "base": base, "origin_us": 0, "end_us": 3_000_000,
            "base_dev": original.dev(), "base_ino": original.ino(),
            "stems": [{"index": 3, "file": "0.mkv", "name": "App: Synthetic", "stream_index": 1}],
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        stem.with_file_name(COMMIT),
        json!({
            "version": 1, "state": state, "base": base, "stage": output, "end_us": 3_000_000,
            "base_dev": original.dev(), "base_ino": original.ino(),
            "stage_dev": published.dev(), "stage_ino": published.ino(),
        })
        .to_string(),
    )
    .unwrap();
    fs::read(base).unwrap()
}

fn test_stems(payload: &Payload) -> Vec<stems::Stem> {
    payload.stems.iter().map(|(stem, _)| stem.clone()).collect()
}

#[test]
fn spool_cleans_a_successful_durable_engine_stop() {
    let _serial = crate::test_serial();
    for state in ["committed", "cleaned"] {
        let clips = tempfile::tempdir().unwrap();
        let (mut session, base, stem) = fixture(clips.path()).expect("fixture requires FFmpeg");
        let bytes = committed_fixture(&session, &base, &stem, state);
        let dir = session.env_value().to_path_buf();
        session
            .verify_engine_recording(&base, 2, None, &ToolPaths::default())
            .unwrap();
        session.finish_engine_stop(true).unwrap();
        assert!(!dir.exists());
        assert_eq!(fs::read(&base).unwrap(), bytes);
    }
}

#[test]
fn spool_resumes_verified_engine_cleanup_after_partial_unlink() {
    let _serial = crate::test_serial();
    let clips = tempfile::tempdir().unwrap();
    let (session, base, stem) = fixture(clips.path()).expect("fixture requires FFmpeg");
    let verified_bytes = committed_fixture(&session, &base, &stem, "committed");
    let mut journal = session.journal().unwrap();
    let files = session.engine_cleanup_candidate(&journal).unwrap().unwrap();
    journal["engine_cleanup"] = json!({"base": base, "inventory": files.inventory(&session.id).unwrap(),
        "staged": session.base_stamp(&base).unwrap(), "change": change_time(&fs::metadata(&base).unwrap())});
    session.dir.write_journal(&journal).unwrap();
    fs::remove_file(stem).unwrap();
    let path = session.env_value().to_path_buf();
    let id = session.id.clone();
    drop(session);
    assert_eq!(scan(clips.path()).unwrap()[0].class, Class::Recoverable);
    let store = RecoveryStore::new(clips.path(), None, Default::default()).unwrap();
    let cancel = CancellationToken::new();
    assert_eq!(
        recover(clips.path(), &id, &store, &ToolPaths::default(), &cancel).unwrap(),
        base
    );
    assert!(!path.exists());
    assert_eq!(fs::read(base).unwrap(), verified_bytes);
}

#[derive(Debug)]
pub(super) struct EngineCleanupCrash;

#[test]
fn spool_resumes_after_engine_commit_removal() {
    let _serial = crate::test_serial();
    let clips = tempfile::tempdir().unwrap();
    let (mut session, base, stem) = fixture(clips.path()).expect("fixture requires FFmpeg");
    let published = committed_fixture(&session, &base, &stem, "committed");
    STOP_AFTER_ENGINE_COMMIT_REMOVAL.set(true);
    let crash = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        session
            .verify_engine_recording(&base, 2, None, &ToolPaths::default())
            .unwrap();
    }));
    assert!(crash.unwrap_err().is::<EngineCleanupCrash>());
    assert!(!stem.with_file_name(COMMIT).exists());
    assert!(stem.with_file_name(manifest::NAME).exists());
    assert!(!stem.exists());
    let path = session.env_value().to_owned();
    let id = session.id.clone();
    drop(session);

    let store = RecoveryStore::new(clips.path(), None, Default::default()).unwrap();
    let tools = ToolPaths::default();
    let cancel = CancellationToken::new();
    fs::write(&stem, b"unexpected after metadata phase").unwrap();
    assert_eq!(scan(clips.path()).unwrap()[0].class, Class::UnrecoverableKeep);
    assert!(recover(clips.path(), &id, &store, &tools, &cancel).is_err());
    assert_eq!(fs::read(&stem).unwrap(), b"unexpected after metadata phase");
    assert!(stem.with_file_name(manifest::NAME).exists());
    fs::remove_file(stem).unwrap();
    assert_eq!(scan(clips.path()).unwrap()[0].class, Class::Recoverable);
    assert_eq!(
        recover(clips.path(), &id, &store, &tools, &cancel).unwrap(),
        base
    );
    assert!(!path.exists());
    assert_eq!(fs::read(base).unwrap(), published);
}

#[test]
fn spool_recovery_keeps_an_engine_output_with_extra_tracks_and_different_titles() {
    let _serial = crate::test_serial();
    let clips = tempfile::tempdir().unwrap();
    let Some((mut session, base, stem)) = fixture(clips.path()) else {
        return;
    };
    let journal = session.journal().unwrap();
    let payload = session.payload(&journal).unwrap().unwrap();
    let tools = ToolPaths::default();
    let cancel = CancellationToken::new();
    let output = clips.path().join("engine-output.mkv");
    stems::remux(
        &tools,
        &base,
        &test_stems(&payload),
        payload.origin_us,
        &output,
        None,
        &cancel,
    )
    .unwrap();
    fs::rename(output, &base).unwrap();
    let verified_bytes = fs::read(&base).unwrap();
    fs::write(stem.with_file_name(manifest::NAME), br#"{"version":1,"stems":[{"index":3,"file":"0.mkv","name":"App: Different","stream_index":1}]}"#).unwrap();
    let store = RecoveryStore::new(clips.path(), None, Default::default()).unwrap();
    assert!(matches!(
        session.finalize(&store, &tools, None, &cancel),
        Err(MediaError::InvalidSource(_))
    ));
    assert_eq!(fs::read(base).unwrap(), verified_bytes);
    assert!(stem.exists());
}

#[test]
fn spool_resume_before_and_after_replacement_is_idempotent() {
    let _serial = crate::test_serial();
    use shadowless_media::recovery::Retention;

    for committed in [false, true] {
        let clips = tempfile::tempdir().unwrap();
        let Some((session, base, stem)) = fixture(clips.path()) else {
            return;
        };
        let store = RecoveryStore::new(clips.path(), None, Retention::Manual).unwrap();
        let original = fs::read(&base).unwrap();
        let tools = ToolPaths::default();
        let cancel = CancellationToken::new();
        let mut journal = session.journal().unwrap();
        let payload = session.payload(&journal).unwrap().unwrap();
        journal["state"] = json!(State::Finalizing.as_str());
        let result = session.publish_payload(
            &mut journal,
            &store,
            &tools,
            None,
            &cancel,
            &payload,
            || {
                if !committed {
                    cancel.cancel();
                }
            },
        );
        assert_eq!(result.is_ok(), committed, "{result:?}");
        // Simulate process loss before the spool could record completion or clean up.
        let dir = session.env_value().to_path_buf();
        let id = session.id.clone();
        assert!(stem.exists());
        let prior = fs::read(&base).unwrap();
        assert_eq!(prior == original, !committed);
        drop(session);
        let entries = scan(clips.path()).unwrap();
        assert_eq!(entries[0].class, Class::Recoverable, "{entries:?}");
        let mut recovery_tools = tools.clone();
        if committed {
            // A retry must recognize the published file without starting FFmpeg.
            recovery_tools.ffmpeg = "unused-ffmpeg".into();
        }
        let cancel = CancellationToken::new();
        recover(clips.path(), &id, &store, &recovery_tools, &cancel).unwrap();
        assert!(!dir.exists());
        let published = fs::read(&base).unwrap();
        assert_ne!(published, original);
        if committed {
            assert_eq!(published, prior);
        }
        let entries = store.list().unwrap();
        assert_eq!(entries.len(), 1);
        let (backup, _) = store.preview_source(&entries[0].version_id).unwrap();
        assert_eq!(fs::read(backup).unwrap(), original);
    }
}

#[test]
fn spool_restart_pins_expired_backup_until_cleanup() {
    let _serial = crate::test_serial();
    use shadowless_media::recovery::{RecoverySession, Retention};

    let clips = tempfile::tempdir().unwrap();
    let (session, base, stem) = fixture(clips.path()).expect("fixture requires FFmpeg");
    let store = RecoveryStore::new(clips.path(), None, Retention::Session)
        .unwrap()
        .with_session(RecoverySession::default());
    let tools = ToolPaths::default();
    let cancel = CancellationToken::new();
    let mut journal = session.journal().unwrap();
    let payload = session.payload(&journal).unwrap().unwrap();
    session
        .publish_payload(&mut journal, &store, &tools, None, &cancel, &payload, || {})
        .unwrap();
    let published = fs::read(&base).unwrap();
    let path = session.env_value().to_owned();
    let id = session.id.clone();
    drop(session);
    drop(store);

    let restarted = RecoveryStore::new(clips.path(), None, Retention::Session)
        .unwrap()
        .with_session(RecoverySession::default());
    // Startup sweeps the store before the user can retry the spool.
    assert_eq!(restarted.sweep().unwrap(), 0);
    let entries = restarted.list().unwrap();
    assert!(entries[0].pending);
    assert!(restarted.delete(&entries[0].version_id).is_err());
    assert!(stem.exists());
    recover(clips.path(), &id, &restarted, &tools, &cancel).unwrap();
    assert!(!path.exists());
    assert_eq!(fs::read(base).unwrap(), published);
    assert_eq!(restarted.sweep().unwrap(), 1);
}

#[test]
fn spool_retries_legacy_publish_with_verified_original_and_sources() {
    let _serial = crate::test_serial();
    use shadowless_media::recovery::Retention;

    for changed in [false, true] {
        let clips = tempfile::tempdir().unwrap();
        let (session, base, stem) = fixture(clips.path()).expect("fixture requires FFmpeg");
        let mut journal = session.journal().unwrap();
        let payload = session.payload(&journal).unwrap().unwrap();
        let inventory = payload.files.inventory(&session.id).unwrap();
        let legacy_stage = clips.path().join("old-stage");
        fs::write(&legacy_stage, b"old stage").unwrap();
        journal["publish"] = json!({
            "original": payload.original, "staged": stamp(&fs::metadata(&legacy_stage).unwrap()),
            "engine": inventory["engine"], "sources": inventory["sources"],
        });
        fs::remove_file(legacy_stage).unwrap();
        session.dir.write_journal(&journal).unwrap();
        let id = session.id.clone();
        drop(session);
        if changed {
            fs::write(&stem, b"changed stem").unwrap();
        }

        let original = fs::read(&base).unwrap();
        let entry = &scan(clips.path()).unwrap()[0];
        let store = RecoveryStore::new(clips.path(), None, Retention::Manual).unwrap();
        let result = recover(
            clips.path(),
            &id,
            &store,
            &ToolPaths::default(),
            &CancellationToken::new(),
        );
        if changed {
            assert_eq!(entry.class, Class::UnrecoverableKeep);
            assert!(result.is_err());
            assert_eq!(fs::read(&base).unwrap(), original);
            assert_eq!(fs::read(&stem).unwrap(), b"changed stem");
        } else {
            assert_eq!(entry.class, Class::Recoverable, "{entry:?}");
            assert_eq!(result.unwrap(), base);
            assert!(!stem.exists());
            let entries = store.list().unwrap();
            let (backup, _) = store.preview_source(&entries[0].version_id).unwrap();
            assert_eq!(fs::read(backup).unwrap(), original);
        }
    }
}

#[test]
fn spool_rejects_a_forged_publish_receipt() {
    let _serial = crate::test_serial();
    let clips = tempfile::tempdir().unwrap();
    let (mut session, base, stem) = fixture(clips.path()).expect("fixture requires FFmpeg");
    let mut journal = session.journal().unwrap();
    let payload = session.payload(&journal).unwrap().unwrap();
    let original = payload.original.clone();
    let decoy = clips.path().join("decoy");
    fs::rename(&base, &decoy).unwrap();
    fs::write(&base, b"not verified media").unwrap();
    journal["publish"] = json!({
        "original": original, "staged": session.base_stamp(&base).unwrap(),
        "inventory": payload.files.inventory(&session.id).unwrap(),
    });
    session.dir.write_journal(&journal).unwrap();
    let store = RecoveryStore::new(clips.path(), None, Default::default()).unwrap();
    assert!(session
        .finalize(
            &store,
            &ToolPaths::default(),
            None,
            &CancellationToken::new()
        )
        .is_err());
    assert!(stem.exists());
    assert_eq!(fs::read(&base).unwrap(), b"not verified media");
}

#[test]
fn spool_quarantine_keeps_a_symlink_swapped_in_after_opening() {
    let _serial = crate::test_serial();
    let clips = tempfile::tempdir().unwrap();
    let session = open_session(clips.path()).unwrap();
    let name = OsStr::new("payload");
    let source = session.env_value().join(name);
    let moved = session.env_value().join("moved");
    let outside = clips.path().join("outside");
    fs::write(&source, b"verified source").unwrap();
    fs::write(&outside, b"unrelated").unwrap();
    let held = session.dir.file(name).unwrap();
    fs::rename(&source, &moved).unwrap();
    std::os::unix::fs::symlink(&outside, &source).unwrap();
    assert!(quarantine_remove(&session.dir.fd, name, &held).is_err());
    assert!(fs::symlink_metadata(&source).unwrap().is_symlink());
    assert_eq!(fs::read(moved).unwrap(), b"verified source");
    assert_eq!(fs::read(outside).unwrap(), b"unrelated");
}

#[test]
fn spool_remux_keeps_a_stem_swapped_after_verification() {
    let _serial = crate::test_serial();
    let clips = tempfile::tempdir().unwrap();
    let (session, base, stem) = fixture(clips.path()).expect("fixture requires FFmpeg");
    let before = fs::read(&base).unwrap();
    let mut journal = session.journal().unwrap();
    let payload = session.payload(&journal).unwrap().unwrap();
    let moved = clips.path().join("moved.mkv");
    let outside = clips.path().join("unrelated.mkv");
    fs::rename(&stem, &moved).unwrap();
    fs::write(&outside, b"not media").unwrap();
    std::os::unix::fs::symlink(&outside, &stem).unwrap();
    let store = RecoveryStore::new(clips.path(), None, Default::default()).unwrap();
    let error = session
        .publish_payload(
            &mut journal,
            &store,
            &ToolPaths::default(),
            None,
            &CancellationToken::new(),
            &payload,
            || panic!("must not record a receipt"),
        )
        .unwrap_err();
    // A failed probe of the symlink target would report ToolFailed before the
    // receipt callback. Remux reached the callback with the original inode.
    assert!(matches!(error, MediaError::Io(_)), "{error:?}");
    assert_eq!(fs::read(&base).unwrap(), before);
    assert!(fs::symlink_metadata(stem).unwrap().is_symlink());
    assert_eq!(fs::read(outside).unwrap(), b"not media");
    assert!(moved.is_file());
}

#[test]
fn spool_concurrent_scans_skip_the_busy_lease() {
    let _serial = crate::test_serial();
    let clips = tempfile::tempdir().unwrap();
    let idle = open_session(clips.path()).unwrap();
    let idle_id = idle.id.clone();
    drop(idle);
    let busy = open_session(clips.path()).unwrap();
    let barrier = std::sync::Barrier::new(3);
    std::thread::scope(|scope| {
        let scan_once = || {
            barrier.wait();
            let rows = scan(clips.path()).unwrap();
            assert!(rows.iter().all(|row| row.id == idle_id));
            rows.len()
        };
        let first = scope.spawn(scan_once);
        let second = scope.spawn(scan_once);
        barrier.wait();
        assert!(first.join().unwrap() + second.join().unwrap() >= 1);
    });
    drop(busy);
    assert_eq!(scan(clips.path()).unwrap().len(), 2);
}

#[test]
fn spool_rejects_a_stale_committed_receipt_and_a_tampered_inventory() {
    let _serial = crate::test_serial();
    for stale_backup in [false, true] {
        let clips = tempfile::tempdir().unwrap();
        let (mut session, base, stem) = fixture(clips.path()).expect("fixture requires FFmpeg");
        let store = RecoveryStore::new(clips.path(), None, Default::default()).unwrap();
        let mut journal = session.journal().unwrap();
        let payload = session.payload(&journal).unwrap().unwrap();
        let tools = ToolPaths::default();
        let cancel = CancellationToken::new();
        session
            .publish_payload(&mut journal, &store, &tools, None, &cancel, &payload, || {})
            .unwrap();
        let published = fs::read(&base).unwrap();
        if stale_backup {
            let versions = store.list().unwrap();
            let (backup, _) = store.preview_source(&versions[0].version_id).unwrap();
            let file = fs::OpenOptions::new().write(true).open(backup).unwrap();
            let before = file.metadata().unwrap();
            use std::os::unix::fs::FileExt;
            file.write_at(b"invalid backup", 0).unwrap();
            file.set_times(fs::FileTimes::new().set_modified(before.modified().unwrap()))
                .unwrap();
        } else {
            let decoy = stem.with_file_name("1.mkv");
            fs::write(&decoy, b"unlisted").unwrap();
            journal["publish"]["inventory"]["sources"]["1.mkv"] =
                stamp(&fs::metadata(&decoy).unwrap());
            session.dir.write_journal(&journal).unwrap();
        }
        assert!(session.finalize(&store, &tools, None, &cancel).is_err());
        assert!(stem.exists());
        assert_eq!(fs::read(base).unwrap(), published);
    }
}

#[test]
fn spool_rejects_cleanup_with_a_forged_engine_receipt() {
    let _serial = crate::test_serial();
    let clips = tempfile::tempdir().unwrap();
    let (mut session, base, stem) = fixture(clips.path()).expect("fixture requires FFmpeg");
    let mut journal = session.journal().unwrap();
    let payload = session.payload(&journal).unwrap().unwrap();
    journal["engine_cleanup"] = json!({"base": base, "staged": payload.original,
        "inventory": payload.files.inventory(&session.id).unwrap()});
    session.dir.write_journal(&journal).unwrap();
    let store = RecoveryStore::new(clips.path(), None, Default::default()).unwrap();
    let before = fs::read(&base).unwrap();
    assert!(session
        .finalize(
            &store,
            &ToolPaths::default(),
            None,
            &CancellationToken::new()
        )
        .is_err());
    assert!(stem.exists());
    assert_eq!(fs::read(base).unwrap(), before);
}

#[test]
fn spool_publishes_mp4_through_the_held_stage() {
    let _serial = crate::test_serial();
    let clips = tempfile::tempdir().unwrap();
    let (mut session, base, stem) = fixture(clips.path()).expect("fixture requires FFmpeg");
    let mp4 = base.with_extension("mp4");
    assert!(std::process::Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(&base)
        .args(["-c", "copy"])
        .arg(&mp4)
        .status()
        .unwrap()
        .success());
    let bytes = fs::read(&mp4).unwrap();
    session.transition(State::Stopping, Some(&mp4)).unwrap();
    let store = RecoveryStore::new(clips.path(), None, Default::default()).unwrap();
    let tools = ToolPaths::default();
    let cancel = CancellationToken::new();
    assert_eq!(
        session.finalize(&store, &tools, None, &cancel).unwrap(),
        mp4
    );
    assert!(!stem.exists());
    let file = File::open(&mp4).unwrap();
    let output = stems::probe_held(&tools, &mp4, &file, &cancel).unwrap();
    assert_eq!(output.streams.len(), 2);
    let versions = store.list().unwrap();
    let (backup, _) = store.preview_source(&versions[0].version_id).unwrap();
    assert_eq!(fs::read(backup).unwrap(), bytes);
}

/// Simulates a crash inside the final cleanup: the journal (with `state`) was moved into a cleanup quarantine
/// (or already unlinked, `state = None`) and the session directory was not removed yet.
fn interrupted_final_cleanup(state: Option<&str>) -> (tempfile::TempDir, PathBuf) {
    let clips = tempfile::tempdir().unwrap();
    let session = open_session(clips.path()).unwrap();
    let dir = session.env_value().to_owned();
    let mut journal: Value = serde_json::from_slice(&fs::read(dir.join(JOURNAL)).unwrap()).unwrap();
    drop(session);
    match state {
        Some(state) => {
            journal["state"] = json!(state);
            fs::write(dir.join(JOURNAL), journal.to_string()).unwrap();
            let quarantine = dir.join(".shadowless-quarantine-test");
            std::os::unix::fs::DirBuilderExt::mode(&mut fs::DirBuilder::new(), 0o700).create(&quarantine).unwrap();
            fs::rename(dir.join(JOURNAL), quarantine.join("entry")).unwrap();
        }
        None => fs::remove_file(dir.join(JOURNAL)).unwrap(),
    }
    (clips, dir)
}

#[test]
fn interrupted_final_cleanup_is_finished_so_the_backup_unpins() {
    let _serial = crate::test_serial();
    for state in [Some("done"), None] {
        let (clips, dir) = interrupted_final_cleanup(state);
        assert!(scan(clips.path()).unwrap().is_empty(), "{state:?}");
        assert!(!dir.exists(), "{state:?}: session directory must be gone so the Recovery Store unpins the backup");
    }
}

#[test]
fn quarantined_journal_that_is_not_done_is_retained() {
    let _serial = crate::test_serial();
    let (clips, dir) = interrupted_final_cleanup(Some("capturing"));
    let rows = scan(clips.path()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].class, Class::UnrecoverableKeep);
    assert!(dir.join(".shadowless-quarantine-test/entry").is_file());
}

/// Engine with `shadowless_audio_commit_cleanup|1` after a crash past its terminal success: the journal is
/// retired and the manifest carries the publication receipt. `ino_offset` forges a foreign receipt.
fn receipt_fixture(session: &SpoolSession, base: &Path, stem: &Path, keep_journal: Option<&str>, ino_offset: u64) -> Vec<u8> {
    let bytes = committed_fixture(session, base, stem, keep_journal.unwrap_or("committed"));
    if keep_journal.is_none() {
        fs::remove_file(stem.with_file_name(COMMIT)).unwrap();
    }
    let published = fs::metadata(base).unwrap();
    let path = stem.with_file_name(manifest::NAME);
    let mut manifest: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    manifest["published_dev"] = published.dev().into();
    manifest["published_ino"] = (published.ino() + ino_offset).into();
    fs::write(path, manifest.to_string()).unwrap();
    bytes
}

#[test]
fn interrupted_receipt_only_session_is_cleaned_not_remuxed() {
    let _serial = crate::test_serial();
    let clips = tempfile::tempdir().unwrap();
    let (session, base, stem) = fixture(clips.path()).expect("fixture requires FFmpeg");
    let published = receipt_fixture(&session, &base, &stem, None, 0);
    let path = session.env_value().to_path_buf();
    let id = session.id.clone();
    drop(session);
    assert_eq!(scan(clips.path()).unwrap()[0].class, Class::Recoverable);
    let store = RecoveryStore::new(clips.path(), None, Default::default()).unwrap();
    assert_eq!(recover(clips.path(), &id, &store, &ToolPaths::default(), &CancellationToken::new()).unwrap(), base);
    assert!(!path.exists());
    // The stems were already in the base: recovery must not add them again.
    assert_eq!(fs::read(base).unwrap(), published);
}

#[test]
fn foreign_or_malformed_receipt_retains_every_input() {
    let _serial = crate::test_serial();
    for malformed in [false, true] {
        let clips = tempfile::tempdir().unwrap();
        let (session, base, stem) = fixture(clips.path()).expect("fixture requires FFmpeg");
        let published = receipt_fixture(&session, &base, &stem, None, 7);
        if malformed {
            let path = stem.with_file_name(manifest::NAME);
            let mut manifest: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            manifest["published_ino"] = Value::Null;
            manifest["published_dev"] = json!(fs::metadata(&base).unwrap().dev());
            fs::write(path, manifest.to_string()).unwrap();
        }
        let id = session.id.clone();
        drop(session);
        let class = scan(clips.path()).unwrap().first().map(|orphan| orphan.class);
        assert_ne!(class, Some(Class::Recoverable), "malformed={malformed}");
        let store = RecoveryStore::new(clips.path(), None, Default::default()).unwrap();
        assert!(recover(clips.path(), &id, &store, &ToolPaths::default(), &CancellationToken::new()).is_err());
        assert!(stem.exists() && stem.with_file_name(manifest::NAME).exists(), "malformed={malformed}");
        assert_eq!(fs::read(base).unwrap(), published);
    }
}

#[test]
fn matching_receipt_takes_precedence_over_an_unfinished_journal() {
    let _serial = crate::test_serial();
    // The engine writes the receipt only after replacement; a matching one proves publication even when
    // the kill landed before the journal advanced past `staged`.
    let clips = tempfile::tempdir().unwrap();
    let (mut session, base, stem) = fixture(clips.path()).expect("fixture requires FFmpeg");
    receipt_fixture(&session, &base, &stem, Some("staged"), 0);
    session.verify_engine_recording(&base, 2, None, &ToolPaths::default()).unwrap();
    // Without a receipt the same staged journal is not publication evidence.
    let clips = tempfile::tempdir().unwrap();
    let (mut session, base, stem) = fixture(clips.path()).expect("fixture requires FFmpeg");
    committed_fixture(&session, &base, &stem, "staged");
    assert!(session.verify_engine_recording(&base, 2, None, &ToolPaths::default()).is_err());
    assert!(stem.exists());
}

#[test]
fn scan_racing_session_creation_never_removes_a_new_session() {
    let _serial = crate::test_serial();
    let clips = tempfile::tempdir().unwrap();
    // A crashed creation leaves only an ignored staging directory.
    drop(open_session(clips.path()).unwrap());
    for entry in fs::read_dir(clips.path().join(ROOT)).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            fs::remove_file(path.join(JOURNAL)).unwrap();
            fs::remove_dir(path).unwrap();
        }
    }
    let staging = clips.path().join(ROOT).join(format!(".creating-{}", "a".repeat(32)));
    std::os::unix::fs::DirBuilderExt::mode(&mut fs::DirBuilder::new(), 0o700).create(&staging).unwrap();
    assert!(scan(clips.path()).unwrap().is_empty());
    assert!(staging.is_dir());
    // Deterministic race: a full scan runs inside the creation window.
    let root = clips.path().to_owned();
    DURING_SESSION_CREATE.with(|hook| *hook.borrow_mut() = Some(Box::new(move || { scan(&root).unwrap(); })));
    let session = open_session(clips.path()).expect("a concurrent scan must not remove a session being created");
    assert!(session.env_value().join(JOURNAL).is_file());
    assert!(valid_session_id(session.env_value().file_name().unwrap().to_str().unwrap()));
    assert!(DURING_SESSION_CREATE.with(|hook| hook.borrow().is_none()), "hook ran");
}

#[test]
fn nested_quarantines_from_a_second_crash_are_finished() {
    let _serial = crate::test_serial();
    let private = |path: &Path| std::os::unix::fs::DirBuilderExt::mode(&mut fs::DirBuilder::new(), 0o700).create(path).unwrap();
    for done in [true, false] {
        let (clips, dir) = interrupted_final_cleanup(Some(if done { "done" } else { "capturing" }));
        // Crash inside `quarantine_remove` of the entry: it sits one level deeper in a nested quarantine.
        let outer = dir.join(".shadowless-quarantine-test");
        let nested = outer.join(".shadowless-quarantine-inner");
        private(&nested);
        fs::rename(outer.join("entry"), nested.join("entry")).unwrap();
        // Crash while removing an emptied quarantine: it became the `entry` of another one.
        let wrapper = dir.join(".shadowless-quarantine-wrap");
        private(&wrapper);
        private(&dir.join(".shadowless-quarantine-empty"));
        fs::rename(dir.join(".shadowless-quarantine-empty"), wrapper.join("entry")).unwrap();
        let rows = scan(clips.path()).unwrap();
        if done {
            assert!(rows.is_empty() && !dir.exists());
        } else {
            assert_eq!(rows[0].class, Class::UnrecoverableKeep);
            assert!(nested.join("entry").is_file());
        }
    }
}

#[test]
fn entries_changed_after_cleanup_validation_are_never_removed() {
    let _serial = crate::test_serial();
    // Same inode, new content: the validated journal is rewritten in place.
    {
        let (clips, dir) = interrupted_final_cleanup(Some("done"));
        let entry = dir.join(".shadowless-quarantine-test/entry");
        let target = entry.clone();
        AFTER_CLEANUP_VALIDATION.with(|hook| *hook.borrow_mut() = Some(Box::new(move || {
            std::thread::sleep(std::time::Duration::from_millis(5));
            fs::OpenOptions::new().write(true).truncate(true).open(&target).unwrap()
                .write_all(br#"{"version":1,"state":"capturing"}"#).unwrap();
        })));
        let _ = scan(clips.path());
        assert_eq!(fs::read(&entry).unwrap(), br#"{"version":1,"state":"capturing"}"#, "in-place rewrite");
    }
    for swap in [true, false] {
        let (clips, dir) = interrupted_final_cleanup(Some("done"));
        let entry = dir.join(".shadowless-quarantine-test/entry");
        let planted = dir.join(".shadowless-quarantine-test").join(if swap { "entry" } else { "late" });
        let target = planted.clone();
        AFTER_CLEANUP_VALIDATION.with(|hook| *hook.borrow_mut() = Some(Box::new(move || {
            // Replace the validated journal (new inode) or add an entry that was never validated.
            let replacement = target.with_file_name("replacement");
            fs::write(&replacement, br#"{"version":1,"state":"capturing"}"#).unwrap();
            fs::rename(&replacement, &target).unwrap();
        })));
        let _ = scan(clips.path());
        assert!(AFTER_CLEANUP_VALIDATION.with(|hook| hook.borrow().is_none()), "hook ran");
        assert_eq!(fs::read(&planted).unwrap(), br#"{"version":1,"state":"capturing"}"#, "swap={swap}");
        if !swap {
            assert!(entry.exists() || dir.exists());
        }
    }
}

/// Physical-test failure 2026-12-10: the clips folder reached through a symlinked ancestor (the test bundle's
/// `runs/current`, or a symlinked ~/Videos) failed every spool open with ENOTDIR, so dynamic audio could not start.
#[test]
fn a_clips_folder_under_a_symlinked_ancestor_opens_and_is_known_by_one_name() {
    let _serial = crate::test_serial();
    let base = tempfile::tempdir().unwrap();
    let real = base.path().join("runs/20261210-140443");
    fs::create_dir_all(real.join("clips")).unwrap();
    std::os::unix::fs::symlink("20261210-140443", base.path().join("runs/current")).unwrap();
    let via_link = base.path().join("runs/current/clips");
    let canonical = fs::canonicalize(real.join("clips")).unwrap();

    let session = open_session(&via_link).expect("the configured path works through its symlinked ancestor");
    assert!(session.env_value().starts_with(&canonical), "the engine gets the real path: {:?}", session.env_value());
    assert!(canonical.join(ROOT).is_dir());
    let id = session.env_value().file_name().unwrap().to_str().unwrap().to_owned();
    drop(session);
    // Scans, the roots journal and lookup agree on one folder, whichever name the configuration uses.
    assert_eq!(scan(&via_link).unwrap().len(), scan(&canonical).unwrap().len());
    let other = base.path().join("other");
    fs::create_dir(&other).unwrap();
    remember_root(&via_link, &canonical).unwrap();
    remember_root(&via_link, &other).unwrap();
    let previous = previous_roots(&via_link).unwrap();
    assert_eq!(previous, vec![fs::canonicalize(&other).unwrap()], "the folder itself is never recorded twice");
    let roots = vec![resolve_root(&via_link), resolve_root(&canonical)];
    assert_eq!(roots[0], roots[1]);
    assert_eq!(locate(&[roots[0].clone()], &id).unwrap(), canonical);

    // Still refused: the clips folder itself as a symlink (as --clips-dir validation does), and any symlink
    // from the clips folder down.
    let link_leaf = base.path().join("leaf-link");
    std::os::unix::fs::symlink(&canonical, &link_leaf).unwrap();
    assert!(open_session(&link_leaf).is_err());
    let inner = tempfile::tempdir().unwrap();
    fs::create_dir(inner.path().join("clips")).unwrap();
    std::os::unix::fs::symlink(&other, inner.path().join("clips").join(ROOT)).unwrap();
    assert!(open_session(&inner.path().join("clips")).is_err());
}
