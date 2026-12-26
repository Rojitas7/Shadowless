//! Where Shadowless keeps its files, per profile. See `docs/migration/PRODUCTION_PATHS.md`.
//!
//! Two profiles, fixed at build time:
//! - **Production** (cargo feature `production`, used only by the release packaging): the 0.3 application identity
//!   and locations, so 0.4 is an ordinary upgrade.
//! - **Development** (every other build, including tests and the dev bundles): separate `shadowless-dev` /
//!   `ShadowlessDev` locations, so a development build can never read, migrate or write the real configuration.
//!
//! Everything here is a pure function of an environment lookup, so tests resolve both profiles with synthetic
//! variables and never consult the real environment.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Development,
    Production,
}

impl Profile {
    /// The profile this binary was built for. Not influenced by the environment.
    pub const fn current() -> Self {
        if cfg!(feature = "production") {
            Self::Production
        } else {
            Self::Development
        }
    }
}

/// Desktop/application identity (Wayland app id, `.desktop` file stem, GlobalShortcuts portal app id).
pub const fn app_id(profile: Profile) -> &'static str {
    match profile {
        Profile::Production => "io.github.zefth051.Shadowless",
        Profile::Development => "io.github.zefth051.ShadowlessDev",
    }
}

/// Resolved per-user locations. `None` fields mean the platform has no such location (or the environment lacks it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub profile: Profile,
    /// Durable preferences: Core settings, UI state, the migration record.
    pub config_dir: PathBuf,
    /// Core's settings file (0.4 format).
    pub settings: PathBuf,
    /// Durable machine-local state that is not a preference (portal restore tokens, diagnostics logs).
    pub state_dir: PathBuf,
    /// Disposable caches (thumbnails). Safe to delete at any time.
    pub cache_dir: PathBuf,
    /// The 0.3 configuration files to migrate from, in priority order (production only; empty in development).
    pub legacy_configs: Vec<PathBuf>,
}

impl Layout {
    pub fn tokens(&self) -> PathBuf {
        self.state_dir.join("portal-tokens")
    }
    pub fn logs(&self) -> PathBuf {
        self.state_dir.join("logs")
    }
    pub fn thumbnails(&self) -> PathBuf {
        self.cache_dir.join("thumbs")
    }
    pub fn ui_file(&self, name: &str) -> PathBuf {
        self.config_dir.join(name)
    }
    /// The first legacy configuration that exists (a regular file), if any.
    pub fn existing_legacy(&self) -> Option<&Path> {
        self.legacy_configs
            .iter()
            .map(PathBuf::as_path)
            .find(|path| std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()))
    }
}

type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

#[cfg(any(windows, test))]
fn windows_videos_from(known_folder: Option<PathBuf>, env: Env) -> Option<PathBuf> {
    known_folder
        .filter(|path| path.is_absolute())
        .or_else(|| var(env, "USERPROFILE").map(|profile| profile.join("Videos")))
}

pub(crate) fn var(env: Env, name: &str) -> Option<PathBuf> {
    env(name).filter(|v| !v.is_empty()).map(PathBuf::from).filter(|p| p.is_absolute())
}

/// XDG base directory: the variable when absolute, else `$HOME/<fallback>`.
#[cfg(unix)]
pub(crate) fn xdg(env: Env, name: &str, fallback: &str) -> Option<PathBuf> {
    var(env, name).or_else(|| var(env, "HOME").map(|home| home.join(fallback)))
}

/// Resolves the layout for `profile` from `env` (Linux / XDG).
#[cfg(unix)]
pub fn resolve(profile: Profile, env: Env) -> Option<Layout> {
    let config = xdg(env, "XDG_CONFIG_HOME", ".config")?;
    let state = xdg(env, "XDG_STATE_HOME", ".local/state")?;
    let cache = xdg(env, "XDG_CACHE_HOME", ".cache")?;
    Some(match profile {
        // 0.3 kept QSettings("Shadowless", "Shadowless") at ~/.config/Shadowless/Shadowless.conf; before that
        // QSettings("Captail", "LinuxGsrSpike"), which 0.3 copied on its first start.
        Profile::Production => Layout {
            profile,
            settings: config.join("Shadowless").join("core-settings"),
            config_dir: config.join("Shadowless"),
            state_dir: state.join("Shadowless"),
            cache_dir: cache.join("Shadowless"),
            legacy_configs: vec![
                config.join("Shadowless").join("Shadowless.conf"),
                config.join("Captail").join("LinuxGsrSpike.conf"),
            ],
        },
        // Unchanged development locations (existing dev bundles keep their state).
        Profile::Development => Layout {
            profile,
            settings: config.join("shadowless-dev").join("settings"),
            config_dir: config.join("shadowless-dev"),
            state_dir: state.join("shadowless-dev"),
            cache_dir: cache.join("shadowless-dev"),
            legacy_configs: Vec::new(),
        },
    })
}

#[cfg(windows)]
pub(crate) fn windows_legacy_configs(roaming: &Path) -> Vec<PathBuf> {
    ["Shadowless", "Captail"].into_iter().flat_map(|name| {
        let dir = roaming.join(name);
        [dir.join("config.json"), dir.join("config.json.bak")]
    }).collect()
}

