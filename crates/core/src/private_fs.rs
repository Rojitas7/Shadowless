#[cfg(unix)]
use std::fs::{self, DirBuilder, File, Metadata};
#[cfg(not(windows))]
use std::io::{self, ErrorKind};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
#[cfg(unix)]
use std::path::Path;

#[cfg(unix)]
pub(crate) fn open_private_directory(path: &Path, recursive: bool) -> io::Result<File> {
    match DirBuilder::new()
        .mode(0o700)
        .recursive(recursive)
        .create(path)
    {
        Ok(()) => {}
        Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
        Err(err) => return Err(err),
    }
    open_existing_private_directory(path)
}

/// Open a private directory owned by the current user without creating it.
#[cfg(unix)]
pub fn open_existing_private_directory(path: &Path) -> io::Result<File> {
    let entry = fs::symlink_metadata(path)?;
    if !entry.is_dir() || entry.mode() & 0o7777 != 0o700 || entry.uid() != effective_uid() {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            format!(
                "{} must be a private directory owned by Core's user (0700)",
                path.display()
            ),
        ));
    }
    let directory = File::open(path)?;
    if !same_inode(&directory.metadata()?, &entry) {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            "Core directory changed",
        ));
    }
    Ok(directory)
}

/// Checks a USER-CHOSEN recording/export folder (Settings > Storage, `--clips-dir`). Unlike Core's runtime, socket, token and
/// Recovery directories (those stay strictly 0700), a clips folder is meant to live in the user's normal tree
/// (`~/Videos/...`, mode 0755 by default). What integrity needs is only that nobody else can add, replace or rename files in it
/// while Core publishes: the leaf must be a real directory (no symlink), owned by Core's user, and not writable by "other";
/// group write is accepted only for the user's own primary group (a private per-user group) and never together with the
/// sticky "shared dir" pattern. Read access of others (0755) leaks clip contents, not integrity, and is the user's choice.
/// Nothing is ever chmod'ed or chown'ed here.
#[cfg(unix)]
pub fn open_user_output_directory(path: &Path) -> io::Result<File> {
    let deny = |why: &str| io::Error::new(ErrorKind::PermissionDenied, format!("{} {why}", path.display()));
    let entry = fs::symlink_metadata(path)?;
    if entry.file_type().is_symlink() {
        return Err(deny("is a symbolic link; choose the real folder"));
    }
    if !entry.is_dir() {
        return Err(deny("is not a folder"));
    }
    if entry.uid() != effective_uid() {
        return Err(deny("is owned by another user; choose a folder you own"));
    }
    let mode = entry.mode();
    if mode & 0o002 != 0 {
        return Err(deny("is writable by everyone; remove 'other' write permission (for example chmod o-w) or choose another folder"));
    }
    if mode & 0o020 != 0 && entry.gid() != effective_gid() {
        return Err(deny("is writable by a group you do not own; choose another folder or remove group write permission"));
    }
    let directory = File::open(path)?;
    if !same_inode(&directory.metadata()?, &entry) {
        return Err(io::Error::new(ErrorKind::PermissionDenied, "Core directory changed"));
    }
    Ok(directory)
}

#[cfg(unix)]
pub(crate) fn effective_gid() -> u32 {
    unsafe extern "C" {
        fn getegid() -> u32;
    }
    // SAFETY: getegid takes no arguments and has no failure return.
    unsafe { getegid() }
}

#[cfg(unix)]
pub(crate) fn same_inode(left: &Metadata, right: &Metadata) -> bool {
    left.dev() == right.dev() && left.ino() == right.ino()
}

#[cfg(unix)]
pub(crate) fn effective_uid() -> u32 {
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    // SAFETY: geteuid takes no arguments and has no failure return.
    unsafe { geteuid() }
}

#[cfg(windows)]
#[path = "private_fs/windows.rs"]
pub(crate) mod windows;

#[cfg(not(any(unix, windows)))]
pub(crate) fn private_directory_unavailable() -> io::Error {
    io::Error::new(
        ErrorKind::Unsupported,
        "Private file storage is unavailable on this platform",
    )
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    fn dir(base: &Path, name: &str, mode: u32) -> std::path::PathBuf {
        let p = base.join(name);
        fs::create_dir_all(&p).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
        p
    }

    #[test]
    fn a_normal_user_folder_is_accepted_but_unsafe_ones_are_rejected_and_never_modified() {
        let base = std::env::temp_dir().join(format!("sl-userdir-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let ok_names = ["Videos Shadowless", "Vídeos – クリップ"];
        for (i, name) in ok_names.iter().enumerate() {
            for mode in [0o755, 0o750, 0o700, 0o775] {
                let p = dir(&base, &format!("{name}-{i}-{mode:o}"), mode);
                assert!(open_user_output_directory(&p).is_ok(), "{name} {mode:o}");
                assert_eq!(fs::metadata(&p).unwrap().permissions().mode() & 0o7777, mode, "mode must never be changed");
            }
        }
        let world = dir(&base, "world", 0o777);
        let err = open_user_output_directory(&world).unwrap_err().to_string();
        assert!(err.contains("writable by everyone"), "{err}");
        let other = dir(&base, "other-write", 0o702);
        assert!(open_user_output_directory(&other).is_err());
        let real = dir(&base, "real", 0o755);
        symlink(&real, base.join("link")).unwrap();
        assert!(open_user_output_directory(&base.join("link")).unwrap_err().to_string().contains("symbolic link"));
        fs::write(base.join("file"), b"x").unwrap();
        assert!(open_user_output_directory(&base.join("file")).is_err());
        assert!(open_user_output_directory(&base.join("missing")).is_err());
        // Owned by root: refused even though it is readable (we are not root in the test environment).
        if effective_uid() != 0 {
            assert!(open_user_output_directory(Path::new("/usr")).unwrap_err().to_string().contains("owned by another user"));
        }
        let _ = fs::remove_dir_all(&base);
    }
}
