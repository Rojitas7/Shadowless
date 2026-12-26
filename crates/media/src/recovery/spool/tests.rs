use super::*;
use std::io::Write;

fn fixture() -> (tempfile::TempDir, PathBuf, RecoveryStore) {
    let clips = tempfile::tempdir().unwrap();
    let target = clips.path().join("recording.mkv");
    fs::write(&target, b"original").unwrap();
    let store = RecoveryStore::new(clips.path(), None, Retention::Manual).unwrap();
    (clips, target, store)
}

fn publish(
    store: &RecoveryStore,
    target: &Path,
    cancel: &CancellationToken,
    receipt: impl FnOnce(&SpoolProof) -> Result<(), MediaError>,
) -> Result<PathBuf, MediaError> {
    let parent = open_parent(target.parent().unwrap()).unwrap();
    let original = open_regular(target).unwrap();
    store.publish_spool(
        target,
        &parent,
        &original,
        64,
        serde_json::Value::Null,
        cancel,
        |mut stage| Ok(stage.write_all(b"published")?),
        receipt,
    )
}

fn restart(clips: &Path) -> RecoveryStore {
    RecoveryStore::new(clips, None, Retention::Manual).unwrap()
}

#[test]
fn spool_index_save_failure_reconciles_without_duplicate_version() {
    let (clips, target, store) = fixture();
    let result = publish(&store, &target, &Default::default(), |_| {
        FAIL_SPOOL_INDEX_SAVE.set(true);
        Ok(())
    });
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("Injected spool index save failure"));
    assert_eq!(fs::read(target).unwrap(), b"published");
    let reopened = restart(clips.path());
    let entries = reopened.list().unwrap();
    assert_eq!(entries.len(), 1);
    let (backup, _) = reopened.preview_source(&entries[0].version_id).unwrap();
    assert_eq!(fs::read(backup).unwrap(), b"original");
}

#[test]
fn resumes_after_stage_quarantine_rename() {
    let (clips, target, store) = fixture();
    STOP_AFTER_QUARANTINE_MOVE.set(true);
    let interrupted = std::panic::catch_unwind(|| {
        publish(&store, &target, &Default::default(), |_| Ok(())).unwrap();
    });
    assert!(interrupted
        .unwrap_err()
        .downcast_ref::<SimulatedCrash>()
        .is_some());
    assert_eq!(fs::read(&target).unwrap(), b"published");
    let index: Index =
        serde_json::from_reader(File::open(store.dir.join(INDEX_NAME)).unwrap()).unwrap();
    let pending = index.pending.unwrap();
    let work = clips.path().join(work_name(&pending.id));
    let quarantine = clips.path().join(pending.quarantine.unwrap().directory);
    assert_eq!(fs::read(quarantine.join("entry")).unwrap(), b"original");
    assert!(!work.join("stage").exists());

    let reopened = restart(clips.path());
    assert_eq!(reopened.list().unwrap().len(), 1);
    assert_eq!(reopened.list().unwrap().len(), 1);
    assert!(!work.exists());
    assert!(!quarantine.exists());
    assert_eq!(fs::read(&target).unwrap(), b"published");
}

#[derive(Debug)]
pub(super) struct SimulatedCrash;

#[test]
fn conflicting_spool_target_keeps_unrelated_history_and_restore_available() {
    for replace_target in [false, true] {
        let (clips, target, store) = fixture();
        let unrelated = clips.path().join("other.mp4");
        fs::write(&unrelated, b"before").unwrap();
        let edit = store.begin_replace(&unrelated, 64).unwrap();
        fs::write(edit.path(), b"after").unwrap();
        edit.publish(&Default::default()).unwrap();
        let id = store.list().unwrap().remove(0).version_id;

        let moved = clips.path().join("moved.mkv");
        let mut proof = None;
        let result = publish(&store, &target, &Default::default(), |received| {
            proof = Some(received.clone());
            fs::rename(&target, &moved)?;
            if replace_target {
                fs::write(&target, b"external")?;
            }
            Ok(())
        });
        assert!(result.is_err());
        let proof = proof.unwrap();
        let work = clips.path().join(work_name(&proof.transaction));
        let data = store.dir.join(format!("{}.clip", proof.version));

        let reopened = restart(clips.path());
        assert_eq!(reopened.list().unwrap()[0].version_id, id);
        reopened.restore(&id, None, &Default::default()).unwrap();
        assert_eq!(fs::read(&unrelated).unwrap(), b"before");
        assert_eq!(fs::read(&moved).unwrap(), b"original");
        assert_eq!(fs::read(work.join("stage")).unwrap(), b"published");
        assert_eq!(fs::read(data).unwrap(), b"original");
        if replace_target {
            assert_eq!(fs::read(&target).unwrap(), b"external");
        } else {
            assert!(!target.exists());
        }
        let locked = reopened.existing().unwrap();
        let index = &locked.index;
        assert!(index.pending.is_none());
        assert_eq!(index.deferred[0].id, proof.transaction);
    }
}