/// Resolves the layout for `profile` from `env` (Windows known folders as environment variables).
#[cfg(windows)]
pub fn resolve(profile: Profile, env: Env) -> Option<Layout> {
    // 0.3 (desktop distribution): config.json in %APPDATA%\Shadowless (roaming), caches in %LOCALAPPDATA%\Shadowless;
    // before that %APPDATA%\Captail\config.json, which 0.3 copied on its first start.
    let roaming = var(env, "APPDATA")?;
    let local = var(env, "LOCALAPPDATA")?;
    Some(match profile {
        Profile::Production => Layout {
            profile,
            settings: roaming.join("Shadowless").join("core-settings"),
            config_dir: roaming.join("Shadowless"),
            state_dir: local.join("Shadowless").join("state"),
            cache_dir: local.join("Shadowless").join("cache"),
            legacy_configs: windows_legacy_configs(&roaming),
        },
        Profile::Development => Layout {
            profile,
            settings: local.join("ShadowlessDev").join("core-settings"),
            config_dir: local.join("ShadowlessDev"),
            state_dir: local.join("ShadowlessDev").join("state"),
            cache_dir: local.join("ShadowlessDev").join("cache"),
            legacy_configs: Vec::new(),
        },
    })
}

/// Private per-session runtime directory (Core socket, launch lock): `$XDG_RUNTIME_DIR/Shadowless` in production,
/// `$XDG_RUNTIME_DIR/shadowless-dev` in development. `None` without an absolute `XDG_RUNTIME_DIR` (as 0.3, Shadowless
/// needs a private runtime directory rather than a shared temporary one).
#[cfg(unix)]
pub fn runtime_dir(profile: Profile, env: Env) -> Option<PathBuf> {
    let base = var(env, "XDG_RUNTIME_DIR")?;
    Some(base.join(match profile {
        Profile::Production => "Shadowless",
        Profile::Development => "shadowless-dev",
    }))
}

#[cfg(any(windows, test))]
pub(crate) fn windows_pipe_for_sid(profile: Profile, sid: &str) -> PathBuf {
    match profile {
        Profile::Development => PathBuf::from(r"\\.\pipe\shadowless-dev"),
        Profile::Production => PathBuf::from(format!(r"\\.\pipe\shadowless-{sid}")),
    }
}

/// The Windows control endpoint. Core restricts production pipe access to the current user.
#[cfg(windows)]
pub fn windows_pipe(profile: Profile) -> std::io::Result<PathBuf> {
    let sid = match profile {
        Profile::Development => String::new(),
        Profile::Production => crate::win_security::current_user_sid()?,
    };
    Ok(windows_pipe_for_sid(profile, &sid))
}

/// The layout of this build, from the real environment.
pub fn current() -> Option<Layout> {
    resolve(Profile::current(), &|name| std::env::var_os(name))
}

/// 0.3's default recordings folder: `<Videos>/Shadowless`, or `<Videos>/Captail` when only that one exists.
pub fn legacy_default_clips(videos: &Path) -> PathBuf {
    let preferred = videos.join("Shadowless");
    let legacy = videos.join("Captail");
    if !preferred.is_dir() && legacy.is_dir() {
        legacy
    } else {
        preferred
    }
}

#[cfg(test)]
#[path = "paths_tests.rs"]
mod tests;

/// The user's videos folder as 0.3 resolved it (XDG user-dirs `XDG_VIDEOS_DIR`, else `~/Videos`).
#[cfg(target_os = "linux")]
pub fn user_videos_dir() -> Option<PathBuf> {
    crate::legacy_migration::videos_dir()
}

/// Match 0.3's MyVideos known folder, including Windows folder redirection.
#[cfg(windows)]
pub fn user_videos_dir() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED,
    };
    use windows_sys::Win32::UI::Shell::{SHGetKnownFolderPath, FOLDERID_Videos, KF_FLAG_DONT_VERIFY};

    // SAFETY: a successful lookup returns a NUL-terminated UTF-16 allocation owned by the caller.
    let known_folder = unsafe {
        let init = CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
        let mut raw = null_mut();
        let path = if (init >= 0 || init == RPC_E_CHANGED_MODE)
            && SHGetKnownFolderPath(
                &FOLDERID_Videos,
                KF_FLAG_DONT_VERIFY as u32,
                null_mut(),
                &mut raw,
            ) >= 0
            && !raw.is_null()
        {
            let mut len = 0;
            while *raw.add(len) != 0 {
                len += 1;
            }
            Some(PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(raw, len))))
        } else {
            None
        };
        CoTaskMemFree(raw.cast());
        if init >= 0 {
            CoUninitialize();
        }
        path
    };
    windows_videos_from(known_folder, &|name| std::env::var_os(name))
}

/// What a production Core uses when its launcher leaves an option out.
#[cfg(unix)]
#[derive(Debug, PartialEq, Eq)]
pub struct ServeDefaults {
    pub clips: PathBuf,
    pub tokens: PathBuf,
}

/// Production defaults: the 0.3 recordings folder and a private
/// token directory. `None` for a development layout: dev launchers pass
/// everything explicitly and never get a legacy file.
#[cfg(unix)]
pub fn serve_defaults(layout: &Layout, videos: Option<&Path>) -> std::io::Result<Option<ServeDefaults>> {
    use std::os::unix::fs::DirBuilderExt;
    if layout.profile != Profile::Production {
        return Ok(None);
    }
    let videos = videos.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no videos folder"))?;
    let clips = legacy_default_clips(videos);
    let tokens = layout.tokens();
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&tokens)?;
    Ok(Some(ServeDefaults { clips, tokens }))
}

/// Resolve an existing legacy or default clips folder to an output path accepted by Linux Core.
#[cfg(target_os = "linux")]
pub fn resolve_clips(path: &Path) -> std::io::Result<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let root = std::fs::canonicalize(path)?;
    crate::open_user_output_directory(&root)?;
    let name = std::ffi::CString::new(root.as_os_str().as_bytes())?;
    // The path is NUL terminated and the access check does not modify the folder.
    if unsafe { libc::faccessat(libc::AT_FDCWD, name.as_ptr(), libc::R_OK | libc::W_OK | libc::X_OK, libc::AT_EACCESS) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(root)
}
