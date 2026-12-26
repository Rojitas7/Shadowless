use serde_json::{json, Value};
use std::ffi::{CString, OsStr};
use std::fs::{self, DirBuilder, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};

pub(super) const JSON_LIMIT: u64 = 256 * 1024;

pub(super) fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub(super) struct Dir {
    pub path: PathBuf,
    pub fd: File,
}

/// The clips root with its ancestors resolved. The ancestors are the user's own path (a symlinked ~/Videos, or a
/// `current` link): `--clips-dir` and `output_root` validation accept them, so the spool must too. The root itself is
/// not resolved: a symlinked clips folder stays refused here, as in validation. The result is walked with
/// O_NOFOLLOW like every path below it, so an ancestor swapped for a symlink after resolution is still refused.
pub(crate) fn resolve_root(path: &Path) -> PathBuf {
    let Ok(path) = std::path::absolute(path) else { return path.to_path_buf() };
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => fs::canonicalize(parent).map_or(path.clone(), |parent| parent.join(name)),
        _ => path,
    }
}

impl Dir {
    pub fn open(path: &Path) -> io::Result<Self> {
        let path = resolve_root(path);
        let mut dir = Self {
            path: PathBuf::from("/"),
            fd: open_dir(Path::new("/"))?,
        };
        for part in path.components() {
            match part {
                Component::RootDir => {}
                Component::Normal(name) => dir = dir.child(name)?,
                _ => return Err(invalid("Spool paths cannot contain parent components")),
            }
        }
        Ok(dir)
    }

    pub fn child(&self, name: &OsStr) -> io::Result<Self> {
        Ok(Self {
            path: self.path.join(name),
            fd: self.open_at(name, libc::O_DIRECTORY)?,
        })
    }

    fn open_at(&self, name: &OsStr, flags: libc::c_int) -> io::Result<File> {
        if Path::new(name).file_name() != Some(name) {
            return Err(invalid("Invalid relative spool name"));
        }
        let name = CString::new(name.as_encoded_bytes()).map_err(io::Error::other)?;
        // SAFETY: the directory descriptor and NUL-terminated name are live.
        let fd = unsafe {
            libc::openat(
                self.fd.as_raw_fd(),
                name.as_ptr(),
                flags | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: openat returned a new owned descriptor.
        Ok(unsafe { File::from_raw_fd(fd) })
    }

    pub fn file(&self, name: &OsStr) -> io::Result<File> {
        let file = self.open_at(name, 0)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.uid() != crate::private_fs::effective_uid() {
            return Err(invalid("Expected a regular file owned by Core's user"));
        }
        Ok(file)
    }

    pub fn create(&self, name: &OsStr) -> io::Result<()> {
        DirBuilder::new()
            .mode(0o700)
            .create(self.io_path().join(name))
    }

    pub fn io_path(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.fd.as_raw_fd()))
    }

    pub fn private(&self, device: u64) -> io::Result<()> {
        let metadata = self.fd.metadata()?;
        if metadata.uid() != crate::private_fs::effective_uid()
            || metadata.mode() & 0o7777 != 0o700
            || metadata.dev() != device
        {
            return Err(invalid(
                "Spool directory must be owned by Core, mode 0700, on the clips volume",
            ));
        }
        Ok(())
    }

    pub fn stamp(&self, name: &OsStr) -> io::Result<Value> {
        Ok(stamp(&self.file(name)?.metadata()?))
    }

    pub fn names(&self) -> io::Result<Vec<std::ffi::OsString>> {
        fs::read_dir(self.io_path())?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect()
    }

    pub fn read_json(&self, name: &str) -> io::Result<Value> {
        read_json(&self.file(OsStr::new(name))?)
    }

    pub fn write_journal(&self, value: &Value) -> io::Result<()> {
        self.write_json("session.json", value)
    }

    pub fn write_json(&self, name: &str, value: &Value) -> io::Result<()> {
        let dir = self.io_path();
        let temporary_name = format!(".journal-{}.tmp", new_id()?);
        let temporary = dir.join(&temporary_name);
        let bytes = serde_json::to_vec(value)?;
        if bytes.len() as u64 > JSON_LIMIT {
            return Err(invalid("Spool journal exceeds its size limit"));
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        let result = (|| {
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::rename(&temporary, dir.join(name))?;
            self.fd.sync_all()
        })();
        if result.is_err() {
            let _ = shadowless_media::recovery::quarantine_remove(
                &self.fd,
                OsStr::new(&temporary_name),
                &file,
            );
        }
        result
    }
}

pub(super) fn stamp(metadata: &Metadata) -> Value {
    json!([
        metadata.dev(),
        metadata.ino(),
        metadata.len(),
        metadata.mtime(),
        metadata.mtime_nsec()
    ])
}

pub(super) fn read_json(file: &File) -> io::Result<Value> {
    let mut bytes = Vec::new();
    file.take(JSON_LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > JSON_LIMIT {
        return Err(invalid("Spool JSON exceeds its size limit"));
    }
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}

fn open_dir(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(path)
}

pub(super) fn new_id() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}

pub(super) fn lock(dir: &Dir) -> io::Result<()> {
    dir.fd.try_lock().map_err(|error| match error {
        fs::TryLockError::WouldBlock => {
            io::Error::new(io::ErrorKind::WouldBlock, "Spool session is active")
        }
        fs::TryLockError::Error(error) => error,
    })
}

pub(super) fn leaf(name: &str) -> bool {
    matches!(Path::new(name).components().next(), Some(Component::Normal(part)) if part == OsStr::new(name))
}
