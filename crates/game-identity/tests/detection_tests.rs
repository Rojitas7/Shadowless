use shadowless_game_identity::platform::{
    LinuxProcProvider, ProcessFactProvider, WindowsProcessProvider,
};
use shadowless_game_identity::{
    Confidence, ManualOverride, ProcessFacts, Provenance, Resolver, RuntimeKind, StickySession,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn env_map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn resolves_steam_native_via_env() {
    let mut resolver = Resolver::default();
    resolver.steam_titles.insert(730, "Counter-Strike 2".into());

    let proc = ProcessFacts {
        pid: 4001,
        exe_name: Some("cs2".into()),
        exe_path: Some("/home/u/.local/share/Steam/steamapps/common/Counter-Strike Global Offensive/game/bin/linuxsteamrt64/cs2".into()),
        env: env_map(&[("SteamAppId", "730")]),
        is_active_window: true,
        ..Default::default()
    };

    let id = resolver.resolve_chain(&[proc]);
    assert_eq!(id.id, "steam:730");
    assert_eq!(id.display_name, "Counter-Strike 2");
    assert_eq!(id.steam_app_id, Some(730));
    assert_eq!(id.confidence, Confidence::High);
    assert_eq!(id.provenance, Provenance::SteamEnv);
    assert_eq!(id.capture_context.runtime, RuntimeKind::Native);
}

#[test]
fn resolves_steam_proton_via_reaper_and_compatdata() {
    let resolver = Resolver::default();

    let game = ProcessFacts {
        pid: 5100,
        ppid: Some(5050),
        exe_name: Some("wine64-preloader".into()),
        cmdline: vec![
            "C:\\Program Files\\Game\\EldenRing.exe".into(),
        ],
        env: env_map(&[(
            "STEAM_COMPAT_DATA_PATH",
            "/home/u/.local/share/Steam/steamapps/compatdata/1245620",
        )]),
        cwd: Some("/home/u/.local/share/Steam/steamapps/common/ELDEN RING/Game".into()),
        is_active_window: true,
        ..Default::default()
    };
    let pv = ProcessFacts {
        pid: 5050,
        ppid: Some(5000),
        exe_name: Some("pressure-vessel".into()),
        ..Default::default()
    };
    let reaper = ProcessFacts {
        pid: 5000,
        ppid: Some(1000),
        exe_name: Some("reaper".into()),
        env: env_map(&[("SteamAppId", "1245620")]),
        ..Default::default()
    };

    let id = resolver.resolve_chain(&[game, pv, reaper]);
    assert_eq!(id.id, "steam:1245620");
    assert_eq!(id.display_name, "ELDEN RING");
    assert_eq!(id.steam_app_id, Some(1245620));
    assert_eq!(id.confidence, Confidence::High);
    assert_eq!(id.provenance, Provenance::ProcessTree);
    assert_eq!(id.capture_context.runtime, RuntimeKind::Proton);
}

#[test]
fn resolves_sober_to_roblox() {
    let resolver = Resolver::default();
    let sober = ProcessFacts {
        pid: 6001,
        exe_name: Some("sober".into()),
        flatpak_id: Some("org.vinegarhq.Sober".into()),
        is_active_window: true,
        ..Default::default()
    };

    let id = resolver.resolve_chain(&[sober]);
    assert_eq!(id.id, "roblox:sober");
    assert_eq!(id.display_name, "Roblox");
    assert_eq!(id.confidence, Confidence::High);
    assert_eq!(id.provenance, Provenance::KnownRule);
    assert_eq!(id.capture_context.runtime, RuntimeKind::Flatpak);
}

#[test]
fn resolves_fnf_variants() {
    let resolver = Resolver::default();

    let psych = ProcessFacts {
        pid: 7001,
        exe_name: Some("PsychEngine".into()),
        ..Default::default()
    };
    assert_eq!(resolver.resolve_chain(&[psych]).id, "native:fnf-psych");

    let codename = ProcessFacts {
        pid: 7002,
        exe_name: Some("CodenameEngine.exe".into()),
        ..Default::default()
    };
    assert_eq!(resolver.resolve_chain(&[codename]).id, "native:fnf-codename");

    let vslice = ProcessFacts {
        pid: 7003,
        exe_name: Some("Funkin.exe".into()),
        ..Default::default()
    };
    assert_eq!(resolver.resolve_chain(&[vslice]).id, "native:fnf-vslice");
}

#[test]
fn resolves_generic_flatpak_and_filters_launchers() {
    let resolver = Resolver::default();

    let fp = ProcessFacts {
        pid: 8001,
        exe_name: Some("minecraft-launcher".into()),
        flatpak_id: Some("org.prismlauncher.PrismLauncher".into()),
        ..Default::default()
    };
    let id = resolver.resolve_chain(&[fp]);
    assert_eq!(id.id, "flatpak:org.prismlauncher.PrismLauncher");
    assert_eq!(id.display_name, "PrismLauncher");
    assert_eq!(id.provenance, Provenance::FlatpakId);

    let steam_client = ProcessFacts {
        pid: 8002,
        exe_name: Some("steamwebhelper".into()),
        ..Default::default()
    };
    let launcher_id = resolver.resolve_chain(&[steam_client]);
    assert!(launcher_id.is_desktop());
    assert_eq!(launcher_id.confidence, Confidence::Unknown);
}

#[test]
fn manual_override_wins_over_steam() {
    let mut resolver = Resolver::default();
    resolver.overrides.push(ManualOverride {
        match_steam_app_id: Some(730),
        match_flatpak_id: None,
        match_exe_name: None,
        id: "custom:cs2-scrim".into(),
        display_name: "CS2 Scrims".into(),
        steam_app_id: Some(730),
    });

    let proc = ProcessFacts {
        pid: 4001,
        exe_name: Some("cs2".into()),
        env: env_map(&[("SteamAppId", "730")]),
        ..Default::default()
    };
    let id = resolver.resolve_chain(&[proc]);
    assert_eq!(id.id, "custom:cs2-scrim");
    assert_eq!(id.display_name, "CS2 Scrims");
    assert_eq!(id.confidence, Confidence::ManualOverride);
    assert_eq!(id.provenance, Provenance::ManualOverride);
}

#[test]
fn sticky_session_survives_alt_tab_and_expires_after_grace_or_exit() {
    let resolver = Resolver::default();
    let mut sticky = StickySession::new(15_000);

    let game = resolver.resolve_chain(&[ProcessFacts {
        pid: 9001,
        exe_name: Some("cs2".into()),
        env: env_map(&[("SteamAppId", "730")]),
        is_active_window: true,
        ..Default::default()
    }]);
    let desktop = resolver.resolve_chain(&[ProcessFacts {
        pid: 100,
        exe_name: Some("plasmashell".into()),
        is_active_window: true,
        ..Default::default()
    }]);

    let t0 = sticky.update(game.clone(), 1_000, |_| true);
    assert_eq!(t0.id, "steam:730");

    // Alt+Tab to desktop within grace window while game PID is alive.
    let t1 = sticky.update(desktop.clone(), 10_000, |pid| pid == 9001);
    assert_eq!(t1.id, "steam:730");
    assert!(!t1.capture_context.active_window);

    // Past grace window -> falls back to desktop.
    let t2 = sticky.update(desktop.clone(), 20_000, |pid| pid == 9001);
    assert!(t2.is_desktop());

    // Re-latch, then game PID exits -> immediately clears latch.
    let _ = sticky.update(game, 21_000, |_| true);
    let t3 = sticky.update(desktop, 22_000, |_| false);
    assert!(t3.is_desktop());
}

#[test]
fn separates_active_app_and_audio_emitting_apps() {
    let mut resolver = Resolver::default();
    resolver.steam_titles.insert(1245620, "ELDEN RING".into());

    let active_chain = vec![ProcessFacts {
        pid: 5100,
        exe_name: Some("wine64-preloader".into()),
        env: env_map(&[("SteamAppId", "1245620")]),
        is_active_window: true,
        ..Default::default()
    }];
    let discord_audio = vec![ProcessFacts {
        pid: 6200,
        exe_name: Some("Discord".into()),
        flatpak_id: Some("com.discordapp.Discord".into()),
        ..Default::default()
    }];
    let game_audio = active_chain.clone();

    let snap = resolver.resolve_snapshot(
        &active_chain,
        &[
            (Some("Discord".into()), discord_audio),
            (Some("wine64-preloader".into()), game_audio),
        ],
    );

    assert_eq!(snap.active_app.id, "steam:1245620");
    assert_eq!(snap.audio_emitting_apps.len(), 2);
    assert_eq!(
        snap.audio_emitting_apps[0].identity.id,
        "flatpak:com.discordapp.Discord"
    );
    assert_eq!(snap.audio_emitting_apps[1].identity.id, "steam:1245620");
}

#[test]
fn linux_proc_provider_reads_synthetic_proc_and_filters_secrets() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root: PathBuf = std::env::temp_dir().join(format!("shadowless_proc_test_{unique}"));
    let pid_dir = root.join("4242");
    fs::create_dir_all(&pid_dir).unwrap();

    fs::write(pid_dir.join("stat"), "4242 (cs2) S 1000 1000 1000 0 -1\n").unwrap();
    fs::write(pid_dir.join("cmdline"), b"/opt/cs2\0-vulkan\0").unwrap();
    fs::write(
        pid_dir.join("environ"),
        b"SteamAppId=730\0AWS_SECRET_ACCESS_KEY=do_not_read\0FLATPAK_ID=org.example.Game\0",
    )
    .unwrap();

    let provider = LinuxProcProvider::new(&root);
    assert!(provider.is_pid_alive(4242));
    assert!(!provider.is_pid_alive(9999));

    let facts = provider.read_process_facts(4242).expect("facts");
    assert_eq!(facts.pid, 4242);
    assert_eq!(facts.ppid, Some(1000));
    assert_eq!(facts.exe_name.as_deref(), Some("cs2"));
    assert_eq!(facts.cmdline, vec!["/opt/cs2", "-vulkan"]);
    assert_eq!(facts.env.get("SteamAppId").map(String::as_str), Some("730"));
    assert!(!facts.env.contains_key("AWS_SECRET_ACCESS_KEY"));
    assert_eq!(facts.flatpak_id.as_deref(), Some("org.example.Game"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn windows_provider_stub_is_safe_noop() {
    let win = WindowsProcessProvider;
    assert!(!win.is_pid_alive(1234));
    assert!(win.read_process_facts(1234).is_none());
}
