use super::*;

#[test]
fn windows_production_pipe_is_per_user_and_development_keeps_its_name() {
    let first = "S-1-5-21-123-456-789-1001";
    let second = "S-1-5-21-123-456-789-1002";
    assert_eq!(
        windows_pipe_for_sid(Profile::Production, first),
        Path::new(r"\\.\pipe\shadowless-S-1-5-21-123-456-789-1001"),
    );
    assert_ne!(
        windows_pipe_for_sid(Profile::Production, first),
        windows_pipe_for_sid(Profile::Production, second),
    );
    assert_eq!(
        windows_pipe_for_sid(Profile::Development, ""),
        Path::new(r"\\.\pipe\shadowless-dev"),
    );
}
use std::collections::HashMap;

#[test]
fn windows_videos_directory_prefers_the_redirected_known_folder() {
    let base = std::env::current_dir().unwrap();
    let profile = base.join("profile");
    let vars = env(&[("USERPROFILE", profile.to_str().unwrap())]);
    let redirected = base.join("redirected").join("Videos");
    assert_eq!(windows_videos_from(Some(redirected.clone()), &vars), Some(redirected));
    assert_eq!(windows_videos_from(None, &vars), Some(profile.join("Videos")));
    assert_eq!(windows_videos_from(Some(PathBuf::from("relative")), &vars), Some(profile.join("Videos")));
    assert_eq!(windows_videos_from(None, &env(&[])), None);
}

fn env(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
    let map: HashMap<String, OsString> = vars.iter().map(|(k, v)| (k.to_string(), OsString::from(v))).collect();
    move |name| map.get(name).cloned()
}

#[test]
fn this_test_build_is_a_development_build() {
    assert_eq!(Profile::current(), Profile::Development);
    assert_eq!(app_id(Profile::Development), "io.github.zefth051.ShadowlessDev");
    assert_eq!(app_id(Profile::Production), "io.github.zefth051.Shadowless");
}

#[cfg(unix)]
#[test]
fn production_keeps_the_0_3_locations_and_development_never_touches_them() {
    let home = env(&[("HOME", "/h")]);
    let production = resolve(Profile::Production, &home).unwrap();
    assert_eq!(production.config_dir, Path::new("/h/.config/Shadowless"));
    assert_eq!(production.settings, Path::new("/h/.config/Shadowless/core-settings"));
    assert_eq!(production.state_dir, Path::new("/h/.local/state/Shadowless"));
    assert_eq!(production.cache_dir, Path::new("/h/.cache/Shadowless"));
    assert_eq!(production.tokens(), Path::new("/h/.local/state/Shadowless/portal-tokens"));
    assert_eq!(production.thumbnails(), Path::new("/h/.cache/Shadowless/thumbs"));
    assert_eq!(
        production.legacy_configs,
        [Path::new("/h/.config/Shadowless/Shadowless.conf"), Path::new("/h/.config/Captail/LinuxGsrSpike.conf")]
    );

    let development = resolve(Profile::Development, &home).unwrap();
    assert_eq!(development.settings, Path::new("/h/.config/shadowless-dev/settings"));
    assert!(development.legacy_configs.is_empty(), "development never migrates");
    for path in [&development.config_dir, &development.state_dir, &development.cache_dir, &development.settings] {
        assert!(!path.starts_with(&production.config_dir) && !path.starts_with(&production.state_dir)
            && !path.starts_with(&production.cache_dir), "{path:?}");
    }
}

#[cfg(unix)]
#[test]
fn xdg_variables_win_and_relative_or_empty_values_are_ignored() {
    let vars = env(&[
        ("HOME", "/h"),
        ("XDG_CONFIG_HOME", "/c"),
        ("XDG_STATE_HOME", "relative/state"),
        ("XDG_CACHE_HOME", ""),
    ]);
    let layout = resolve(Profile::Production, &vars).unwrap();
    assert_eq!(layout.config_dir, Path::new("/c/Shadowless"));
    assert_eq!(layout.state_dir, Path::new("/h/.local/state/Shadowless"));
    assert_eq!(layout.cache_dir, Path::new("/h/.cache/Shadowless"));
    assert!(resolve(Profile::Production, &env(&[])).is_none(), "no HOME and no XDG: no layout");
}

#[test]
fn existing_legacy_prefers_the_0_3_file_and_ignores_directories() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("first.conf");
    let second = root.path().join("second.conf");
    let layout = Layout {
        profile: Profile::Production,
        config_dir: root.path().into(),
        settings: root.path().join("core-settings"),
        state_dir: root.path().into(),
        cache_dir: root.path().into(),
        legacy_configs: vec![first.clone(), second.clone()],
    };
    assert_eq!(layout.existing_legacy(), None);
    std::fs::create_dir(&first).unwrap();
    std::fs::write(&second, "x").unwrap();
    assert_eq!(layout.existing_legacy(), Some(second.as_path()), "a directory is not a configuration");
    std::fs::remove_dir(&first).unwrap();
    std::fs::write(&first, "x").unwrap();
    assert_eq!(layout.existing_legacy(), Some(first.as_path()));
}

#[test]
fn default_clips_follow_the_0_3_rule() {
    let videos = tempfile::tempdir().unwrap();
    assert_eq!(legacy_default_clips(videos.path()), videos.path().join("Shadowless"));
    std::fs::create_dir(videos.path().join("Captail")).unwrap();
    assert_eq!(legacy_default_clips(videos.path()), videos.path().join("Captail"));
    std::fs::create_dir(videos.path().join("Shadowless")).unwrap();
    assert_eq!(legacy_default_clips(videos.path()), videos.path().join("Shadowless"));
}

#[cfg(unix)]
#[test]
fn production_serve_defaults_leave_clips_creation_to_startup() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let h = home.path().to_str().unwrap().to_owned();
    let vars = env(&[("HOME", &h)]);
    let videos = home.path().join("Videos");
    assert_eq!(serve_defaults(&resolve(Profile::Development, &vars).unwrap(), Some(&videos)).unwrap(), None);
    assert!(!videos.exists(), "development creates nothing");

    let layout = resolve(Profile::Production, &vars).unwrap();
    // An existing 0.3 folder keeps its permissions; only the token directory is private.
    std::fs::create_dir_all(videos.join("Shadowless")).unwrap();
    std::fs::set_permissions(videos.join("Shadowless"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::create_dir_all(home.path().join(".config/Shadowless")).unwrap();
    std::fs::write(home.path().join(".config/Shadowless/Shadowless.conf"), "[General]\n").unwrap();
    let defaults = serve_defaults(&layout, Some(&videos)).unwrap().unwrap();
    assert_eq!(defaults.clips, videos.join("Shadowless"));
    assert_eq!(std::fs::metadata(&defaults.clips).unwrap().permissions().mode() & 0o777, 0o755);
    assert_eq!(std::fs::metadata(&defaults.tokens).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(layout.existing_legacy(), Some(home.path().join(".config/Shadowless/Shadowless.conf").as_path()));
    assert!(serve_defaults(&layout, Some(&videos)).is_ok(), "idempotent");

    // A fresh user without 0.3: selection alone does not create the default folder.
    let fresh = tempfile::tempdir().unwrap();
    let f = fresh.path().to_str().unwrap().to_owned();
    let layout = resolve(Profile::Production, &env(&[("HOME", &f)])).unwrap();
    let defaults = serve_defaults(&layout, Some(&fresh.path().join("Videos"))).unwrap().unwrap();
    assert!(!defaults.clips.exists() && layout.existing_legacy().is_none());
}
