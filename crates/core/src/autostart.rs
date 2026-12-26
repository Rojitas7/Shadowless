//! Start at login through the platform's desktop launcher.
//! Linux uses an XDG autostart entry (release: the 0.3 entry `io.github.zefth051.Shadowless.desktop` running the AppImage
//! with `--background`, identical to 0.3; development: `shadowless-dev.desktop` running the dev bundle launcher).
//! Windows uses the desktop app's HKCU Run value (the 0.3 value name and command).
//! Only the XDG entry: Shadowless never edits compositor configuration. Sessions without XDG autostart (e.g. Hyprland
//! started without UWSM) start it with one line of their own config (docs/STARTUP.md). A marked block left by 0.2/0.3
//! is not touched; the launcher lock keeps a second start harmless.

use std::io;
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use crate::launcher::{desktop_target, generated_login, production_login_body, read_desktop_text, write_desktop_entry};

#[cfg(any(target_os = "linux", windows, test))]
use crate::paths::Profile;

#[cfg(target_os = "linux")]
fn entry_name(profile: Profile) -> String {
    match profile {
        Profile::Production => format!("{}.desktop", crate::paths::app_id(profile)),
        Profile::Development => "shadowless-dev.desktop".into(),
    }
}

/// Whether a desktop entry actually starts at login: desktop settings switch an entry off without deleting it
/// (`Hidden=true`, GNOME's `X-GNOME-Autostart-enabled=false`). Only the `[Desktop Entry]` group counts.
#[cfg(target_os = "linux")]
/// Whether the release's login entry under `config_home` exists and is switched on (0.3 → 0.4 migration). A regular
/// file only; an entry over 64 KiB is not ours and counts as off rather than being read truncated.
#[cfg(target_os = "linux")]
pub(crate) fn release_login_enabled(config_home: Option<&std::path::Path>) -> bool {
    use std::io::Read;
    const LIMIT: u64 = 64 * 1024;
    let Some(path) = config_home.map(|c| c.join("autostart").join(entry_name(Profile::Production))) else { return false };
    let mut text = String::new();
    path.is_file()
        && std::fs::File::open(&path).and_then(|f| f.take(LIMIT + 1).read_to_string(&mut text)).is_ok()
        && (text.len() as u64) <= LIMIT
        && entry_enables_login(&text)
}

pub(crate) fn entry_enables_login(text: &str) -> bool {
    let mut group = None;
    let mut enabled = true;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            group = Some(line);
        } else if group == Some("[Desktop Entry]") {
            match line.split_once('=').map(|(k, v)| (k.trim(), v.trim())) {
                Some(("Hidden", "true")) | Some(("X-GNOME-Autostart-enabled", "false")) => enabled = false,
                _ => {}
            }
        }
    }
    enabled && text.lines().any(|l| l.trim() == "[Desktop Entry]")
}

/// What starts Shadowless at login: the AppImage (`$APPIMAGE`) for a release, the bundle's dev launcher otherwise.
#[cfg(target_os = "linux")]
fn launcher(profile: Profile) -> Result<String, String> {
    let path = match profile {
        Profile::Production => std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_file())
            .ok_or("Launch at login needs Shadowless to run from its AppImage")?,
        Profile::Development => std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|d| d.join("shadowless-dev.sh")))
            .filter(|p| p.is_file())
            .ok_or("Autostart needs the bundle launcher (shadowless-dev.sh) next to Core")?,
    };
    let path = path.to_str().ok_or("Launcher path is not UTF-8")?.to_owned();
    if path.contains(['\n', '\r']) {
        return Err("Launcher path contains a line break".into());
    }
    Ok(path)
}

/// The command after the launcher: 0.3's `--background` for a release, `up --gsr` for the dev bundle.
#[cfg(target_os = "linux")]
fn launch_args(profile: Profile) -> &'static str {
    match profile {
        Profile::Production => "--background",
        Profile::Development => "up --gsr",
    }
}

