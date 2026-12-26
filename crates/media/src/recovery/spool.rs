//! Linux spool publication uses the same Recovery Store index and retention
//! policy, with a private stage and an atomic exchange that retains both names.
use super::*;
use std::ffi::{CStr, CString, OsStr};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};

const QUARANTINE_PREFIX: &str = ".shadowless-quarantine-";

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpoolProof {
    transaction: String,
    version: String,
    original: platform::Stamp,
    staged: platform::Stamp,
    backup: platform::Stamp,
    inventory: serde_json::Value,
}

impl SpoolProof {
    pub fn output_stamp(&self) -> serde_json::Value {
        spool_stamp(&self.staged)
    }

    pub fn original_stamp(&self) -> serde_json::Value {
        spool_stamp(&self.original)
    }

    pub(super) fn cleanup_pending(&self, clips: &Path) -> bool {
        let Some(session) = self.inventory["session"].as_str().filter(|id| {
            id.len() == 32
                && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        }) else {
            return false;
        };
        // Core removes this directory after cleanup. Keep the backup when
        // the path cannot be inspected, including after a restart.
        !matches!(
            open_parent(&clips.join(".shadowless-spool").join(session)),
            Err(error) if error.kind() == ErrorKind::NotFound
        )
    }
}

fn spool_stamp(stamp: &platform::Stamp) -> serde_json::Value {
    let nanoseconds = match stamp.modified.duration_since(UNIX_EPOCH) {
        Ok(elapsed) => elapsed.as_nanos() as i128,
        Err(before_epoch) => -(before_epoch.duration().as_nanos() as i128),
    };
    serde_json::json!([
        stamp.identity.0,
        stamp.identity.1,
        stamp.size,
        nanoseconds.div_euclid(1_000_000_000) as i64,
        nanoseconds.rem_euclid(1_000_000_000) as u32
    ])
}

pub(crate) fn fd_path(file: &File, for_child: bool) -> PathBuf {
    let process = if for_child {
        std::process::id().to_string()
    } else {
        "self".into()
    };
    PathBuf::from(format!("/proc/{process}/fd/{}", file.as_raw_fd()))
}

pub(crate) fn open_regular(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(invalid("Expected a regular recovery file"));
    }
    Ok(file)
}

fn held_stamp(file: &File) -> io::Result<platform::Stamp> {
    platform::stamp(Path::new(""), &file.metadata()?)
}

fn change_time(file: &File) -> io::Result<(i64, i64)> {
    let metadata = file.metadata()?;
    Ok((metadata.ctime(), metadata.ctime_nsec()))
}

fn open_parent(path: &Path) -> io::Result<File> {
    let mut parent = platform::open_store(Path::new("/"))?;
    for component in path.components() {
        match component {
            Component::RootDir => {}
            Component::Normal(name) => {
                let name = relative_name(name)?;
                // SAFETY: the parent descriptor and NUL-terminated name are live.
                let fd = unsafe {
                    libc::openat(
                        parent.as_raw_fd(),
                        name.as_ptr(),
                        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                    )
                };
                if fd < 0 {
                    return Err(io::Error::last_os_error());
                }
                // SAFETY: openat returned a new owned descriptor.
                parent = unsafe { File::from_raw_fd(fd) };
            }
            _ => return Err(invalid("Invalid recovery parent")),
        }
    }
    Ok(parent)
}

fn relative_name(name: &OsStr) -> io::Result<CString> {
    if !matches!(Path::new(name).components().next(), Some(Component::Normal(part)) if part == name)
    {
        return Err(invalid("Invalid relative recovery name"));
    }
    CString::new(name.as_encoded_bytes()).map_err(io::Error::other)
}

/// Move a name into a fresh private directory, then identify the moved object
/// before unlinking it. A failed check restores the name if it is still free.
pub fn quarantine_remove(parent: &File, name: &OsStr, held: &File) -> io::Result<()> {
    let metadata = held.metadata()?;
    let expected = platform::stamp(Path::new(""), &metadata)?;
    quarantine_remove_verified(parent, name, held, |moved| {
        metadata.is_dir()
            || platform::stamp(Path::new(""), moved).is_ok_and(|stamp| stamp == expected)
    })
}

