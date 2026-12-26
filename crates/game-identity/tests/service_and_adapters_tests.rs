use shadowless_game_identity::cache::{IdentityCache, ProcessKey};
use shadowless_game_identity::platform::{LinuxProcProvider, ProcessFactProvider};
use shadowless_game_identity::service::{DetectionService, ServiceConfig};
use shadowless_game_identity::steam::{
    discover_steam_roots, load_steam_titles_from_roots, parse_app_manifest_acf,
    parse_library_folders_vdf,
};
use shadowless_game_identity::window::{
    ActiveWindowAdapter, ActiveWindowInfo, HyprlandAdapter, HyprlandEvent, WaylandGenericStub,
    WindowsWindowStub, X11WindowStub,
};
use shadowless_game_identity::{
    Confidence, GameIdentity, ProcessFacts, Provenance, Resolver, RuntimeKind,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

fn unique_temp_dir(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("{prefix}_{nanos}_{seq}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn env_map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn identity_cache_respects_ttl_and_pid_reuse() {
    let mut cache = IdentityCache::new(5_000, 2);
    let id1 = GameIdentity {
        id: "steam:730".into(),
        display_name: "Counter-Strike 2".into(),
        steam_app_id: Some(730),
        confidence: Confidence::High,
        provenance: Provenance::SteamEnv,
        capture_context: shadowless_game_identity::CaptureContext {
            pid: Some(42),
            exe_name: Some("cs2".into()),
            runtime: RuntimeKind::Native,
            active_window: true,
        },
    };

    let k1 = ProcessKey { pid: 42, start_time: 1000 };
    cache.insert(k1, id1.clone(), 10_000);

    // Hit within TTL.
    assert_eq!(cache.get(k1, 14_000).as_ref(), Some(&id1));

    // PID reuse (different start_time) -> miss and evict.
    let k_reused = ProcessKey { pid: 42, start_time: 2000 };
    assert!(cache.get(k_reused, 14_500).is_none());
    assert!(cache.is_empty());

    // Re-insert and expire TTL.
    cache.insert(k1, id1, 10_000);
    assert!(cache.get(k1, 15_001).is_none());
    assert!(cache.is_empty());
}

#[test]
fn steam_vdf_acf_parsing_and_flatpak_root_discovery() {
    let home = unique_temp_dir("shadowless_steam_home");
    let native_root = home.join(".local/share/Steam");
    let flatpak_root = home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam");
    let extra_lib = home.join("Games/SteamLibrary");

    fs::create_dir_all(native_root.join("steamapps")).unwrap();
    fs::create_dir_all(flatpak_root.join("steamapps")).unwrap();
    fs::create_dir_all(extra_lib.join("steamapps")).unwrap();

    let vdf = format!(
        r#""libraryfolders"
{{
    "0"
    {{
        "path"		"{}"
    }}
    "1"
    {{
        "path"		"{}"
    }}
}}"#,
        native_root.display(),
        extra_lib.display()
    );
    fs::write(native_root.join("steamapps/libraryfolders.vdf"), &vdf).unwrap();

    let acf_cs2 = r#""AppState"
{
    "appid"		"730"
    "name"		"Counter-Strike 2"
}"#;
    let acf_er = r#""AppState"
{
    "appid"		"1245620"
    "name"		"ELDEN RING"
}"#;
    fs::write(native_root.join("steamapps/appmanifest_730.acf"), acf_cs2).unwrap();
    fs::write(extra_lib.join("steamapps/appmanifest_1245620.acf"), acf_er).unwrap();

    let parsed_libs = parse_library_folders_vdf(&vdf);
    assert_eq!(parsed_libs.len(), 2);
    assert_eq!(parse_app_manifest_acf(acf_cs2), Some((730, "Counter-Strike 2".into())));

    let roots = discover_steam_roots(&home);
    assert_eq!(roots.len(), 2);

    let titles = load_steam_titles_from_roots(&roots);
    assert_eq!(titles.get(&730).map(String::as_str), Some("Counter-Strike 2"));
    assert_eq!(titles.get(&1245620).map(String::as_str), Some("ELDEN RING"));

    let _ = fs::remove_dir_all(&home);
}

#[test]
fn resolves_osu_prism_minecraft_and_fnf_wine() {
    let resolver = Resolver::default();

    // osu!stable under Wine
    let osu_stable = ProcessFacts {
        pid: 1001,
        exe_name: Some("osu!.exe".into()),
        env: env_map(&[("WINEPREFIX", "/home/u/.wine-osu")]),
        ..Default::default()
    };
    let id = resolver.resolve_chain(&[osu_stable]);
    assert_eq!(id.id, "osu:stable");
    assert_eq!(id.display_name, "osu!");
    assert_eq!(id.capture_context.runtime, RuntimeKind::Wine);
    assert_eq!(id.confidence, Confidence::High);

    // osu!lazer via AppImage
    let osu_lazer_appimage = ProcessFacts {
        pid: 1002,
        exe_name: Some("osu!".into()),
        exe_path: Some("/home/u/Applications/osu.AppImage".into()),
        ..Default::default()
    };
    let id = resolver.resolve_chain(&[osu_lazer_appimage]);
    assert_eq!(id.id, "osu:lazer");
    assert_eq!(id.display_name, "osu!lazer");
    assert_eq!(id.capture_context.runtime, RuntimeKind::Native);

    // osu!lazer via Flatpak
    let osu_lazer_fp = ProcessFacts {
        pid: 1003,
        exe_name: Some("osu!".into()),
        flatpak_id: Some("sh.ppy.osu".into()),
        ..Default::default()
    };
    let id = resolver.resolve_chain(&[osu_lazer_fp]);
    assert_eq!(id.id, "osu:lazer");
    assert_eq!(id.capture_context.runtime, RuntimeKind::Flatpak);

    // Minecraft via Prism Launcher (java child with Prism instance path)
    let mc_java = ProcessFacts {
        pid: 2001,
        ppid: Some(2000),
        exe_name: Some("java".into()),
        cwd: Some("/home/u/.local/share/PrismLauncher/instances/1.21.4/.minecraft".into()),
        cmdline: vec![
            "/usr/lib/jvm/java-21/bin/java".into(),
            "net.minecraft.client.main.Main".into(),
        ],
        ..Default::default()
    };
    let prism_parent = ProcessFacts {
        pid: 2000,
        exe_name: Some("prismlauncher".into()),
        ..Default::default()
    };
    let id = resolver.resolve_chain(&[mc_java, prism_parent]);
    assert_eq!(id.id, "minecraft:prism");
    assert_eq!(id.display_name, "Minecraft");
    assert_eq!(id.confidence, Confidence::High);

    // FNF Kade Engine under Wine
    let fnf_kade_wine = ProcessFacts {
        pid: 3001,
        exe_name: Some("KadeEngine.exe".into()),
        env: env_map(&[("WINEPREFIX", "/home/u/.wine")]),
        ..Default::default()
    };
    let id = resolver.resolve_chain(&[fnf_kade_wine]);
    assert_eq!(id.id, "native:fnf-kade");
    assert_eq!(id.capture_context.runtime, RuntimeKind::Wine);

    // Native Linux game fallback
    let native_game = ProcessFacts {
        pid: 3002,
        exe_name: Some("Celeste.bin.x86_64".into()),
        is_active_window: true,
        ..Default::default()
    };
    let id = resolver.resolve_chain(&[native_game]);
    assert_eq!(id.id, "native:celeste-bin-x86-64");
    assert_eq!(id.capture_context.runtime, RuntimeKind::Native);
}

#[test]
fn detection_service_latching_hysteresis_and_unknown_stability() {
    let mut resolver = Resolver::default();
    resolver.steam_titles.insert(730, "Counter-Strike 2".into());
    resolver.steam_titles.insert(1245620, "ELDEN RING".into());

    let mut svc = DetectionService::new(
        resolver.clone(),
        ServiceConfig {
            switch_hysteresis_ms: 3_000,
            ..Default::default()
        },
    );

    let cs2 = resolver.resolve_chain(&[ProcessFacts {
        pid: 100,
        exe_name: Some("cs2".into()),
        env: env_map(&[("SteamAppId", "730")]),
        is_active_window: true,
        ..Default::default()
    }]);
    let elden = resolver.resolve_chain(&[ProcessFacts {
        pid: 200,
        exe_name: Some("EldenRing.exe".into()),
        env: env_map(&[("SteamAppId", "1245620")]),
        is_active_window: true,
        ..Default::default()
    }]);
    let desktop = GameIdentity::desktop(Some(10), Some("plasmashell".into()), true);

    // Unknown stays Unknown while recording if no game was recognised.
    svc.start_recording();
    assert!(svc.update_capture_latch(&desktop, 1_000).is_desktop());

    // First recognised game latches immediately.
    assert_eq!(svc.update_capture_latch(&cs2, 2_000).id, "steam:730");

    // Ordinary Alt+Tab to non-game app does NOT relabel capture_identity.
    let kept = svc.update_capture_latch(&desktop, 50_000);
    assert_eq!(kept.id, "steam:730");
    assert!(!kept.capture_context.active_window);

    // Switching to another recognised game requires hysteresis (3000ms).
    assert_eq!(svc.update_capture_latch(&elden, 60_000).id, "steam:730");
    assert_eq!(svc.update_capture_latch(&elden, 62_000).id, "steam:730");
    assert_eq!(svc.update_capture_latch(&elden, 63_000).id, "steam:1245620");
}

#[test]
fn hyprland_event_parsing_socket_roundtrip_and_stubs() {
    assert_eq!(
        HyprlandAdapter::parse_event_line("activewindowv2>>55a1b2c3\n"),
        Some(HyprlandEvent::ActiveWindowV2 {
            address: "55a1b2c3".into()
        })
    );
    assert_eq!(
        HyprlandAdapter::parse_event_line("activewindow>>cs2,Counter-Strike 2\n"),
        Some(HyprlandEvent::ActiveWindow {
            class: "cs2".into(),
            title: "Counter-Strike 2".into()
        })
    );

    let json = r#"{"address": "0x55a1b2c3", "pid": 4242, "class": "cs2", "title": "Counter-Strike 2"}"#;
    let info = HyprlandAdapter::parse_activewindow_json(json).expect("parsed");
    assert_eq!(info.pid, Some(4242));
    assert_eq!(info.address.as_deref(), Some("0x55a1b2c3"));
    assert_eq!(info.class.as_deref(), Some("cs2"));

    // Stubs clearly report unimplemented and return None.
    assert_eq!(WaylandGenericStub.adapter_name(), "wayland-unimplemented");
    assert!(WaylandGenericStub.active_window().is_none());
    assert_eq!(X11WindowStub.adapter_name(), "x11-unimplemented");
    assert!(X11WindowStub.active_window().is_none());
    assert_eq!(WindowsWindowStub.adapter_name(), "windows-unimplemented");
    assert!(WindowsWindowStub.active_window().is_none());

    // Local Unix socket round-trip test for HyprlandAdapter.
    #[cfg(unix)]
    {
        use std::io::{Read, Write};
        use std::os::unix::net::UnixListener;
        use std::thread;

        let dir = unique_temp_dir("shadowless_hypr_sock");
        let cmd_sock = dir.join(".socket.sock");
        let evt_sock = dir.join(".socket2.sock");

        let cmd_listener = UnixListener::bind(&cmd_sock).unwrap();
        let evt_listener = UnixListener::bind(&evt_sock).unwrap();

        let cmd_thread = thread::spawn(move || {
            if let Ok((mut stream, _)) = cmd_listener.accept() {
                let mut req = [0u8; 64];
                let _ = stream.read(&mut req);
                let _ = stream.write_all(
                    br#"{"address":"0x55a1b2c3","pid":4242,"class":"cs2","title":"CS2"}"#,
                );
            }
        });
        let evt_thread = thread::spawn(move || {
            if let Ok((mut stream, _)) = evt_listener.accept() {
                let _ = stream.write_all(b"activewindowv2>>55a1b2c3\n");
            }
        });

        let adapter = HyprlandAdapter::from_dir(&dir);
        let resolved = adapter.next_event_window().expect("event window");
        assert_eq!(resolved.pid, Some(4242));
        assert_eq!(resolved.class.as_deref(), Some("cs2"));

        let _ = cmd_thread.join();
        let _ = evt_thread.join();
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn linux_proc_stat_parses_start_time_and_service_tick_uses_cache() {
    let root = unique_temp_dir("shadowless_proc_starttime");
    let pid_dir = root.join("7777");
    fs::create_dir_all(&pid_dir).unwrap();
    // 22 fields: pid (comm) state ppid pgrp session tty_nr tpgid flags minflt cminflt majflt cmajflt utime stime cutime cstime priority nice num_threads itrealvalue starttime
    fs::write(
        pid_dir.join("stat"),
        "7777 (cs2) S 1000 1000 1000 0 -1 4194304 0 0 0 0 0 0 0 0 20 0 1 0 987654\n",
    )
    .unwrap();
    fs::write(pid_dir.join("environ"), b"SteamAppId=730\0").unwrap();

    let provider = LinuxProcProvider::new(&root);
    let facts = provider.read_process_facts(7777).expect("facts");
    assert_eq!(facts.start_time, Some(987654));

    let mut resolver = Resolver::default();
    resolver.steam_titles.insert(730, "Counter-Strike 2".into());
    let mut svc = DetectionService::new(resolver, ServiceConfig::default());
    svc.start_recording();

    let win = ActiveWindowInfo {
        pid: Some(7777),
        address: Some("0x1".into()),
        class: Some("cs2".into()),
        title: Some("Counter-Strike 2".into()),
    };
    let ctx = svc.tick(&provider, Some(&win), &[(7777, Some("cs2".into()))], 1_000);
    assert_eq!(ctx.capture_identity.id, "steam:730");
    assert_eq!(ctx.active_app.id, "steam:730");
    assert_eq!(ctx.audio_emitting_apps.len(), 1);
    assert_eq!(svc.cache.len(), 1);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn offline_catalog_validates_schema_disambiguates_collisions_and_falls_back_safely() {
    use shadowless_game_identity::catalog::OfflineCatalog;

    let dir = tempfile::tempdir().unwrap();
    let corrupt = dir.path().join("corrupt.json");
    let good = dir.path().join("good.json");
    fs::write(&corrupt, b"{not valid json").unwrap();
    fs::write(
        &good,
        br#"{
            "source": "test",
            "revision": "1",
            "games": [
                {"n": "Hollow Knight", "e": ["hollow_knight.exe"]},
                {"n": "Alpha Quest", "e": ["game.exe", "alpha/bin/game.exe"]},
                {"n": "Beta Quest", "e": ["game.exe"]}
            ]
        }"#,
    )
    .unwrap();

    // Corrupt primary falls back to valid secondary without error.
    let cat = OfflineCatalog::load_with_fallback(&[corrupt.as_path(), good.as_path()]);
    assert_eq!(cat.game_count(), 3);

    // Unique executable matches directly.
    let hk = ProcessFacts {
        pid: 10,
        exe_name: Some("hollow_knight.exe".into()),
        exe_path: Some(r"C:\Games\Hollow Knight\hollow_knight.exe".into()),
        ..Default::default()
    };
    let hit = cat.lookup(&hk).expect("hollow knight");
    assert_eq!(hit.display_name, "Hollow Knight");

    // Multi-segment suffix wins over generic `game.exe`.
    let alpha = ProcessFacts {
        pid: 11,
        exe_name: Some("game.exe".into()),
        exe_path: Some(r"D:\Games\alpha\bin\game.exe".into()),
        ..Default::default()
    };
    let hit = cat.lookup(&alpha).expect("alpha suffix");
    assert_eq!(hit.display_name, "Alpha Quest");
    assert!(hit.path_specific);

    // Ambiguous generic `game.exe` without matching folder does not guess blindly.
    let ambig = ProcessFacts {
        pid: 12,
        exe_name: Some("game.exe".into()),
        exe_path: Some(r"D:\Random\game.exe".into()),
        ..Default::default()
    };
    assert!(cat.lookup(&ambig).is_none());

    // Missing/corrupt-only falls back safely to empty catalog.
    let empty = OfflineCatalog::load_with_fallback(&[corrupt.as_path(), &dir.path().join("missing.json")]);
    assert!(empty.is_empty());

    // Also verifies real bundled GameCatalog.json parses cleanly.
    let bundled = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/GameCatalog.json");
    if bundled.is_file() {
        let real = OfflineCatalog::load_with_fallback(&[bundled.as_path()]);
        assert!(real.game_count() > 5000, "expected >5000 games, got {}", real.game_count());
    }
}

#[test]
fn extensible_fnf_profiles_and_sober_log_adapter() {
    use shadowless_game_identity::profiles::{load_fnf_profiles, SoberAdapter};

    let dir = tempfile::tempdir().unwrap();
    let prof_path = dir.path().join("fnf_profiles.json");
    fs::write(
        &prof_path,
        br#"[{"id":"native:fnf-custom","display_name":"FNF Custom Engine","tokens":["customfnf"]}]"#,
    )
    .unwrap();

    let mut resolver = Resolver::default();
    resolver.fnf_profiles = load_fnf_profiles(Some(&prof_path));
    let custom = ProcessFacts {
        pid: 20,
        exe_name: Some("CustomFnf.exe".into()),
        ..Default::default()
    };
    let id = resolver.resolve_chain(&[custom]);
    assert_eq!(id.id, "native:fnf-custom");
    assert_eq!(id.display_name, "FNF Custom Engine");

    // Sober log adapter extracts placeId locally without failing if absent.
    let logs = dir.path().join("sober_logs");
    fs::create_dir_all(&logs).unwrap();
    fs::write(logs.join("latest.log"), "INFO joining placeId=123456789\n").unwrap();
    let sober = SoberAdapter::with_log_dir(&logs);
    let sober_facts = ProcessFacts {
        pid: 21,
        flatpak_id: Some("org.vinegarhq.Sober".into()),
        ..Default::default()
    };
    let sid = sober.resolve(&[sober_facts]).expect("sober");
    assert_eq!(sid.display_name, "Roblox");
    assert_eq!(sid.place_id, Some(123456789));
}

#[test]
fn x11_xprop_output_parses_active_window_pid_class_and_title() {
    use shadowless_game_identity::window::X11ActiveWindowAdapter;

    let win_id = X11ActiveWindowAdapter::parse_xprop_active_window_id(
        "_NET_ACTIVE_WINDOW(WINDOW): window id # 0x3a00007\n",
    )
    .expect("win id");
    assert_eq!(win_id, "0x3a00007");

    let info = X11ActiveWindowAdapter::parse_xprop_window_details(
        "_NET_WM_PID(CARDINAL) = 5150\nWM_CLASS(STRING) = \"cs2\", \"cs2\"\n_NET_WM_NAME(UTF8_STRING) = \"Counter-Strike 2\"\n",
        win_id,
    )
    .expect("details");
    assert_eq!(info.pid, Some(5150));
    assert_eq!(info.class.as_deref(), Some("cs2"));
    assert_eq!(info.title.as_deref(), Some("Counter-Strike 2"));
}
