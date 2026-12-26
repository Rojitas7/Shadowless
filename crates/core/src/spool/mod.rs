//! Core-owned durable spool for the Linux GSR engine.
#![cfg(target_os = "linux")]

mod disk;
mod manifest;
#[cfg(test)]
mod tests;

use contracts::CaptureMode;
use disk::{invalid, leaf, lock, new_id, stamp, Dir};
pub(crate) use disk::resolve_root;
use manifest::optional;
pub(crate) use manifest::EngineManifest;
use serde_json::{json, Value};
use shadowless_media::{
    recovery::{quarantine_remove, quarantine_remove_verified, RecoveryStore, SpoolProof},
    stems, AudioLayout, CancellationToken, MediaError, StreamKind, ToolPaths,
};
use std::ffi::OsStr;
#[cfg(test)]
use std::fs;
use std::fs::File;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

const ROOT: &str = ".shadowless-spool";
const JOURNAL: &str = "session.json";
const COMMIT: &str = "commit.json";

#[cfg(test)]
thread_local! {
    static STOP_AFTER_ENGINE_COMMIT_REMOVAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
thread_local! {
    /// Runs inside the session-creation window (after mkdir, before lock and journal).
    pub(super) static DURING_SESSION_CREATE: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
    /// Runs between validating an interrupted cleanup tree and removing it.
    pub(super) static AFTER_CLEANUP_VALIDATION: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Launching,
    Capturing,
    Stopping,
    Finalizing,
    Done,
    Failed,
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            Self::Launching => "launching",
            Self::Capturing => "capturing",
            Self::Stopping => "stopping",
            Self::Finalizing => "finalizing",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    NothingToRecover,
    Recoverable,
    UnrecoverableKeep,
}

impl Class {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::NothingToRecover => "nothing-to-recover",
            Self::Recoverable => "recoverable",
            Self::UnrecoverableKeep => "unrecoverable-keep",
        }
    }
}

#[derive(Debug)]
pub(crate) struct Orphan {
    pub id: String,
    pub class: Class,
    pub detail: Option<String>,
}

/// Hold this lease until the engine has stopped writing (including any detached
/// finalizer). The managed engine's parent-death contract protects the same
/// boundary after a Core crash.
pub(crate) struct SpoolSession {
    clips: Dir,
    root: Dir,
    dir: Dir,
    id: String,
}

impl Drop for SpoolSession {
    fn drop(&mut self) {
        // A concurrent fork may briefly inherit this open file description.
        let _ = self.dir.fd.unlock();
    }
}

pub(crate) fn open_session(clips_root: &Path) -> io::Result<SpoolSession> {
    let (clips, root) = open_root(clips_root, true)?;
    let session_id = new_id()?;
    // Create, lock and journal under a staging name scans ignore, then publish the id by rename. A scan can
    // therefore never see (and remove) an empty session directory that is still being created.
    let staging = format!(".creating-{session_id}");
    root.create(OsStr::new(&staging))?;
    #[cfg(test)]
    if let Some(hook) = DURING_SESSION_CREATE.with(|hook| hook.borrow_mut().take()) {
        hook();
    }
    let mut session = SpoolSession::open_named(clips, root, &session_id, OsStr::new(&staging))?;
    session.dir.write_journal(&json!({
        "version": 1, "id": session_id, "state": State::Launching.as_str(),
        "engine_pin": null, "mode": null, "base": null,
    }))?;
    std::fs::rename(session.root.io_path().join(&staging), session.root.io_path().join(&session_id))?;
    session.root.fd.sync_all()?;
    session.dir.path = session.root.path.join(&session_id);
    Ok(session)
}