#[test]
fn cross_device_copy_cancellation_removes_only_the_partial_backup() {
    let (clips, target, store) = fixture();
    let bytes = vec![42; 2 * 1024 * 1024];
    fs::write(&target, &bytes).unwrap();
    let unrelated = clips.path().join("unrelated.mp4");
    fs::write(&unrelated, b"unrelated").unwrap();
    let edit = store.begin_replace(&unrelated, 64).unwrap();
    fs::write(edit.path(), b"edited").unwrap();
    edit.publish(&Default::default()).unwrap();

    FORCE_CROSS_DEVICE.set(true);
    CANCEL_AFTER_COPY_WRITE.set(true);
    let result = publish(&store, &target, &Default::default(), |_| unreachable!());
    FORCE_CROSS_DEVICE.set(false);
    assert!(matches!(result, Err(MediaError::Cancelled)));
    assert!(!CANCEL_AFTER_COPY_WRITE.get());
    assert_eq!(fs::read(&target).unwrap(), bytes);

    let reopened = restart(clips.path());
    let entries = reopened.list().unwrap();
    assert_eq!(entries.len(), 1);
    let expected = format!("{}.clip", entries[0].version_id);
    let copies: Vec<_> = fs::read_dir(&store.dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| Path::new(name).extension() == Some(OsStr::new("clip")))
        .collect();
    assert_eq!(copies, [expected.as_str()]);
    assert_eq!(fs::read(store.dir.join(expected)).unwrap(), b"unrelated");
}

#[test]
fn invalid_exchange_is_classified_as_unsupported() {
    let (clips, target, store) = fixture();
    EXCHANGE_ERROR.set(Some(libc::EINVAL));
    let result = publish(&store, &target, &Default::default(), |_| Ok(()));
    let Err(MediaError::Io(error)) = result else {
        panic!("{result:?}")
    };
    assert_eq!(error.kind(), ErrorKind::Unsupported);
    assert_eq!(
        error.to_string(),
        "This drive does not support safe recovery replacement"
    );
    assert_eq!(fs::read(target).unwrap(), b"original");
    assert!(restart(clips.path()).list().unwrap().is_empty());
}

#[test]
fn crash_before_journaling_a_cross_device_backup_leaves_the_clip_retryable() {
    // The backup file exists but its identity was never journaled. It is empty by construction (identity is
    // journaled before any byte is copied), so recovery may remove it and the clip must stay usable.
    let (clips, target, store) = fixture();
    FORCE_CROSS_DEVICE.set(true);
    STOP_AFTER_BACKUP_CREATE.set(true);
    let interrupted = std::panic::catch_unwind(|| {
        publish(&store, &target, &Default::default(), |_| Ok(())).unwrap();
    });
    assert!(interrupted.unwrap_err().downcast_ref::<SimulatedCrash>().is_some());
    assert_eq!(fs::read(&target).unwrap(), b"original");

    let reopened = restart(clips.path());
    assert!(reopened.list().unwrap().is_empty());
    let leftovers: Vec<_> = fs::read_dir(&store.dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| Path::new(name).extension() == Some(OsStr::new("clip")))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    let retry = publish(&reopened, &target, &Default::default(), |_| Ok(()));
    FORCE_CROSS_DEVICE.set(false);
    retry.unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"published");
    assert_eq!(restart(clips.path()).list().unwrap().len(), 1);
}