/// The XDG entry text (release: byte-for-byte the 0.3 entry, so an existing one is recognised and never duplicated).
#[cfg(target_os = "linux")]
fn entry_body(profile: Profile, launcher: &str) -> String {
    match profile {
        Profile::Production => production_login_body(launcher),
        Profile::Development => format!(
            "[Desktop Entry]\nType=Application\nName=Shadowless (dev)\nComment=Shadowless dev build: background capture control\nExec={} up --gsr\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            quote(launcher)
        ),
    }
}

#[cfg(target_os = "linux")]
fn config_home() -> Option<PathBuf> {
    crate::paths::xdg(&|name| std::env::var_os(name), "XDG_CONFIG_HOME", ".config")
}

#[cfg(target_os = "linux")]
fn entry_path() -> Option<PathBuf> {
    let dir = std::env::var_os("SHADOWLESS_AUTOSTART_DIR").map(PathBuf::from).or_else(|| config_home().map(|c| c.join("autostart")))?;
    Some(dir.join(entry_name(Profile::current())))
}

/// The Hyprland config directory; `None` disables the Hyprland block (tests pointing autostart at a temp dir
/// never reach the real config).
#[cfg(target_os = "linux")]
fn restore_text(path: &Path, expected: Option<&str>, original: Option<&str>) -> io::Result<()> {
    let current = read_desktop_text(path)?;
    if current.as_ref().map(|file| file.text.as_str()) != expected {
        return Err(io::Error::other("autostart file changed before it could be restored"));
    }
    write_desktop_entry(path, current.as_ref(), original.map(str::as_bytes))
}

#[cfg(target_os = "linux")]
fn quote(path: &str) -> String {
    // Desktop Entry Exec quoting: wrap in double quotes, escape " ` $ \ (and % as %%).
    let mut out = String::from("\"");
    for c in path.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(target_os = "linux")]
pub fn apply_with_settings(enabled: bool, commit: impl FnOnce() -> io::Result<()>) -> Result<(), String> {
    let profile = Profile::current();
    let path = entry_path().ok_or("No home directory for autostart")?;
    let launcher = enabled.then(|| launcher(profile)).transpose()?;
    apply_linux(profile, &path, launcher.as_deref(), commit)
}

/// Startup repair after an interrupted toggle (L6). The committed setting says off, so a Shadowless-generated entry
/// left behind is removed; user-edited entries stay preserved (`apply_linux` refuses them).
/// Never toward on: a missing entry while the setting says on cannot be told apart from the user deleting it.
#[cfg(target_os = "linux")]
pub fn reconcile_disabled() -> Result<(), String> {
    let path = entry_path().ok_or("No home directory for autostart")?;
    apply_linux(Profile::current(), &path, None, || Ok(()))
}

#[cfg(target_os = "linux")]
fn apply_linux(
    profile: Profile,
    path: &Path,
    launcher: Option<&str>,
    commit: impl FnOnce() -> io::Result<()>,
) -> Result<(), String> {
    let previous = read_desktop_text(path).map_err(|error| format!("Cannot read the autostart entry: {error}"))?;
    let original = previous.as_ref().map(|file| file.text.as_str());
    if let Some(text) = original {
        let generated = desktop_target(text, launch_args(profile))
            .is_some_and(|target| entry_body(profile, &target) == text
                || (profile == Profile::Production && generated_login(text, &target)));
        if !generated {
            return Err(format!("The autostart entry contains user changes and was preserved: {}", path.display()));
        }
    }
    let body = launcher.map(|target| entry_body(profile, target));
    if body.is_some() {
        std::fs::create_dir_all(path.parent().expect("entry has a parent"))
            .map_err(|error| format!("Could not create the autostart folder: {error}"))?;
    }
    let entry_changed = original != body.as_deref();
    if entry_changed {
        write_desktop_entry(path, previous.as_ref(), body.as_deref().map(str::as_bytes))
            .map_err(|error| format!("Could not update the autostart entry: {error}"))?;
    }
    commit().map_err(|error| format!("Could not save the autostart setting: {error}")).map_err(|mut message| {
        if entry_changed {
            if let Err(error) = restore_text(path, body.as_deref(), original) {
                message.push_str(&format!("\nCould not restore the autostart entry: {error}"));
            }
        }
        message
    })
}

