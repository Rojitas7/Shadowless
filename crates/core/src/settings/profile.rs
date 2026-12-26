use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

const LOCK: &str = ".shadowless-profile.lock";

/// Keeps IPC and migration under one writer for the lifetime of the settings profile.
pub struct SettingsProfile {
    pub(crate) path: PathBuf,
    _lock: File,
}

impl SettingsProfile {
    pub(super) fn lock(path: &Path) -> io::Result<Self> {
        let name = path.file_name().ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "invalid settings path"))?;
        if name.eq_ignore_ascii_case(LOCK) {
            return Err(io::Error::new(ErrorKind::InvalidInput, "settings path is the profile lock"));
        }
        let parent = fs::canonicalize(path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")))?;
        let lock_path = parent.join(LOCK);
        let mut options = regular_options();
        options.read(true).write(true).create(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};
            options.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE);
        }
        let lock = options.open(&lock_path)?;
        let info = FileStamp::read(&lock)?;
        info.require_single_link()?;
        lock.try_lock().map_err(|error| match error {
            std::fs::TryLockError::WouldBlock => io::Error::new(ErrorKind::AddrInUse, "Settings profile already has a writer"),
            std::fs::TryLockError::Error(error) => error,
        })?;
        if FileStamp::read(&regular_options().read(true).open(&lock_path)?)? != info {
            return Err(changed());
        }
        let path = parent.join(name);
        if let Some(file) = Snapshot::read(&path)? {
            file.require_single_link()?;
        }
        Ok(Self { path, _lock: lock })
    }
}

fn regular_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW | libc::O_NONBLOCK);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::custom_flags(
        &mut options, windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT,
    );
    options
}

#[derive(PartialEq, Eq)]
struct FileStamp {
    identity: (u64, u64),
    links: u64,
    len: u64,
    modified: std::time::SystemTime,
    #[cfg(unix)]
    changed: (i64, i64),
}

impl FileStamp {
    fn read(file: &File) -> io::Result<Self> {
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::new(ErrorKind::InvalidData, "expected a regular file"));
        }
        #[cfg(unix)]
        let (identity, links, changed) = {
            use std::os::unix::fs::MetadataExt;
            if metadata.uid() != crate::private_fs::effective_uid() {
                return Err(io::Error::new(ErrorKind::PermissionDenied, "file belongs to a different user"));
            }
            ((metadata.dev(), metadata.ino()), metadata.nlink(), (metadata.ctime(), metadata.ctime_nsec()))
        };
        #[cfg(windows)]
        let (identity, links) = {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::Storage::FileSystem::{
                GetFileInformationByHandle, GetFileType, BY_HANDLE_FILE_INFORMATION,
                FILE_ATTRIBUTE_REPARSE_POINT, FILE_TYPE_DISK,
            };
            let handle = file.as_raw_handle();
            let mut info = BY_HANDLE_FILE_INFORMATION::default();
            // The handle is open and the information buffer is writable.
            unsafe {
                if GetFileType(handle) != FILE_TYPE_DISK {
                    return Err(io::Error::new(ErrorKind::InvalidData, "expected a disk file"));
                }
                if GetFileInformationByHandle(handle, &mut info) == 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(io::Error::new(ErrorKind::InvalidData, "expected a file without a reparse point"));
            }
            let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
            ((u64::from(info.dwVolumeSerialNumber), index), u64::from(info.nNumberOfLinks))
        };
        Ok(Self {
            identity, links, len: metadata.len(), modified: metadata.modified()?,
            #[cfg(unix)]
            changed,
        })
    }

    fn require_single_link(&self) -> io::Result<()> {
        if self.links == 1 {
            Ok(())
        } else {
            Err(io::Error::new(ErrorKind::InvalidData, "settings and migration targets must have one link"))
        }
    }
}

/// Retain the open file so its identity cannot be reused while a write is staged.
pub(crate) struct Snapshot {
    pub(crate) file: File,
    stamp: FileStamp,
}

impl Snapshot {
    pub(crate) fn read(path: &Path) -> io::Result<Option<Self>> {
        match regular_options().read(true).open(path) {
            Ok(file) => Ok(Some(Self { stamp: FileStamp::read(&file)?, file })),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn require_single_link(&self) -> io::Result<()> {
        self.stamp.require_single_link()
    }

    pub(crate) fn aliases(&self, other: &Self) -> bool {
        self.stamp.identity == other.stamp.identity
    }

    pub(crate) fn verify(previous: Option<&Self>, path: &Path) -> io::Result<()> {
        let current = Self::read(path)?;
        if previous.map(|old| &old.stamp) == current.as_ref().map(|now| &now.stamp) {
            Ok(())
        } else {
            Err(changed())
        }
    }
}

fn changed() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "file changed while preparing a settings update")
}