/// Verify a previously captured snapshot against the object after quarantine.
pub fn quarantine_remove_verified(
    parent: &File,
    name: &OsStr,
    held: &File,
    verify: impl FnOnce(&Metadata) -> bool,
) -> io::Result<()> {
    let name = relative_name(name)?;
    let expected = held.metadata()?;
    let directory = tempfile::Builder::new()
        .prefix(QUARANTINE_PREFIX)
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(fd_path(parent, false))?
        .keep();
    let quarantine = platform::open_store(&directory)?;
    quarantine_identity(&quarantine, parent)?;
    let quarantine_name = relative_name(directory.file_name().unwrap())?;
    let to = fd_path(&quarantine, false).join("entry");
    let result = (|| {
        move_entry(parent, &name, &quarantine, c"entry")?;
        let removed = (|| {
            let moved = fs::symlink_metadata(&to)?;
            if (moved.dev(), moved.ino()) != (expected.dev(), expected.ino())
                || moved.file_type() != expected.file_type()
                || !verify(&moved)
            {
                return Err(invalid("Quarantine found a replaced or changed entry"));
            }
            unlink_at(&quarantine, c"entry", moved.is_dir())
        })();
        if removed.is_err() {
            let _ = move_entry(&quarantine, c"entry", parent, &name);
        }
        quarantine.sync_all()?;
        removed
    })();
    // rmdir never removes an entry left here because restoring its name failed.
    if fs::symlink_metadata(&directory).is_ok_and(|meta| {
        quarantine
            .metadata()
            .is_ok_and(|held| (meta.dev(), meta.ino()) == (held.dev(), held.ino()))
    }) {
        let _ = unlink_at(parent, &quarantine_name, true);
    }
    parent.sync_all()?;
    result
}