#[cfg(any(windows, test))]
fn windows_run_value(exe: impl IntoIterator<Item = u16>) -> Vec<u16> {
    "\""
        .encode_utf16()
        .chain(exe)
        .chain("\" --background\0".encode_utf16())
        .collect()
}

#[cfg(windows)]
pub fn apply_with_settings(enabled: bool, commit: impl FnOnce() -> io::Result<()>) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    let exe = std::env::current_exe().map_err(|e| format!("Could not locate Core: {e}"))?;
    let dir = exe.parent().ok_or("Could not locate the desktop launcher folder")?;
    // Portable builds may place Core in runtime next to the desktop app.
    let launcher = dir
        .parent()
        .filter(|_| dir.file_name().is_some_and(|name| name.eq_ignore_ascii_case("runtime")))
        .map(|root| root.join("Shadowless.exe"))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| dir.join("Shadowless.exe"));
    if enabled && !launcher.is_file() {
        return Err("Autostart needs the Shadowless.exe desktop launcher".into());
    }
    let command = windows_run_value(launcher.as_os_str().encode_wide());
    let Some(run) = RunKey::open(enabled).map_err(|e| format!("Could not open the autostart key: {e}"))? else {
        return commit().map_err(|e| format!("Could not save the autostart setting: {e}"));
    };
    commit_windows_autostart(enabled, &command, commit, || run.read(command.len()), |value| run.write(value))
}

#[cfg(any(windows, test))]
fn commit_windows_autostart(
    enabled: bool,
    command: &[u16],
    commit: impl FnOnce() -> io::Result<()>,
    mut read_run: impl FnMut() -> io::Result<Option<Vec<u16>>>,
    mut write_run: impl FnMut(Option<&[u16]>) -> io::Result<()>,
) -> Result<(), String> {
    let previous = read_run().map_err(|e| format!("Could not read the autostart entry: {e}"))?;
    if previous.as_deref().is_some_and(|value| value != command) {
        return Err("Windows autostart already contains a different command. It was preserved.".into());
    }
    let desired = enabled.then_some(command);
    let changed = previous.as_deref() != desired;
    if changed {
        write_run(desired).map_err(|e| format!("Could not update autostart: {e}"))?;
    }
    if let Err(error) = commit() {
        let mut message = format!("Could not save the autostart setting: {error}");
        if changed {
            let restore = match read_run() {
                Ok(current) if current.as_deref() == desired => write_run(previous.as_deref()),
                Ok(_) => Err(io::Error::other("the autostart entry changed before it could be restored")),
                Err(error) => Err(error),
            };
            if let Err(error) = restore {
                message.push_str(&format!("\nCould not restore the autostart entry: {error}"));
            }
        }
        return Err(message);
    }
    Ok(())
}

#[cfg(any(windows, test))]
fn windows_run_name(profile: Profile) -> &'static str {
    match profile {
        Profile::Production => "Shadowless",
        Profile::Development => "ShadowlessDev",
    }
}

/// Whether a release `Shadowless` Run value exists and is not empty (0.3 → 0.4 migration; same test as 0.3's
/// `Autostart.HasEntry`). The in-place installer keeps the 0.3 value, so launch at login must show as on.
#[cfg(windows)]
pub(crate) fn release_run_entry_present() -> bool {
    use crate::win_security::wide;
    use std::ffi::OsStr;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ};
    let (Ok(subkey), Ok(name)) = (
        wide(OsStr::new(r"Software\Microsoft\Windows\CurrentVersion\Run")),
        wide(OsStr::new(windows_run_name(Profile::Production))),
    ) else { return false };
    let mut bytes = 0u32;
    // SAFETY: both names are NUL-terminated; a null data pointer asks only for the size.
    let status = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, subkey.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            null_mut(), null_mut(), &mut bytes)
    };
    // An empty string is one NUL (2 bytes).
    status == ERROR_SUCCESS && bytes > 2
}