fn open_root(path: &Path, create: bool) -> io::Result<(Dir, Dir)> {
    let clips = Dir::open(path)?;
    let root_name = OsStr::new(ROOT);
    if create {
        match clips.create(root_name) {
            Ok(()) => clips.fd.sync_all()?,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    let root = clips.child(root_name)?;
    root.private(clips.fd.metadata()?.dev())?;
    Ok((clips, root))
}

const ROOT_JOURNAL: &str = "roots.json";

fn read_roots(dir: &Dir) -> io::Result<serde_json::Map<String, Value>> {
    match dir.read_json(ROOT_JOURNAL) {
        Ok(value) if value["version"] == 1 => value["roots"]
            .as_object()
            .cloned()
            .ok_or_else(|| invalid("Invalid spool roots journal")),
        Ok(_) => Err(invalid("Unsupported spool roots journal")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Default::default()),
        Err(error) => Err(error),
    }
}

/// The default clips root stays fixed when the output setting changes.
pub(crate) fn remember_root(anchor: &Path, output: &Path) -> io::Result<()> {
    if resolve_root(anchor) == resolve_root(output) {
        return Ok(());
    }
    let output = Dir::open(output)?;
    let path = output
        .path
        .to_str()
        .ok_or_else(|| invalid("Invalid output root path"))?;
    let (_, root) = open_root(anchor, true)?;
    let identity = dir_identity(&output)?;
    // Readers see a complete snapshot because write_json replaces it atomically.
    // An unchanged root needs neither a journal lock nor a durable write.
    if read_roots(&root)?.get(path) == Some(&identity) {
        return Ok(());
    }
    let _guard = RootJournalLock::new(&root)?;
    let mut roots = read_roots(&root)?;
    if roots.get(path) != Some(&identity) {
        roots.insert(path.to_owned(), identity);
        root.write_json(ROOT_JOURNAL, &json!({"version": 1, "roots": roots}))?;
    }
    Ok(())
}

struct RootJournalLock<'a>(&'a File);

impl<'a> RootJournalLock<'a> {
    fn new(root: &'a Dir) -> io::Result<Self> {
        root.fd.lock()?;
        Ok(Self(&root.fd))
    }
}

impl Drop for RootJournalLock<'_> {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub(crate) fn previous_roots(anchor: &Path) -> io::Result<Vec<PathBuf>> {
    let (_, dir) = match open_root(anchor, false) {
        Ok(dirs) => dirs,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    Ok(read_roots(&dir)?
        .into_iter()
        .filter_map(|(path, identity)| {
            let path = PathBuf::from(path);
            let root = Dir::open(&path).ok()?;
            (root.path == path && dir_identity(&root).ok()? == identity).then_some(path)
        })
        .collect())
}

pub(crate) fn locate(roots: &[PathBuf], id: &str) -> io::Result<PathBuf> {
    if !valid_session_id(id) {
        return Err(invalid("Invalid spool session ID"));
    }
    let mut found = None;
    let mut failure = None;
    for path in roots {
        let result = open_root(path, false).and_then(|(_, root)| root.child(OsStr::new(id)));
        match result {
            Ok(_) if found.is_some() => {
                return Err(invalid("Spool session ID is ambiguous across output roots"))
            }
            Ok(_) => found = Some(path.clone()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            // A broken former root cannot hold the 128-bit random ID of a session found elsewhere; keep looking.
            Err(error) => { failure.get_or_insert(error); }
        }
    }
    match (found, failure) {
        (Some(path), _) => Ok(path),
        (None, Some(error)) => Err(error),
        (None, None) => Err(io::Error::new(io::ErrorKind::NotFound, "Spool session was not found")),
    }
}

pub(crate) fn valid_session_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

impl SpoolSession {
    fn open(clips: Dir, root: Dir, id: &str) -> io::Result<Self> {
        Self::open_named(clips, root, id, OsStr::new(id))
    }

    fn open_named(clips: Dir, root: Dir, id: &str, name: &OsStr) -> io::Result<Self> {
        if !valid_session_id(id) {
            return Err(invalid("Invalid spool session ID"));
        }
        let dir = root.child(name)?;
        dir.private(root.fd.metadata()?.dev())?;
        lock(&dir)?;
        Ok(Self {
            clips,
            root,
            dir,
            id: id.into(),
        })
    }

    /// Set SHADOWLESS_AUDIO_SPOOL_DIR to this absolute path for the engine.
    pub(crate) fn env_value(&self) -> &Path {
        &self.dir.path
    }

    pub(crate) fn clips_root(&self) -> &Path {
        &self.clips.path
    }

    pub(crate) fn set_context(&mut self, engine_pin: &str, mode: CaptureMode) -> io::Result<()> {
        let mut journal = self.journal()?;
        if journal["state"] != State::Launching.as_str() || engine_pin.is_empty() {
            return Err(invalid(
                "Set the spool engine context before capture starts",
            ));
        }
        journal["engine_pin"] = json!(engine_pin);
        journal["mode"] = json!(match mode {
            CaptureMode::Replay => "replay",
            CaptureMode::Recording => "recording",
            CaptureMode::RecordingWithReplay => "recording-with-replay",
        });
        self.dir.write_journal(&journal)
    }

    /// Save the known base as early as possible. A later transition with
    /// no path preserves it.
    pub(crate) fn transition(&mut self, state: State, base: Option<&Path>) -> io::Result<()> {
        let mut journal = self.journal()?;
        if state == State::Done
            || journal["state"] == State::Done.as_str()
            || !journal["publish"].is_null()
        {
            return Err(invalid("A verified publication owns the spool state"));
        }
        let mut changed = journal["state"] != state.as_str();
        if let Some(base) = base {
            self.base_parent(base)?;
            let base = serde_json::to_value(base)?;
            changed |= journal["base"] != base;
            journal["base"] = base;
        }
        if !changed {
            return Ok(());
        }
        journal["state"] = json!(state.as_str());
        self.dir.write_journal(&journal)
    }

    pub(crate) fn manifests(&self) -> io::Result<Vec<EngineManifest>> {
        self.dir
            .names()?
            .iter()
            .filter_map(|name| manifest::engine_name(name))
            .map(|name| manifest::read(&self.engine(name)?))
            .collect()
    }

    /// Verify the engine's already published output without writing to it.
    pub(crate) fn verify_engine_recording(
        &mut self,
        base: &Path,
        streams: u32,
        inventory: Option<&contracts::TerminalInventory>,
        tools: &ToolPaths,
    ) -> Result<(), MediaError> {
        let mut journal = self.journal()?;
        let mut candidate = None;
        for name in self.dir.names()? {
            let Some(name) = manifest::engine_name(&name) else {
                continue;
            };
            let engine = self.engine(name)?;
            let manifest = ManifestFile::open(&engine)?;
            if manifest.parsed.base.as_deref() == Some(base) {
                let files = EngineFiles::from_manifest(engine, manifest, false)?;
                if candidate.replace(files).is_some() {
                    return Err(invalid("No unique final manifest for the recording").into());
                }
            }
        }
        let files =
            candidate.ok_or_else(|| invalid("No unique final manifest for the recording"))?;
        self.verify_and_clean_engine(
            base,
            Some(streams),
            inventory,
            files,
            &mut journal,
            tools,
            &CancellationToken::new(),
        )
    }

    fn verify_and_clean_engine(
        &self,
        base: &Path,
        streams: Option<u32>,
        inventory: Option<&contracts::TerminalInventory>,
        files: EngineFiles,
        journal: &mut Value,
        tools: &ToolPaths,
        cancel: &CancellationToken,
    ) -> Result<(), MediaError> {
        if !journal["base"].is_null() && journal["base"].as_str() != base.to_str() {
            return Err(invalid("Session and manifest disagree on the recording").into());
        }
        let (parent, name) = self.base_parent(base)?;
        let recording = parent.file(name)?;
        let metadata = recording.metadata()?;
        let identity = stamp(&metadata);
        let change = change_time(&metadata);
        // Publication evidence is mandatory: a durable journal (v1 engines, or interrupted
        // cleanup) or the manifest receipt left once the engine retired its journal.
        files.verify_publication(base, &parent, &recording)?;
        if streams.is_none()
            && !journal["engine_cleanup"].is_null()
            && (journal["engine_cleanup"]["staged"] != identity
                || journal["engine_cleanup"]["change"] != change)
        {
            return Err(invalid("Engine output changed before resuming cleanup").into());
        }
        let rows = files.rows()?;
        let probe = stems::probe_held(tools, base, &recording, cancel)?;
        let count = probe.streams.len();
        let base_count = count
            .checked_sub(rows.len())
            .ok_or(MediaError::InvalidExport)?;
        if streams.is_some_and(|streams| count != streams as usize)
            || probe.duration.is_zero()
            || probe.video().is_none()
            || (streams.is_none() && rows.is_empty())
            || !rows
                .iter()
                .zip(&probe.streams[base_count..])
                .enumerate()
                .all(|(offset, (stem, stream))| {
                    stem.stream_index == Some((base_count + offset) as u32)
                        && stem.stream_index == Some(stream.index)
                        && stream.kind == StreamKind::Audio
                        && stream.title() == Some(stem.name.as_str())
                })
        {
            return Err(MediaError::InvalidExport);
        }
        if let Some(inventory) = inventory {
            verify_inventory(inventory, &probe, rows, &files)?;
        }
        recording.sync_all()?;
        parent.fd.sync_all()?;
        let after = recording.metadata()?;
        if parent.stamp(name)? != identity
            || stamp(&after) != identity
            || change_time(&after) != change
        {
            return Err(invalid("Recording changed during verification").into());
        }
        // While stems remain, a retry must recheck the commit and manifest.
        journal["engine_cleanup"] = json!({"base": base, "staged": identity, "change": change, "inventory": files.inventory(&self.id)?});
        self.dir.write_journal(journal)?;
        files.cleanup_stems(&self.dir)?;

        // The last phase can remove only metadata. Persist it before
        // deleting the commit so a retry can verify the remainder.
        journal["engine_cleanup"]["phase"] = json!("metadata");
        self.dir.write_journal(journal)?;
        self.engine_metadata_phase(journal, true)?;
        if streams.is_some() {
            if journal["mode"] != "recording" && journal["base"].as_str() == base.to_str() {
                journal["base"] = Value::Null;
            }
            journal["engine_cleanup"] = Value::Null;
            self.dir.write_journal(journal)?;
        }
        Ok(())
    }

    fn engine_metadata_phase(&self, journal: &Value, clean: bool) -> io::Result<Option<PathBuf>> {
        let retry = &journal["engine_cleanup"];
        if retry["phase"] != "metadata" {
            return Ok(None);
        }
        let inventory = &retry["inventory"];
        let engine_name = inventory["engine"]
            .as_str()
            .and_then(|name| manifest::engine_name(OsStr::new(name)))
            .ok_or_else(|| invalid("Invalid engine cleanup inventory"))?;
        let sources = &inventory["sources"];
        if inventory["session"] != self.id || !valid_stamp(&sources[manifest::NAME]) {
            return Err(invalid("Invalid engine cleanup inventory"));
        }
        let base = retry["base"]
            .as_str()
            .map(PathBuf::from)
            .ok_or_else(|| invalid("Missing engine cleanup base"))?;
        let (parent, name) = self.base_parent(&base)?;
        let metadata = parent.file(name)?.metadata()?;
        if retry["staged"] != stamp(&metadata) || retry["change"] != change_time(&metadata) {
            return Err(invalid("Engine output changed before resuming cleanup"));
        }
        let engine = match self.engine(engine_name) {
            Ok(engine) => engine,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Some(base)),
            Err(error) => return Err(error),
        };
        if inventory["directory"] != dir_identity(&engine)? {
            return Err(invalid("Engine cleanup directory changed"));
        }
        let mut held = Vec::new();
        for name in engine.names()? {
            let name = name
                .to_str()
                .filter(|name| matches!(*name, COMMIT | manifest::NAME))
                .ok_or_else(|| invalid("Final engine cleanup found unexpected data"))?;
            let file = engine.file(OsStr::new(name))?;
            let identity = stamp(&file.metadata()?);
            if sources[name] != identity {
                return Err(invalid("Final engine cleanup metadata changed"));
            }
            held.push((name.to_owned(), file, identity));
        }
        if clean {
            held.sort_by_key(|(name, _, _)| name != COMMIT);
            for (name, file, identity) in held {
                quarantine_remove_verified(&engine.fd, OsStr::new(&name), &file, |moved| {
                    stamp(moved) == identity
                })?;
                #[cfg(test)]
                if name == COMMIT && STOP_AFTER_ENGINE_COMMIT_REMOVAL.replace(false) {
                    std::panic::panic_any(tests::EngineCleanupCrash);
                }
            }
            quarantine_remove(&self.dir.fd, OsStr::new(engine_name), &engine.fd)?;
        }
        Ok(Some(base))
    }

    fn engine_cleanup_candidate(&self, journal: &Value) -> io::Result<Option<EngineFiles>> {
        let retry = &journal["engine_cleanup"];
        let mut names = self.dir.names()?;
        names.retain(|name| name != JOURNAL);
        let [name] = names.as_slice() else {
            return if retry.is_null() {
                Ok(None)
            } else {
                Err(invalid("Ambiguous engine cleanup journal"))
            };
        };
        let Some(name) = manifest::engine_name(name) else {
            return Ok(None);
        };
        let dir = self.engine(name)?;
        // Without a journal, only a manifest publication receipt (engines with
        // `shadowless_audio_commit_cleanup|1`) proves the stems are already in the base.
        if !dir.names()?.iter().any(|name| name == COMMIT)
            && !ManifestFile::open(&dir).is_ok_and(|manifest| manifest.parsed.published.is_some())
        {
            return if retry.is_null() {
                Ok(None)
            } else {
                Err(invalid("Engine cleanup requires a durable commit"))
            };
        }
        let files = EngineFiles::open(dir, !retry.is_null())?;
        if !retry.is_null() {
            let inventory = files.inventory(&self.id)?;
            let recorded = &retry["inventory"];
            let sources = inventory["sources"].as_object().unwrap();
            let base = files
                .manifest
                .base
                .as_deref()
                .ok_or_else(|| invalid("Missing engine cleanup base"))?;
            if retry["base"].as_str() != base.to_str()
                || !valid_stamp(&retry["staged"])
                || inventory["session"] != recorded["session"]
                || inventory["engine"] != recorded["engine"]
                || inventory["directory"] != recorded["directory"]
                || sources
                    .iter()
                    .any(|(name, stamp)| recorded["sources"][name] != *stamp)
            {
                return Err(invalid("Engine cleanup inventory changed"));
            }
        }
        Ok(Some(files))
    }

    pub(crate) fn finish_engine_stop(&self, verified_recording: bool) -> io::Result<()> {
        let mut journal = self.journal()?;
        if self.dir.names()?.iter().any(|name| name != JOURNAL)
            || (!verified_recording
                && (journal["mode"] == "recording" || !journal["base"].is_null()))
        {
            return Err(invalid(
                "Missing verified audio finalization for this recording",
            ));
        }
        journal["state"] = json!(State::Done.as_str());
        self.dir.write_journal(&journal)?;
        self.cleanup_session()
    }

    fn journal(&self) -> io::Result<Value> {
        let value = self.dir.read_json(JOURNAL)?;
        if value["version"] != 1
            || value["id"] != self.id
            || ![
                "launching",
                "capturing",
                "stopping",
                "finalizing",
                "done",
                "failed",
            ]
            .contains(&value["state"].as_str().unwrap_or_default())
        {
            return Err(invalid("Invalid spool session journal"));
        }
        Ok(value)
    }

    fn engine(&self, name: &str) -> io::Result<Dir> {
        let dir = self.dir.child(OsStr::new(name))?;
        dir.private(self.dir.fd.metadata()?.dev())?;
        Ok(dir)
    }

    fn base_parent<'a>(&self, path: &'a Path) -> io::Result<(Dir, &'a OsStr)> {
        // The engine reports the path as configured, which may reach the clips root through a symlinked ancestor.
        // Only the prefix naming the clips root itself is resolved; everything below it is walked with O_NOFOLLOW.
        let relative = path
            .strip_prefix(&self.clips.path)
            .ok()
            .or_else(|| {
                path.ancestors()
                    .find(|ancestor| resolve_root(ancestor) == self.clips.path)
                    .and_then(|root| path.strip_prefix(root).ok())
            })
            .ok_or_else(|| invalid("Recording must be inside the clips root"))?;
        let mut parts = relative.components().peekable();
        let mut parent = Dir {
            path: self.clips.path.clone(),
            fd: self.clips.fd.try_clone()?,
        };
        while let Some(Component::Normal(part)) = parts.next() {
            if part.as_encoded_bytes().starts_with(b".") {
                return Err(invalid("Recording cannot use a hidden path"));
            }
            if parts.peek().is_none() {
                if !matches!(
                    path.extension()
                        .and_then(OsStr::to_str)
                        .map(str::to_ascii_lowercase)
                        .as_deref(),
                    Some("mp4" | "mkv" | "mov" | "webm")
                ) {
                    return Err(invalid("Unsupported recording container"));
                }
                return Ok((parent, part));
            }
            parent = parent.child(part)?;
        }
        Err(invalid("Invalid recording path"))
    }

    fn base_stamp(&self, path: &Path) -> io::Result<Value> {
        let (parent, name) = self.base_parent(path)?;
        parent.stamp(name)
    }

    fn payload(&self, journal: &Value) -> io::Result<Option<Payload>> {
        let children = self.dir.names()?;
        let engines: Vec<_> = children
            .iter()
            .filter_map(|name| manifest::engine_name(name))
            .collect();
        let [engine_name] = engines.as_slice() else {
            if engines.is_empty() && children.iter().all(|name| name == JOURNAL) {
                return Ok(None);
            }
            return Err(invalid(
                "Spool has unexpected files or multiple engine directories",
            ));
        };
        let files = EngineFiles::open(self.engine(engine_name)?, false)?;
        if files.commit.is_some() {
            return Err(invalid("Engine commit needs verification before remux"));
        }
        let rows = files.rows()?;
        if rows.is_empty() {
            return Ok(None);
        }
        let recorded = optional(journal, "base", Value::as_str)?.map(PathBuf::from);
        let base = match (&files.manifest.base, recorded) {
            (Some(base), Some(recorded)) if *base != recorded => {
                return Err(invalid("Session and manifest disagree on the recording"))
            }
            (Some(base), _) => base.clone(),
            (None, Some(base)) => base,
            _ => return Err(invalid("Recording path is missing")),
        };
        let (parent, name) = self.base_parent(&base)?;
        let recording = parent.file(name)?;
        let original = stamp(&recording.metadata()?);
        if original[2] == 0 {
            return Err(invalid("Recording is empty"));
        }
        if files.manifest_value["base_dev"] != Value::Null
            || files.manifest_value["base_ino"] != Value::Null
        {
            if files.manifest_value["base_dev"] != original[0]
                || files.manifest_value["base_ino"] != original[1]
            {
                return Err(invalid("Recording inode differs from the manifest"));
            }
        }
        let origin_us = files
            .manifest
            .origin_us
            .or_else(|| (journal["mode"] == "recording").then_some(0))
            .ok_or_else(|| invalid("Recording origin is missing"))?;
        let expected_base_streams = rows.first().and_then(|row| row.stream_index);
        let stems = rows
            .iter()
            .map(|row| {
                Ok((
                    stems::Stem {
                        index: row.index,
                        path: files.dir.path.join(&row.file),
                        title: row.name.clone(),
                        first_audio_frame_us: row.first_audio_frame_us,
                    },
                    files.files[&row.file].file.try_clone()?,
                ))
            })
            .collect::<io::Result<_>>()?;
        Ok(Some(Payload {
            base,
            parent,
            recording,
            original,
            origin_us,
            expected_base_streams,
            files,
            stems,
        }))
    }

    fn retry_payload(&self, journal: &Value) -> io::Result<Option<Payload>> {
        let payload = self.payload(journal)?;
        if let Some(receipt) = legacy_publish(journal) {
            let changed = || invalid("Legacy spool receipt cannot verify the original and sources");
            let payload = payload.as_ref().ok_or_else(changed)?;
            let inventory = payload.files.inventory(&self.id)?;
            if journal["state"] == State::Done.as_str()
                || journal["base"].as_str() != payload.base.to_str()
                || !valid_stamp(&receipt["staged"])
                || receipt["staged"] == receipt["original"]
                || receipt["original"] != payload.original
                || receipt["engine"] != inventory["engine"]
                || receipt["sources"] != inventory["sources"]
            {
                return Err(changed());
            }
        }
        Ok(payload)
    }

    /// Finalize a stopped session. The layout hook takes the complete post-remux
    /// layout when supplied by Core audio routing.
    pub(crate) fn finalize(
        &mut self,
        store: &RecoveryStore,
        tools: &ToolPaths,
        layout: Option<&AudioLayout>,
        cancel: &CancellationToken,
    ) -> Result<PathBuf, MediaError> {
        let mut journal = self.journal()?;
        let result = self.finalize_inner(&mut journal, store, tools, layout, cancel);
        if let Err(error) = &result {
            if journal["state"] != State::Done.as_str() {
                journal["state"] = json!(State::Failed.as_str());
                let invalid_media = matches!(
                    error,
                    MediaError::InvalidExport
                        | MediaError::InvalidSource(_)
                        | MediaError::NoVideo
                        | MediaError::MissingDuration
                ) || matches!(error, MediaError::ToolFailed { tool, .. } if tool == &tools.ffprobe);
                journal["media_failure"] = if invalid_media {
                    json!(error.to_string().chars().take(512).collect::<String>())
                } else {
                    Value::Null
                };
                if let Err(error) = self.dir.write_journal(&journal) {
                    shadowless_diagnostics::notice!("Shadowless: could not record spool failure: {error}");
                }
            }
        }
        result
    }

    fn finalize_inner(
        &self,
        journal: &mut Value,
        store: &RecoveryStore,
        tools: &ToolPaths,
        layout: Option<&AudioLayout>,
        cancel: &CancellationToken,
    ) -> Result<PathBuf, MediaError> {
        if cancel.is_cancelled() {
            return Err(MediaError::Cancelled);
        }
        if let Some(base) = self.engine_metadata_phase(journal, true)? {
            self.finish_engine_stop(true)?;
            return Ok(base);
        }
        if let Some(files) = self.engine_cleanup_candidate(journal)? {
            let base = files
                .manifest
                .base
                .clone()
                .ok_or_else(|| invalid("Missing engine commit base"))?;
            self.verify_and_clean_engine(&base, None, None, files, journal, tools, cancel)?;
            self.finish_engine_stop(true)?;
            return Ok(base);
        }
        let prior_receipt = Receipt::read(journal)?;
        // Opening the store repairs any interrupted replacement first.
        if !journal["publish"].is_null() {
            store.list()?;
        }
        if let Some(receipt) = &prior_receipt {
            let target = self.base_stamp(&receipt.base)?;
            if target == receipt.staged {
                return self.finish(journal, store, receipt);
            }
            if target != receipt.original || journal["state"] == State::Done.as_str() {
                return Err(invalid("Recording changed after the spool publish attempt").into());
            }
        }
        let payload = self
            .retry_payload(journal)?
            .ok_or_else(|| invalid("No audio stems to recover"))?;
        if let Some(receipt) = prior_receipt {
            if payload.original != receipt.original
                || payload.files.inventory(&self.id)? != receipt.inventory
            {
                return Err(invalid(
                    "Recording or sources changed after the spool publish attempt",
                )
                .into());
            }
        }
        journal["base"] = serde_json::to_value(&payload.base).map_err(io::Error::other)?;
        journal["state"] = json!(State::Finalizing.as_str());
        self.dir.write_journal(journal)?;
        self.publish_payload(journal, store, tools, layout, cancel, &payload, || {})?;
        let receipt = Receipt::read(journal)?.expect("publish wrote a receipt");
        self.finish(journal, store, &receipt)
    }

    fn publish_payload(
        &self,
        journal: &mut Value,
        store: &RecoveryStore,
        tools: &ToolPaths,
        layout: Option<&AudioLayout>,
        cancel: &CancellationToken,
        payload: &Payload,
        after_receipt: impl FnOnce(),
    ) -> Result<PathBuf, MediaError> {
        let inventory = payload.files.inventory(&self.id)?;
        stems::publish_held(
            store,
            tools,
            &payload.base,
            &payload.parent.fd,
            &payload.recording,
            &payload.stems,
            payload.origin_us,
            layout,
            payload.expected_base_streams,
            inventory.clone(),
            cancel,
            |proof| {
                payload.files.verify_names(&self.dir)?;
                if stamp(&payload.recording.metadata()?) != payload.original {
                    return Err(invalid("Recording changed during remux").into());
                }
                journal["publish"] = json!({
                    "original": payload.original, "staged": proof.output_stamp(),
                    "inventory": inventory, "proof": proof,
                });
                self.dir.write_journal(journal)?;
                after_receipt();
                Ok(())
            },
        )
    }

    fn finish(
        &self,
        journal: &mut Value,
        store: &RecoveryStore,
        receipt: &Receipt,
    ) -> Result<PathBuf, MediaError> {
        let (parent, name) = self.base_parent(&receipt.base)?;
        let file = parent.file(name)?;
        if stamp(&file.metadata()?) != receipt.staged {
            return Err(invalid("Could not verify the published recording").into());
        }
        let engine_name = receipt.inventory["engine"].as_str().unwrap();
        let engine = match self.engine(engine_name) {
            Ok(dir) => Some(dir),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        store.with_verified_spool(
            &receipt.base,
            &parent.fd,
            &file,
            &receipt.proof,
            &receipt.inventory,
            || {
                journal["state"] = json!(State::Done.as_str());
                self.dir.write_journal(journal)?;
                if let Some(engine) = engine {
                    let identity = dir_identity(&engine)?;
                    if identity != receipt.inventory["directory"] {
                        return Err(invalid("Recovery engine directory changed").into());
                    }
                    let mut held = Vec::new();
                    for name in engine.names()? {
                        let file = engine.file(&name)?;
                        let identity = stamp(&file.metadata()?);
                        if receipt.inventory["sources"].get(name.to_str().unwrap_or_default())
                            != Some(&identity)
                        {
                            return Err(
                                invalid("Spool cleanup found changed or unexpected data").into()
                            );
                        }
                        held.push((name, file, identity));
                    }
                    for (name, file, identity) in held {
                        quarantine_remove_verified(&engine.fd, &name, &file, |moved| {
                            stamp(moved) == identity
                        })?;
                    }
                    quarantine_remove(&self.dir.fd, OsStr::new(engine_name), &engine.fd)?;
                }
                self.cleanup_session()?;
                Ok(())
            },
        )?;
        Ok(receipt.base.clone())
    }

    /// Completes a final cleanup interrupted after the journal left the session directory (crash between moving
    /// `session.json` into its cleanup quarantine and removing the directory). Removes the directory only when it
    /// is empty or holds nothing but cleanup quarantines that are empty or contain this session's own `done`
    /// journal; anything else is kept for review. Until the directory is gone the Recovery Store keeps the
    /// spool backup pinned, so leaving it would pin that backup forever.
    /// Finish a final cleanup interrupted after the journal left the session. Only a non-empty tree of private
    /// quarantine directories whose sole files are this session's `done` journal qualifies. Nested quarantines
    /// (a crash inside `quarantine_remove`) are accepted, and removal is bottom-up so a later crash leaves the
    /// same shape again. An empty session directory also qualifies (journal already unlinked): sessions are
    /// created under a staging name and appear under their id only once locked and journaled (`open_session`).
    fn finish_interrupted_cleanup(&self) -> io::Result<bool> {
        let device = self.dir.fd.metadata()?.dev();
        let Some(tree) = self.cleanup_tree(&self.dir, device, 0)? else {
            return Ok(false);
        };
        #[cfg(test)]
        if let Some(hook) = AFTER_CLEANUP_VALIDATION.with(|hook| hook.borrow_mut().take()) {
            hook();
        }
        // Remove exactly the validated handles. `quarantine_remove` rejects any entry replaced since
        // validation, and a parent that gained an entry fails to empty, so nothing unvalidated is removed.
        remove_cleanup_tree(&self.dir, tree)?;
        quarantine_remove(&self.root.fd, OsStr::new(&self.id), &self.dir.fd)?;
        Ok(true)
    }

    /// The validated tree, or `None` when anything is not a cleanup remnant of this session.
    fn cleanup_tree(&self, dir: &Dir, device: u64, depth: usize) -> io::Result<Option<Vec<CleanupNode>>> {
        if depth > 8 {
            return Ok(None);
        }
        let mut nodes = Vec::new();
        for name in dir.names()? {
            let quarantine = name.to_str().is_some_and(|text| text.starts_with(".shadowless-quarantine-"));
            if !quarantine && (depth == 0 || name != "entry") {
                return Ok(None);
            }
            let kind = std::fs::symlink_metadata(dir.io_path().join(&name))?.file_type();
            if kind.is_dir() {
                let child = dir.child(&name)?;
                child.private(device)?;
                let Some(children) = self.cleanup_tree(&child, device, depth + 1)? else {
                    return Ok(None);
                };
                nodes.push(CleanupNode::Dir(name, child, children));
            } else if kind.is_file() && name == "entry" {
                let file = dir.file(&name)?;
                let validated = stamp(&file.metadata()?);
                let value = disk::read_json(&file)?;
                if value["version"] != 1 || value["id"] != self.id || value["state"] != State::Done.as_str()
                    || stamp(&file.metadata()?) != validated
                {
                    return Ok(None);
                }
                nodes.push(CleanupNode::File(name, file, validated));
            } else {
                return Ok(None);
            }
        }
        Ok(Some(nodes))
    }

    fn cleanup_session(&self) -> io::Result<()> {
        if self.dir.names()?.iter().any(|name| name != JOURNAL) {
            return Err(invalid("Spool session contains unexpected files"));
        }
        let journal = self.dir.file(OsStr::new(JOURNAL))?;
        let expected = stamp(&journal.metadata()?);
        let value = disk::read_json(&journal)?;
        if value["id"] != self.id || value["state"] != "done" || value["version"] != 1 {
            return Err(invalid("Spool journal changed before cleanup"));
        }
        quarantine_remove_verified(&self.dir.fd, OsStr::new(JOURNAL), &journal, |moved| {
            stamp(moved) == expected
        })?;
        quarantine_remove(&self.root.fd, OsStr::new(&self.id), &self.dir.fd)
    }
}

fn change_time(metadata: &std::fs::Metadata) -> Value {
    json!([metadata.ctime(), metadata.ctime_nsec()])
}

fn dir_identity(dir: &Dir) -> io::Result<Value> {
    let metadata = dir.fd.metadata()?;
    Ok(json!([metadata.dev(), metadata.ino()]))
}

struct HeldFile {
    file: File,
    stamp: Value,
}

/// H5: the engine's terminal inventory must describe the probed output exactly: stream count, one entry per
/// audio stream at its index, and every spooled stem at the stream the manifest assigned it. Packet
/// spans cannot exceed the file (plus one muxer frame of slack).
fn verify_inventory(
    inventory: &contracts::TerminalInventory,
    probe: &shadowless_media::ClipInfo,
    rows: &[manifest::ManifestStem],
    files: &EngineFiles,
) -> Result<(), MediaError> {
    let reject = || MediaError::from(invalid("Recording does not match the engine terminal inventory"));
    let count = probe.streams.len();
    let audio: Vec<u32> = probe.streams.iter().filter(|stream| stream.kind == StreamKind::Audio).map(|stream| stream.index).collect();
    let limit = probe.duration.as_micros().saturating_add(250_000);
    if inventory.streams as usize != count || inventory.stems.len() != audio.len() {
        return Err(reject());
    }
    for stem in &inventory.stems {
        if !audio.contains(&stem.index) || u128::from(stem.duration_us) > limit || stem.packets == 0 {
            return Err(reject());
        }
    }
    for row in rows {
        let expected = files.dir.path.join(&row.file);
        let reported = inventory.stems.iter().find(|stem| Some(stem.index) == row.stream_index).ok_or_else(reject)?;
        if reported.spool.as_deref() != Some(expected.as_path()) {
            return Err(reject());
        }
    }
    Ok(())
}

enum CleanupNode {
    /// The `done` journal and its stamp at validation (an in-place rewrite keeps the inode, not the stamp).
    File(std::ffi::OsString, File, Value),
    Dir(std::ffi::OsString, Dir, Vec<CleanupNode>),
}

fn remove_cleanup_tree(parent: &Dir, nodes: Vec<CleanupNode>) -> io::Result<()> {
    for node in nodes {
        match node {
            CleanupNode::File(name, file, validated) => {
                quarantine_remove_verified(&parent.fd, &name, &file, |moved| stamp(moved) == validated)?
            }
            CleanupNode::Dir(name, dir, children) => {
                remove_cleanup_tree(&dir, children)?;
                quarantine_remove(&parent.fd, &name, &dir.fd)?;
            }
        }
    }
    Ok(())
}

struct EngineFiles {
    dir: Dir,
    manifest: EngineManifest,
    manifest_value: Value,
    commit: Option<Value>,
    files: std::collections::BTreeMap<String, HeldFile>,
}

struct ManifestFile {
    held: HeldFile,
    value: Value,
    parsed: EngineManifest,
}

impl ManifestFile {
    fn open(dir: &Dir) -> io::Result<Self> {
        let file = dir.file(OsStr::new(manifest::NAME))?;
        let before = stamp(&file.metadata()?);
        let value = disk::read_json(&file)?;
        if stamp(&file.metadata()?) != before {
            return Err(invalid("Manifest changed while reading it"));
        }
        let parsed = manifest::parse(dir, &value)?;
        Ok(Self {
            held: HeldFile {
                file,
                stamp: before,
            },
            value,
            parsed,
        })
    }
}

impl EngineFiles {
    fn open(dir: Dir, allow_missing_stems: bool) -> io::Result<Self> {
        let manifest = ManifestFile::open(&dir)?;
        Self::from_manifest(dir, manifest, allow_missing_stems)
    }

    fn from_manifest(
        dir: Dir,
        manifest: ManifestFile,
        allow_missing_stems: bool,
    ) -> io::Result<Self> {
        let ManifestFile {
            held,
            value: manifest_value,
            parsed,
        } = manifest;
        let rows = parsed
            .stems
            .as_deref()
            .ok_or_else(|| invalid("Stem list is missing"))?;
        let mut files = std::collections::BTreeMap::from([(manifest::NAME.to_owned(), held)]);
        let mut hold = |name: &str, file: File| -> io::Result<()> {
            let stamp = stamp(&file.metadata()?);
            if stamp[2] == 0 {
                return Err(invalid("Audio spool file is empty"));
            }
            files.insert(name.to_owned(), HeldFile { file, stamp });
            Ok(())
        };
        let commit = match dir.file(OsStr::new(COMMIT)) {
            Ok(file) => {
                let before = stamp(&file.metadata()?);
                let value = disk::read_json(&file)?;
                if stamp(&file.metadata()?) != before {
                    return Err(invalid("Engine commit changed while reading it"));
                }
                hold(COMMIT, file)?;
                Some(value)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        for stem in rows {
            match dir.file(OsStr::new(&stem.file)) {
                Ok(file) => hold(&stem.file, file)?,
                Err(error) if allow_missing_stems && error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        if dir
            .names()?
            .iter()
            .any(|name| !files.contains_key(name.to_str().unwrap_or_default()))
        {
            return Err(invalid("Spool cleanup found changed or unexpected data"));
        }
        Ok(Self {
            dir,
            manifest: parsed,
            manifest_value,
            commit,
            files,
        })
    }

    fn rows(&self) -> io::Result<&[manifest::ManifestStem]> {
        self.manifest
            .stems
            .as_deref()
            .ok_or_else(|| invalid("Stem list is missing"))
    }

    fn inventory(&self, session: &str) -> io::Result<Value> {
        let sources: serde_json::Map<_, _> = self
            .files
            .iter()
            .map(|(name, held)| (name.clone(), held.stamp.clone()))
            .collect();
        Ok(
            json!({"session": session, "engine": self.dir.path.file_name().and_then(OsStr::to_str),
            "directory": dir_identity(&self.dir)?, "sources": sources}),
        )
    }

    fn verify_names(&self, parent: &Dir) -> io::Result<()> {
        let current = parent.child(self.dir.path.file_name().unwrap())?;
        if dir_identity(&current)? != dir_identity(&self.dir)?
            || self.dir.names()?.len() != self.files.len()
        {
            return Err(invalid("Audio spool directory changed"));
        }
        for (name, held) in &self.files {
            if stamp(&held.file.metadata()?) != held.stamp
                || self.dir.stamp(OsStr::new(name))? != held.stamp
            {
                return Err(invalid("Audio spool inputs changed during verification"));
            }
        }
        Ok(())
    }

    /// Accept a matching manifest receipt (it takes precedence over any journal state), otherwise a
    /// durable journal. Anything else, including a receipt for another identity, retains all inputs.
    fn verify_publication(&self, base: &Path, parent: &Dir, file: &File) -> io::Result<()> {
        if let Some(receipt) = self.manifest.published {
            let name = base.file_name().ok_or_else(|| invalid("Invalid recording path"))?;
            let linked = parent.stamp(name)?;
            let held = stamp(&file.metadata()?);
            if self.manifest.base.as_deref() != Some(base)
                || self.manifest_value["version"] != 1
                || linked[0] != receipt[0]
                || linked[1] != receipt[1]
                || held[0] != receipt[0]
                || held[1] != receipt[1]
                || !std::fs::symlink_metadata(parent.io_path().join(name)).is_ok_and(|meta| meta.file_type().is_file())
            {
                return Err(invalid("Recording does not match the engine publication receipt"));
            }
            return Ok(());
        }
        self.verify_commit(base, parent, file)
    }

    fn verify_commit(&self, base: &Path, parent: &Dir, file: &File) -> io::Result<()> {
        let commit = self
            .commit
            .as_ref()
            .ok_or_else(|| invalid("Missing durable engine commit"))?;
        let identity = stamp(&file.metadata()?);
        let stage = commit["stage"].as_str().map(Path::new);
        let stage = stage
            .filter(|stage| stage.parent() == base.parent() && *stage != base)
            .and_then(Path::file_name)
            .ok_or_else(|| invalid("Invalid engine stage path"))?;
        // The engine has consumed the stage name. It is never a cleanup target.
        let stage_absent = matches!(std::fs::symlink_metadata(parent.io_path().join(stage)), Err(error) if error.kind() == io::ErrorKind::NotFound);
        if commit["version"] != 1
            || !matches!(commit["state"].as_str(), Some("committed" | "published" | "cleaned"))
            || commit["base"].as_str() != base.to_str()
            || self.manifest.base.as_deref() != Some(base)
            || commit["stage_dev"] != identity[0]
            || commit["stage_ino"] != identity[1]
            || commit["base_dev"] != identity[0]
            || commit["base_ino"].as_u64().is_none_or(|ino| ino == 0)
            || commit["base_ino"] == identity[1]
            || commit["end_us"].as_i64().is_none_or(|end| end <= 0)
            || ["base_dev", "base_ino", "end_us"].iter().any(|key| {
                !self.manifest_value[*key].is_null() && self.manifest_value[*key] != commit[*key]
            })
            || !stage_absent
        {
            return Err(invalid("Recording does not match a durable engine commit"));
        }
        Ok(())
    }

    fn cleanup_stems(&self, parent: &Dir) -> io::Result<()> {
        self.verify_names(parent)?;
        for (name, held) in self
            .files
            .iter()
            .filter(|(name, _)| *name != manifest::NAME && *name != COMMIT)
        {
            quarantine_remove_verified(&self.dir.fd, OsStr::new(name), &held.file, |moved| {
                stamp(moved) == held.stamp
            })?;
        }
        Ok(())
    }
}

struct Payload {
    base: PathBuf,
    parent: Dir,
    recording: File,
    original: Value,
    origin_us: i64,
    expected_base_streams: Option<u32>,
    files: EngineFiles,
    stems: Vec<(stems::Stem, File)>,
}

struct Receipt {
    base: PathBuf,
    original: Value,
    staged: Value,
    inventory: Value,
    proof: SpoolProof,
}

fn legacy_publish(journal: &Value) -> Option<&Value> {
    let receipt = &journal["publish"];
    (receipt.get("inventory").is_none()
        && receipt.get("proof").is_none()
        && receipt["engine"].is_string()
        && receipt["sources"].is_object())
    .then_some(receipt)
}

fn valid_stamp(value: &Value) -> bool {
    value.as_array().is_some_and(|parts| {
        parts.len() == 5
            && parts[..3].iter().all(Value::is_u64)
            && parts[3].is_i64()
            && parts[4].as_u64().is_some_and(|ns| ns < 1_000_000_000)
    })
}

impl Receipt {
    fn read(journal: &Value) -> io::Result<Option<Self>> {
        let value = &journal["publish"];
        if value.is_null() || legacy_publish(journal).is_some() {
            return Ok(None);
        }
        let malformed = || invalid("Invalid spool publish receipt");
        let base = journal["base"].as_str().ok_or_else(malformed)?.into();
        let inventory = &value["inventory"];
        inventory["engine"]
            .as_str()
            .and_then(|name| manifest::engine_name(OsStr::new(name)))
            .ok_or_else(malformed)?;
        let sources = inventory["sources"].as_object().ok_or_else(malformed)?;
        if inventory["session"] != journal["id"]
            || !inventory["directory"]
                .as_array()
                .is_some_and(|id| id.len() == 2 && id.iter().all(Value::is_u64))
            || !sources.contains_key(manifest::NAME)
            || sources.len() > 67
            || sources.iter().any(|(name, id)| {
                !leaf(name)
                    || (name != manifest::NAME && !name.ends_with(".mkv"))
                    || !valid_stamp(id)
            })
            || !valid_stamp(&value["original"])
            || !valid_stamp(&value["staged"])
        {
            return Err(malformed());
        }
        let proof: SpoolProof =
            serde_json::from_value(value["proof"].clone()).map_err(|_| malformed())?;
        if proof.output_stamp() != value["staged"] || proof.original_stamp() != value["original"] {
            return Err(malformed());
        }
        Ok(Some(Self {
            base,
            original: value["original"].clone(),
            staged: value["staged"].clone(),
            inventory: inventory.clone(),
            proof,
        }))
    }
}

/// Read-only startup discovery. Recoverable entries have the pieces needed for
/// a retry. The worker still has to probe and validate the media before publish.
pub(crate) fn scan(clips_root: &Path) -> io::Result<Vec<Orphan>> {
    let (clips, root) = match open_root(clips_root, false) {
        Ok(open) => open,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut entries = Vec::new();
    for name in root.names()? {
        let Some(id) = name.to_str().filter(|id| valid_session_id(id)) else {
            continue;
        };
        let attempt = || {
            let clone_dir = |dir: &Dir| -> io::Result<Dir> {
                Ok(Dir {
                    path: dir.path.clone(),
                    fd: dir.fd.try_clone()?,
                })
            };
            let session = SpoolSession::open(clone_dir(&clips)?, clone_dir(&root)?, id)?;
            if session.finish_interrupted_cleanup()? {
                return Ok(None);
            }
            let journal = session.journal()?;
            if journal["dismissed"] == true {
                return Ok(None);
            }
            if session.engine_metadata_phase(&journal, false)?.is_some() {
                return Ok(Some((Class::Recoverable, None)));
            }
            if let Some(files) = session.engine_cleanup_candidate(&journal)? {
                let base = files
                    .manifest
                    .base
                    .as_deref()
                    .ok_or_else(|| invalid("Missing engine commit base"))?;
                let (parent, name) = session.base_parent(base)?;
                let file = parent.file(name)?;
                files.verify_publication(base, &parent, &file)?;
                let metadata = file.metadata()?;
                if !journal["engine_cleanup"].is_null()
                    && (journal["engine_cleanup"]["staged"] != stamp(&metadata)
                        || journal["engine_cleanup"]["change"] != change_time(&metadata))
                {
                    return Err(invalid("Engine output changed before resuming cleanup"));
                }
                return Ok(Some((Class::Recoverable, None)));
            }
            if let Some(receipt) = Receipt::read(&journal)? {
                match session.base_stamp(&receipt.base) {
                    Ok(target) if target == receipt.staged => {
                        return Ok(Some((Class::Recoverable, None)))
                    }
                    Ok(target)
                        if target == receipt.original
                            && journal["state"] != State::Done.as_str() => {}
                    Ok(_) => {
                        return Err(invalid("Recording changed after the spool publish attempt"))
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        return Ok(Some((Class::Recoverable, None)));
                    }
                    Err(error) => return Err(error),
                }
            }
            if let Some(detail) = journal["media_failure"].as_str() {
                return Ok(Some((Class::UnrecoverableKeep, Some(detail.to_owned()))));
            }
            let class = if session.retry_payload(&journal)?.is_some() {
                Class::Recoverable
            } else {
                Class::NothingToRecover
            };
            Ok(Some((class, None)))
        };
        let (class, detail) = match attempt() {
            Ok(Some(status)) => status,
            Ok(None) => continue,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => continue,
            Err(error) => (Class::UnrecoverableKeep, Some(error.to_string())),
        };
        entries.push(Orphan {
            id: id.into(),
            class,
            detail,
        });
    }
    entries.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(entries)
}

/// Dismissal is a durable preference. Keep all recovery inputs intact.
pub(crate) fn dismiss(clips_root: &Path, id: &str) -> io::Result<()> {
    let (clips, root) = open_root(clips_root, false)?;
    let session = SpoolSession::open(clips, root, id)?;
    let mut journal = session.journal()?;
    journal["dismissed"] = json!(true);
    session.dir.write_journal(&journal)
}

pub(crate) fn recover(
    clips_root: &Path,
    id: &str,
    store: &RecoveryStore,
    tools: &ToolPaths,
    cancel: &CancellationToken,
) -> Result<PathBuf, MediaError> {
    let (clips, root) = open_root(clips_root, false)?;
    SpoolSession::open(clips, root, id)?.finalize(store, tools, None, cancel)
}