fn move_entry(from: &File, source: &CStr, to: &File, destination: &CStr) -> io::Result<()> {
    // SAFETY: the two directory descriptors and NUL-terminated names are live.
    let result = unsafe {
        libc::renameat2(
            from.as_raw_fd(),
            source.as_ptr(),
            to.as_raw_fd(),
            destination.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn unlink_at(directory: &File, name: &CStr, is_dir: bool) -> io::Result<()> {
    let flags = if is_dir { libc::AT_REMOVEDIR } else { 0 };
    // SAFETY: the directory descriptor and NUL-terminated leaf name are live.
    if unsafe { libc::unlinkat(directory.as_raw_fd(), name.as_ptr(), flags) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn quarantine_identity(dir: &File, parent: &File) -> io::Result<platform::FileIdentity> {
    let metadata = dir.metadata()?;
    // SAFETY: geteuid has no arguments or memory requirements.
    if metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o7777 != 0o700
        || metadata.dev() != parent.metadata()?.dev()
    {
        return Err(invalid(
            "Quarantine is not an owner-private directory on the same volume",
        ));
    }
    Ok((metadata.dev(), metadata.ino()))
}

fn work_name(id: &str) -> String {
    format!(".shadowless-recovery-{id}.work")
}

impl RecoveryStore {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn publish_spool(
        &self,
        target: &Path,
        parent: &File,
        original: &File,
        estimate: u64,
        inventory: serde_json::Value,
        cancel: &CancellationToken,
        stage_media: impl FnOnce(&File) -> Result<(), MediaError>,
        receipt: impl FnOnce(&SpoolProof) -> Result<(), MediaError>,
    ) -> Result<PathBuf, MediaError> {
        let target = self.clip_path_lexical(target)?;
        let parent_id = platform::handle_identity(parent)?;
        let target_name = fd_path(parent, false).join(target.file_name().unwrap());
        let original_stamp = held_stamp(original)?;
        if file_stamp(&target_name)?.as_ref() != Some(&original_stamp)
            || platform::handle_identity(&open_parent(target.parent().unwrap())?)? != parent_id
        {
            return Err(invalid("Recording changed before recovery staging").into());
        }
        let parent_path = fd_path(parent, false);
        let probe = if directory(&self.dir)? {
            &self.dir
        } else {
            self.dir.parent().unwrap()
        };
        let cross_device = !platform::same_filesystem(&parent_path, probe)?;
        let metadata = original.metadata()?;
        self.preflight(
            &parent_path,
            probe,
            estimate,
            cross_device,
            Some(&metadata),
            index_bytes(probe, &self.dir)?,
        )?;
        let mut store = self.lock(true)?.expect("created recovery store");
        store.check_target(&target)?;
        let cross_device = !platform::same_filesystem(&parent_path, &store.dir)?;
        #[cfg(test)]
        let cross_device = cross_device || FORCE_CROSS_DEVICE.get();
        store.check_space(&parent_path, estimate, cross_device, Some(&metadata))?;
        store.sweep(false)?;
        let backup = self.version_for(&target, metadata.len(), "replace")?;
        if backup.session_id.is_some() {
            self.session.activate(&store.dir, store.identity)?;
        }
        let id = new_id();
        let work_path = parent_path.join(work_name(&id));
        fs::DirBuilder::new().mode(0o700).create(&work_path)?;
        let work = platform::open_store(&work_path)?;
        let stage_path = fd_path(&work, false).join("stage");
        let stage = open_new(&stage_path)?;
        work.sync_all()?;
        parent.sync_all()?;
        let mut pending = Pending {
            id,
            target: target.clone(),
            backup: Some(backup),
            consume: None,
            cross_device,
            original: Some(original_stamp.clone()),
            staged: Some(held_stamp(&stage)?),
            parent_id: Some(parent_id),
            retained_copy: None,
            atomic_replace: true,
            spool_work: Some(platform::handle_identity(&work)?),
            quarantine: None,
            backup_copy: None,
        };
        store.index.pending = Some(pending.clone());
        store.save()?;
        let result = (|| {
            stage_media(&stage)?;
            cancel.check()?;
            stage.set_permissions(metadata.permissions())?;
            stage.sync_all()?;
            let staged = held_stamp(&stage)?;
            if file_stamp(&stage_path)?.as_ref() != Some(&staged)
                || staged.identity != pending.staged.as_ref().unwrap().identity
                || held_stamp(original)? != original_stamp
            {
                return Err(invalid("Recovery media changed during remux").into());
            }
            let backup = pending.backup.as_ref().unwrap();
            let data = store.data_path(&backup.entry.version_id)?;
            let retained = if cross_device {
                None
            } else {
                match platform::link_handle(original, &data) {
                    Ok(()) => {
                        original.sync_all()?;
                        Some(original.try_clone()?)
                    }
                    Err(error) if hard_link_unavailable(&error) => None,
                    Err(error) => return Err(error.into()),
                }
            };
            let retained = match retained {
                Some(file) => file,
                None => {
                    self.check_space(&store.dir, original_stamp.size)?;
                    let file = open_new(&data)?;
                    #[cfg(test)]
                    if STOP_AFTER_BACKUP_CREATE.replace(false) {
                        std::panic::panic_any(tests::SimulatedCrash);
                    }
                    // Persist ownership while the copy is empty. Its stamp
                    // will change until copy_handle completes.
                    pending.backup_copy = Some(platform::handle_identity(&file)?);
                    store.save_spool_journal(&pending)?;
                    copy_handle(original, &file, cancel)?;
                    file
                }
            };
            let backup_stamp = held_stamp(&retained)?;
            if backup_stamp.size != original_stamp.size
                || held_stamp(original)? != original_stamp
                || file_stamp(&data)?.as_ref() != Some(&backup_stamp)
            {
                return Err(invalid(
                    "Original or backup changed while preserving its recovery version",
                )
                .into());
            }
            store.directory.sync_all()?;
            let proof = SpoolProof {
                transaction: pending.id.clone(),
                version: backup.entry.version_id.clone(),
                original: original_stamp.clone(),
                staged: staged.clone(),
                backup: backup_stamp.clone(),
                inventory,
            };
            pending.backup.as_mut().unwrap().spool = Some(proof.clone());
            pending.staged = Some(staged.clone());
            pending.retained_copy = Some(backup_stamp);
            store.save_spool_journal(&pending)?;
            receipt(&proof)?;
            cancel.check()?;
            if !pending.parent_available()?
                || file_stamp(&target_name)?.as_ref() != Some(&original_stamp)
                || file_stamp(&stage_path)?.as_ref() != Some(&staged)
            {
                return Err(
                    invalid("Recording or stage changed before recovery publication").into(),
                );
            }
            exchange(&stage_path, &target_name)?;
            // Exchange preserves any late replacement at the old name. If the
            // identities disagree keep both objects and the journal for review.
            if file_stamp(&stage_path)?.as_ref() != Some(&original_stamp)
                || file_stamp(&target_name)?.as_ref() != Some(&staged)
            {
                return Err(invalid(
                    "Recording changed during recovery publication; both entries were retained",
                )
                .into());
            }
            store.finish_spool(&mut pending, parent, &stage)?;
            Ok(target)
        })();
        if result.is_err() && pending.parent_available().unwrap_or(false) {
            let _ = store.reconcile_spool(&mut pending);
        }
        result
    }

    /// Verify the receipt against the committed index entry and retained
    /// original. Hold the store lock through the caller's cleanup.
    pub fn with_verified_spool<T>(
        &self,
        target: &Path,
        parent: &File,
        file: &File,
        proof: &SpoolProof,
        inventory: &serde_json::Value,
        cleanup: impl FnOnce() -> Result<T, MediaError>,
    ) -> Result<T, MediaError> {
        let target = self.clip_path_lexical(target)?;
        let store = self.existing()?;
        let named = fd_path(parent, false).join(target.file_name().unwrap());
        let version = store.version(&proof.version)?;
        let data = open_regular(&store.data_path(&proof.version)?)?;
        if version.entry.original_path != target
            || version.spool.as_ref() != Some(proof)
            || platform::handle_identity(&open_parent(target.parent().unwrap())?)?
                != platform::handle_identity(parent)?
            || file_stamp(&named)?.as_ref() != Some(&proof.staged)
            || proof.inventory != *inventory
            || held_stamp(file)? != proof.staged
            || held_stamp(&data)? != proof.backup
            || version.spool_committed != Some([change_time(file)?, change_time(&data)?])
        {
            return Err(invalid("Spool receipt has no matching committed recovery version").into());
        }
        cleanup()
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
enum CleanupEntry {
    Stage,
    Work,
    Backup,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Quarantine {
    entry: CleanupEntry,
    directory: String,
    directory_id: platform::FileIdentity,
    identity: platform::FileIdentity,
    // Directories are removed nonrecursively and their timestamps can change
    // as children are removed. Regular files must match their captured stamp.
    stamp: Option<platform::Stamp>,
}

pub(super) fn transaction_conflict(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::InvalidData
            | ErrorKind::NotFound
            | ErrorKind::NotADirectory
            | ErrorKind::DirectoryNotEmpty
            | ErrorKind::PermissionDenied
            | ErrorKind::Unsupported
    ) || matches!(
        error.raw_os_error(),
        Some(libc::ELOOP | libc::EINVAL | libc::ENOSYS)
    )
}

impl LockedStore<'_> {
    fn save_spool_journal(&mut self, pending: &Pending) -> io::Result<()> {
        let journal = self
            .index
            .pending
            .iter_mut()
            .chain(&mut self.index.deferred)
            .find(|journal| journal.id == pending.id)
            .ok_or_else(|| invalid("Missing spool recovery journal"))?;
        *journal = pending.clone();
        self.save()
    }

    fn open_spool_work(&self, pending: &Pending, parent: &File) -> io::Result<Option<File>> {
        match platform::open_store(&fd_path(parent, false).join(work_name(&pending.id))) {
            Ok(work) if Some(platform::handle_identity(&work)?) == pending.spool_work => {
                Ok(Some(work))
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Ok(_) => Err(invalid("Recovery staging directory changed")),
            Err(error) => Err(error),
        }
    }

    fn start_quarantine(
        &mut self,
        pending: &mut Pending,
        parent: &File,
        source: &File,
        entry: CleanupEntry,
        identity: platform::FileIdentity,
        stamp: Option<platform::Stamp>,
    ) -> io::Result<()> {
        // Stage and work quarantines are siblings of the work directory, so
        // even an empty directory created just before journaling can't block
        // nonrecursive removal of the work directory on retry.
        let destination = match entry {
            CleanupEntry::Stage | CleanupEntry::Work => parent,
            CleanupEntry::Backup => &self.directory,
        };
        let path = tempfile::Builder::new()
            .prefix(QUARANTINE_PREFIX)
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(fd_path(destination, false))?
            .keep();
        let dir = platform::open_store(&path)?;
        let record = Quarantine {
            entry,
            directory: path.file_name().unwrap().to_str().unwrap().into(),
            directory_id: quarantine_identity(&dir, destination)?,
            identity,
            stamp,
        };
        destination.sync_all()?;
        pending.quarantine = Some(record);
        self.save_spool_journal(pending)?;

        let name = Self::cleanup_name(pending, entry)?;
        move_entry(source, &name, &dir, c"entry")?;
        #[cfg(test)]
        if STOP_AFTER_QUARANTINE_MOVE.replace(false) {
            std::panic::panic_any(tests::SimulatedCrash);
        }
        self.resume_quarantine(pending, parent)
    }

    fn cleanup_name(pending: &Pending, entry: CleanupEntry) -> io::Result<CString> {
        match entry {
            CleanupEntry::Stage => Ok(c"stage".to_owned()),
            CleanupEntry::Work => relative_name(OsStr::new(&work_name(&pending.id))),
            CleanupEntry::Backup => {
                let backup = pending
                    .backup
                    .as_ref()
                    .ok_or_else(|| invalid("Missing spool backup"))?;
                relative_name(OsStr::new(&format!("{}.clip", backup.entry.version_id)))
            }
        }
    }

    fn resume_quarantine(&mut self, pending: &mut Pending, parent: &File) -> io::Result<()> {
        let Some(record) = pending.quarantine.as_ref() else {
            return Ok(());
        };
        let destination = match record.entry {
            CleanupEntry::Stage | CleanupEntry::Work => parent,
            CleanupEntry::Backup => &self.directory,
        };
        let directory_name = relative_name(OsStr::new(&record.directory))?;
        if !record.directory.starts_with(QUARANTINE_PREFIX) {
            return Err(invalid("Invalid spool quarantine name"));
        }
        let path = fd_path(destination, false).join(&record.directory);
        match platform::open_store(&path) {
            Ok(dir) => {
                if quarantine_identity(&dir, destination)? != record.directory_id {
                    return Err(invalid("Spool quarantine directory changed"));
                }
                let work = if matches!(record.entry, CleanupEntry::Stage) {
                    Some(
                        self.open_spool_work(pending, parent)?
                            .ok_or_else(|| invalid("Missing quarantine source directory"))?,
                    )
                } else {
                    None
                };
                let source = work.as_ref().unwrap_or(destination);
                let name = Self::cleanup_name(pending, record.entry)?;
                let entry_path = fd_path(&dir, false).join("entry");
                match fs::symlink_metadata(entry_path) {
                    Ok(moved) => {
                        let verified = (moved.dev(), moved.ino()) == record.identity
                            && match &record.stamp {
                                Some(stamp) => {
                                    moved.is_file()
                                        && platform::stamp(Path::new(""), &moved)? == *stamp
                                }
                                None => {
                                    matches!(record.entry, CleanupEntry::Work) && moved.is_dir()
                                }
                            };
                        if !verified {
                            let _ = move_entry(&dir, c"entry", source, &name);
                            return Err(invalid(
                                "Spool quarantine found a replaced or changed entry",
                            ));
                        }
                        if let Err(error) = unlink_at(&dir, c"entry", moved.is_dir()) {
                            let _ = move_entry(&dir, c"entry", source, &name);
                            return Err(error);
                        }
                    }
                    Err(error) if error.kind() == ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
                dir.sync_all()?;
                source.sync_all()?;
                if platform::handle_identity(&platform::open_store(&path)?)? != record.directory_id
                {
                    return Err(invalid("Spool quarantine directory changed"));
                }
                unlink_at(destination, &directory_name, true)?;
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        destination.sync_all()?;
        pending.quarantine = None;
        self.save_spool_journal(pending)
    }

    pub(super) fn reconcile_spool(&mut self, pending: &mut Pending) -> io::Result<()> {
        let parent = open_parent(pending.target.parent().unwrap())?;
        if Some(platform::handle_identity(&parent)?) != pending.parent_id {
            return Err(invalid("Recording folder changed during spool recovery"));
        }
        let target_path = fd_path(&parent, false).join(pending.target.file_name().unwrap());
        let output = open_regular(&target_path)?;
        let target = Some(held_stamp(&output)?);
        let prepared = pending
            .backup
            .as_ref()
            .and_then(|backup| backup.spool.as_ref())
            .is_some();
        let published = prepared && target == pending.staged;
        if published {
            return self.finish_spool(pending, &parent, &output);
        }
        if target != pending.original || file_stamp(&target_path)? != target {
            return Err(invalid(
                "Recovery target changed; retained all transaction data",
            ));
        }
        self.resume_quarantine(pending, &parent)?;
        let work = self.open_spool_work(pending, &parent)?;

        if let Some(work) = &work {
            let pending_stage_identity = pending.staged.as_ref().map(|stamp| stamp.identity);
            self.clean_work(pending, &parent, work, |stamp| {
                pending_stage_identity == Some(stamp.identity)
            })?;
        }
        if let Some(backup) = &pending.backup {
            let data = self.data_path(&backup.entry.version_id)?;
            match open_regular(&data) {
                Ok(file) => {
                    let stamp = held_stamp(&file)?;
                    if Some(&stamp) == pending.retained_copy.as_ref()
                        || Some(&stamp) == pending.original.as_ref()
                        || (pending.retained_copy.is_none()
                            && Some(stamp.identity) == pending.backup_copy)
                        // Crash between creating the copy and journaling its identity: the name is reserved by this
                        // journal in the private store and the identity is journaled before any byte is written, so an
                        // unidentified copy is necessarily empty and holds nothing to preserve.
                        || (pending.retained_copy.is_none()
                            && pending.backup_copy.is_none()
                            && stamp.size == 0)
                    {
                        let source = self.directory.try_clone()?;
                        self.start_quarantine(
                            pending,
                            &parent,
                            &source,
                            CleanupEntry::Backup,
                            stamp.identity,
                            Some(stamp),
                        )?;
                    } else {
                        return Err(invalid("Spool backup identity could not be verified"));
                    }
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        self.clear_journal(pending);
        self.save()
    }

    fn clean_work(
        &mut self,
        pending: &mut Pending,
        parent: &File,
        work: &File,
        verify_stage: impl FnOnce(&platform::Stamp) -> bool,
    ) -> io::Result<()> {
        match open_regular(&fd_path(work, false).join("stage")) {
            Ok(file) => {
                let stamp = held_stamp(&file)?;
                if !verify_stage(&stamp) {
                    return Err(invalid("Recovery stage changed"));
                }
                self.start_quarantine(
                    pending,
                    parent,
                    work,
                    CleanupEntry::Stage,
                    stamp.identity,
                    Some(stamp),
                )?;
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        if fs::read_dir(fd_path(work, false))?
            .next()
            .transpose()?
            .is_some()
        {
            return Err(invalid(
                "Recovery staging directory contains unexpected data",
            ));
        }
        self.start_quarantine(
            pending,
            parent,
            parent,
            CleanupEntry::Work,
            platform::handle_identity(work)?,
            None,
        )
    }

    fn finish_spool(
        &mut self,
        pending: &mut Pending,
        parent: &File,
        output: &File,
    ) -> io::Result<()> {
        let backup = pending
            .backup
            .as_ref()
            .ok_or_else(|| invalid("Missing spool recovery version"))?;
        let proof = backup
            .spool
            .as_ref()
            .ok_or_else(|| invalid("Missing spool transaction proof"))?;
        let data = open_regular(&self.data_path(&backup.entry.version_id)?)?;
        let target = fd_path(parent, false).join(pending.target.file_name().unwrap());
        if held_stamp(&output)? != proof.staged
            || file_stamp(&target)?.as_ref() != Some(&proof.staged)
            || held_stamp(&data)? != proof.backup
            || proof.transaction != pending.id
            || proof.version != backup.entry.version_id
            || Some(&proof.staged) != pending.staged.as_ref()
            || Some(&proof.original) != pending.original.as_ref()
        {
            return Err(invalid(
                "Recovery backup does not match its spool transaction",
            ));
        }
        parent.sync_all()?;
        self.directory.sync_all()?;
        let mut backup = backup.clone();
        let original = proof.original.clone();
        if pending
            .quarantine
            .as_ref()
            .is_some_and(|quarantine| matches!(quarantine.entry, CleanupEntry::Backup))
        {
            return Err(invalid("Published spool has a backup rollback journal"));
        }
        self.resume_quarantine(pending, parent)?;
        if let Some(work) = self.open_spool_work(pending, parent)? {
            work.sync_all()?;
            self.clean_work(pending, parent, &work, |stamp| *stamp == original)?;
        }
        // An exchange and unlink change inode ctime. Record it only after
        // removing the displaced name, when both published files are settled.
        backup.spool_committed = Some([change_time(output)?, change_time(&data)?]);
        // Commit the new version and retire its journal in the same index
        // write. Keep the in-memory journal intact if the write fails.
        let deferred_position = self
            .index
            .deferred
            .iter()
            .position(|entry| entry.id == pending.id);
        let previous = if let Some(position) = deferred_position {
            self.index.deferred.remove(position)
        } else if self
            .index
            .pending
            .as_ref()
            .is_some_and(|entry| entry.id == pending.id)
        {
            self.index.pending.take().unwrap()
        } else {
            return Err(invalid("Missing spool recovery journal"));
        };
        self.index.entries.push(backup);
        if let Err(error) = self.save() {
            self.index.entries.pop();
            if let Some(position) = deferred_position {
                self.index.deferred.insert(position, previous);
            } else {
                self.index.pending = Some(previous);
            }
            return Err(error);
        }
        self.config.changed.store(true, Ordering::Relaxed);
        Ok(())
    }
}

fn exchange(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(test)]
    let forced = EXCHANGE_ERROR
        .replace(None)
        .map(|code| Err(io::Error::from_raw_os_error(code)));
    #[cfg(not(test))]
    let forced: Option<io::Result<()>> = None;
    forced
        .unwrap_or_else(|| platform::exchange(from, to))
        .map_err(|error| match error.raw_os_error() {
            Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP) => io::Error::new(
                ErrorKind::Unsupported,
                "This drive does not support safe recovery replacement",
            ),
            _ => error,
        })
}

#[cfg(test)]
mod tests;

#[cfg(test)]
thread_local! {
    pub(super) static FAIL_SPOOL_INDEX_SAVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static STOP_AFTER_QUARANTINE_MOVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FORCE_CROSS_DEVICE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static CANCEL_AFTER_COPY_WRITE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static STOP_AFTER_BACKUP_CREATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static EXCHANGE_ERROR: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
}

fn copy_handle(
    source: &File,
    mut output: &File,
    cancel: &CancellationToken,
) -> Result<(), MediaError> {
    use std::io::Write;
    use std::os::unix::fs::FileExt;
    let mut buffer = vec![0; 1024 * 1024];
    let mut offset = 0;
    loop {
        cancel.check()?;
        let read = source.read_at(&mut buffer, offset)?;
        if read == 0 {
            break;
        }
        output.write_all(&buffer[..read])?;
        #[cfg(test)]
        if CANCEL_AFTER_COPY_WRITE.replace(false) {
            cancel.cancel();
        }
        offset += read as u64;
    }
    output.set_permissions(source.metadata()?.permissions())?;
    output.sync_all()?;
    Ok(())
}