#[cfg(windows)]
struct RunKey {
    key: windows_sys::Win32::System::Registry::HKEY,
    name: Vec<u16>,
}

#[cfg(windows)]
impl Drop for RunKey {
    fn drop(&mut self) {
        // SAFETY: this struct owns the open key.
        unsafe { windows_sys::Win32::System::Registry::RegCloseKey(self.key) };
    }
}

#[cfg(windows)]
impl RunKey {
    fn open(create: bool) -> io::Result<Option<Self>> {
        use crate::win_security::wide;
        use std::ffi::OsStr;
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows_sys::Win32::System::Registry::{
            RegCreateKeyExW, RegOpenKeyExW, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE,
            REG_OPTION_NON_VOLATILE,
        };

        let subkey = wide(OsStr::new(r"Software\Microsoft\Windows\CurrentVersion\Run"))?;
        let name = wide(OsStr::new(windows_run_name(Profile::current())))?;
        let mut key = null_mut();
        let access = KEY_QUERY_VALUE | KEY_SET_VALUE;
        // SAFETY: subkey is NUL-terminated, key is writable, and optional pointers are null.
        let status = unsafe {
            if create {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    subkey.as_ptr(),
                    0,
                    null(),
                    REG_OPTION_NON_VOLATILE,
                    access,
                    null(),
                    &mut key,
                    null_mut(),
                )
            } else {
                RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, access, &mut key)
            }
        };
        match status {
            ERROR_SUCCESS => Ok(Some(Self { key, name })),
            ERROR_FILE_NOT_FOUND if !create => Ok(None),
            status => Err(io::Error::from_raw_os_error(status as i32)),
        }
    }

    fn read(&self, command_len: usize) -> io::Result<Option<Vec<u16>>> {
        use std::ptr::null;
        use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS};
        use windows_sys::Win32::System::Registry::{RegQueryValueExW, REG_SZ};

        let mut data = vec![0u16; command_len];
        let mut bytes = std::mem::size_of_val(data.as_slice()) as u32;
        let mut kind = 0;
        // SAFETY: the name is NUL-terminated and the buffer spans the supplied byte count.
        let status = unsafe {
            RegQueryValueExW(self.key, self.name.as_ptr(), null(), &mut kind, data.as_mut_ptr().cast(), &mut bytes)
        };
        match status {
            ERROR_FILE_NOT_FOUND => Ok(None),
            ERROR_SUCCESS if kind == REG_SZ && bytes as usize % size_of::<u16>() == 0 => {
                data.truncate(bytes as usize / size_of::<u16>());
                Ok(Some(data))
            }
            ERROR_SUCCESS | ERROR_MORE_DATA => Err(io::Error::new(io::ErrorKind::AlreadyExists,
                "Windows autostart already contains a different value. It was preserved.")),
            status => Err(io::Error::from_raw_os_error(status as i32)),
        }
    }

    fn write(&self, command: Option<&[u16]>) -> io::Result<()> {
        use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows_sys::Win32::System::Registry::{RegDeleteValueW, RegSetValueExW, REG_SZ};
        // SAFETY: key is open, name is NUL-terminated, and data spans the supplied byte count.
        let status = unsafe {
            if let Some(data) = command {
                RegSetValueExW(
                    self.key,
                    self.name.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr().cast(),
                    std::mem::size_of_val(data) as u32,
                )
            } else {
                RegDeleteValueW(self.key, self.name.as_ptr())
            }
        };
        match status {
            ERROR_SUCCESS => Ok(()),
            ERROR_FILE_NOT_FOUND if command.is_none() => Ok(()),
            status => Err(io::Error::from_raw_os_error(status as i32)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn a_login_entry_the_user_disabled_is_not_carried_over_as_enabled() {
        let entry = "[Desktop Entry]\nType=Application\nExec=/x/Shadowless.AppImage --background\n";
        assert!(entry_enables_login(entry));
        // Desktop settings disable an entry without deleting it (XDG Hidden, GNOME's key); only [Desktop Entry] counts.
        assert!(!entry_enables_login(&format!("{entry}Hidden=true\n")));
        assert!(!entry_enables_login(&format!("{entry}X-GNOME-Autostart-enabled=false\n")));
        assert!(entry_enables_login(&format!("{entry}Hidden=false\nX-GNOME-Autostart-enabled=true\n")));
        assert!(entry_enables_login(&format!("{entry}[Desktop Action x]\nHidden=true\n")));
        assert!(!entry_enables_login("not a desktop entry"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn migration_reads_the_release_login_entry_by_content_and_rejects_oversized_entries() {
        let config = tempfile::tempdir().unwrap();
        let entry = config.path().join("autostart").join(entry_name(Profile::Production));
        assert!(!release_login_enabled(Some(config.path())), "no entry");
        std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
        let body = "[Desktop Entry]\nType=Application\nExec=/x/Shadowless.AppImage --background\n";
        std::fs::write(&entry, body).unwrap();
        assert!(release_login_enabled(Some(config.path())));
        std::fs::write(&entry, format!("{body}Hidden=true\n")).unwrap();
        assert!(!release_login_enabled(Some(config.path())), "disabled by the desktop settings");
        // A disable flag past the read limit must not be cut off and read as enabled.
        std::fs::write(&entry, format!("{body}Comment={}\nHidden=true\n", "x".repeat(70 * 1024))).unwrap();
        assert!(!release_login_enabled(Some(config.path())), "oversized entry");
        assert!(!release_login_enabled(None));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn quoting_escapes_exec_specials() {
        assert_eq!(quote("/a b/$x\"y%"), "\"/a b/\\$x\\\"y%%\"");
    }

    #[test]
    fn windows_run_value_matches_the_desktop_launcher_command() {
        assert_eq!(windows_run_name(Profile::Production), "Shadowless");
        assert_eq!(windows_run_name(Profile::Development), "ShadowlessDev");
        let exe = r"C:\Program Files\Grabación\Shadowless.exe";
        let expected: Vec<_> = format!("\"{exe}\" --background\0").encode_utf16().collect();
        assert_eq!(windows_run_value(exe.encode_utf16()), expected);
    }

    #[test]
    fn windows_run_failure_leaves_settings_unsaved() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("core-settings");
        let command = windows_run_value(r"C:\Shadowless.exe".encode_utf16());
        for enabled in [true, false] {
            let old = crate::Settings { autostart: Some(!enabled), ..Default::default() };
            old.save(&path).unwrap();
            let mut next = old;
            next.autostart = Some(enabled);
            let staged = next.stage(&path).unwrap();
            let result = commit_windows_autostart(
                enabled,
                &command,
                || staged.commit(),
                || Ok((!enabled).then(|| command.clone())),
                |_| Err(io::Error::from(io::ErrorKind::PermissionDenied)),
            );
            assert!(result.unwrap_err().contains("Could not update autostart"));
            assert_eq!(crate::Settings::load(&path).autostart, Some(!enabled));
        }
    }

    #[test]
    fn windows_autostart_preserves_a_different_run_command() {
        let command = windows_run_value(r"C:\Shadowless.exe".encode_utf16());
        let previous = windows_run_value(r"D:\Other\Shadowless.exe".encode_utf16());
        for enabled in [true, false] {
            let result = commit_windows_autostart(
                enabled,
                &command,
                || panic!("different Run commands must leave settings unchanged"),
                || Ok(Some(previous.clone())),
                |_| panic!("different Run commands must be preserved"),
            );
            assert!(result.unwrap_err().contains("preserved"));
        }
    }

    #[test]
    fn windows_autostart_restores_run_value_when_settings_commit_fails() {
        use std::cell::RefCell;
        let command = windows_run_value(r"C:\Shadowless.exe".encode_utf16());
        for enabled in [true, false] {
            let previous = (!enabled).then(|| command.clone());
            let run = RefCell::new(previous.clone());
            let result = commit_windows_autostart(
                enabled,
                &command,
                || {
                    assert_eq!(run.borrow().as_deref(), enabled.then_some(command.as_slice()));
                    Err(io::Error::other("settings file changed since staging"))
                },
                || Ok(run.borrow().clone()),
                |value| { run.replace(value.map(<[u16]>::to_vec)); Ok(()) },
            );
            assert!(result.unwrap_err().contains("settings file changed"));
            assert_eq!(run.into_inner(), previous);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn disable_missing_entry_is_ok_and_user_entries_are_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::current();
        let path = dir.path().join(entry_name(profile));
        assert!(apply_linux(profile, &path, None, || Ok(())).is_ok());
        let custom = "[Desktop Entry]\nName=My Shadowless\nExec=/opt/my-start-script\n";
        std::fs::write(&path, custom).unwrap();
        assert!(apply_linux(profile, &path, None, || Ok(())).is_err());
        assert!(apply_linux(profile, &path, Some("/opt/shadowless"), || Ok(())).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), custom);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn login_is_only_the_xdg_entry_and_replaces_the_rc9_form() {
        let home = tempfile::tempdir().unwrap();
        let profile = Profile::Production;
        let entry = home.path().join(entry_name(profile));
        // RC9 candidates wrote NotShowIn=Hyprland (paired with a hyprland.lua block): recognised and replaced.
        std::fs::write(&entry, format!("{}NotShowIn=Hyprland;\n", entry_body(profile, "/old/S.AppImage"))).unwrap();
        apply_linux(profile, &entry, Some("/A/S.AppImage"), || Ok(())).unwrap();
        assert_eq!(std::fs::read_to_string(&entry).unwrap(), entry_body(profile, "/A/S.AppImage"));
        // Enabling again changes nothing; off removes it. Nothing else in the folder is created or touched.
        apply_linux(profile, &entry, Some("/A/S.AppImage"), || Ok(())).unwrap();
        apply_linux(profile, &entry, None, || Ok(())).unwrap();
        assert!(!entry.exists());
        assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn release_entry_is_the_0_3_one_and_dev_has_its_own_identity() {
        let profile = Profile::Production;
        assert_eq!(entry_name(profile), "io.github.zefth051.Shadowless.desktop");
        assert_eq!(
            entry_body(profile, "/home/u/Apps/Shadowless $1.AppImage"),
            "[Desktop Entry]\nType=Application\nName=Shadowless\nExec=\"/home/u/Apps/Shadowless \\$1.AppImage\" --background\nIcon=io.github.zefth051.Shadowless\nTerminal=false\n"
        );
        assert_eq!(entry_name(Profile::Development), "shadowless-dev.desktop");
        assert!(entry_body(Profile::Development, "/opt/dev.sh").contains("Name=Shadowless (dev)"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn autostart_restores_the_entry_when_settings_commit_fails() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::Production;
        let path = dir.path().join("login.desktop");
        let entry = entry_body(profile, "/opt/Shadowless");
        std::fs::write(&path, &entry).unwrap();
        assert!(apply_linux(profile, &path, None, || Err(io::Error::other("commit failed"))).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), entry);
        assert!(apply_linux(profile, &path, None, || Ok(())).is_ok());
        assert!(!path.exists());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn startup_repair_toward_off_writes_nothing_when_nothing_was_left_behind() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::Production;
        let path = dir.path().join("autostart/login.desktop");
        // The startup repair is apply_linux toward off with nothing to commit (reconcile_disabled).
        assert!(apply_linux(profile, &path, None, || Ok(())).is_ok());
        assert!(!path.parent().unwrap().exists(), "no autostart folder is created");
        // A user's own entry under the same name is never removed by the repair.
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "[Desktop Entry]\nExec=my-own-thing\n").unwrap();
        assert!(apply_linux(profile, &path, None, || Ok(())).is_err());
        assert!(path.exists());
    }
}
