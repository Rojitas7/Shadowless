//! Portable game and application identity resolution core.
//!
//! Pure logic: inputs are `ProcessFacts` snapshots (target process + ancestors),
//! outputs are `GameIdentity` with confidence, provenance, and capture context.
//! Active-app identity and audio-emitting-app identity are resolved separately.

pub mod cache;
pub mod catalog;
pub mod platform;
pub mod profiles;
pub mod service;
pub mod steam;
pub mod window;

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confidence {
    Unknown = 0,
    Low = 1,
    Medium = 2,
    High = 3,
    ManualOverride = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provenance {
    ManualOverride,
    SteamEnv,
    SteamCompatdata,
    SteamInstallPath,
    FlatpakId,
    KnownRule,
    OfflineCatalog,
    ProcessTree,
    WindowSignal,
    Fallback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeKind {
    Native,
    Proton,
    Wine,
    Flatpak,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureContext {
    pub pid: Option<u32>,
    pub exe_name: Option<String>,
    pub runtime: RuntimeKind,
    pub active_window: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameIdentity {
    pub id: String,
    pub display_name: String,
    pub steam_app_id: Option<u32>,
    pub confidence: Confidence,
    pub provenance: Provenance,
    pub capture_context: CaptureContext,
}

impl GameIdentity {
    pub fn desktop(pid: Option<u32>, exe_name: Option<String>, active_window: bool) -> Self {
        Self {
            id: "unknown:desktop".to_owned(),
            display_name: "Desktop".to_owned(),
            steam_app_id: None,
            confidence: Confidence::Unknown,
            provenance: Provenance::Fallback,
            capture_context: CaptureContext {
                pid,
                exe_name,
                runtime: RuntimeKind::Unknown,
                active_window,
            },
        }
    }

    pub fn is_desktop(&self) -> bool {
        self.id == "unknown:desktop"
    }
}

/// Pure, platform-neutral snapshot of a single process's observable facts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcessFacts {
    pub pid: u32,
    pub ppid: Option<u32>,
    pub start_time: Option<u64>,
    pub exe_name: Option<String>,
    pub exe_path: Option<String>,
    pub cmdline: Vec<String>,
    pub cwd: Option<String>,
    pub env: BTreeMap<String, String>,
    pub flatpak_id: Option<String>,
    /// Local-only disambiguation hint; never uploaded.
    pub window_title: Option<String>,
    pub window_class: Option<String>,
    pub is_active_window: bool,
}

/// Separate identity slot for an audio-emitting process / PipeWire node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioAppIdentity {
    pub pid: u32,
    pub node_name: Option<String>,
    pub identity: GameIdentity,
}

/// Combined detection output keeping active-app and audio-emitting-app separate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectionSnapshot {
    pub active_app: GameIdentity,
    pub audio_emitting_apps: Vec<AudioAppIdentity>,
}

/// User-configured manual override rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualOverride {
    pub match_steam_app_id: Option<u32>,
    pub match_flatpak_id: Option<String>,
    pub match_exe_name: Option<String>,
    pub id: String,
    pub display_name: String,
    pub steam_app_id: Option<u32>,
}

impl ManualOverride {
    fn matches(&self, target: &ProcessFacts, steam_app_id: Option<u32>) -> bool {
        if let Some(expected) = self.match_steam_app_id {
            if steam_app_id == Some(expected) {
                return true;
            }
        }
        if let Some(expected) = self.match_flatpak_id.as_deref() {
            if target
                .flatpak_id
                .as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case(expected))
            {
                return true;
            }
        }
        if let Some(expected) = self.match_exe_name.as_deref() {
            if target
                .exe_name
                .as_deref()
                .is_some_and(|exe| exe.eq_ignore_ascii_case(expected))
            {
                return true;
            }
        }
        false
    }
}

/// Pure resolver holding optional manual overrides, Steam AppID -> title map,
/// offline game catalog, extensible FNF profiles, and dedicated Sober adapter.
#[derive(Debug, Clone)]
pub struct Resolver {
    pub overrides: Vec<ManualOverride>,
    pub steam_titles: BTreeMap<u32, String>,
    pub catalog: catalog::OfflineCatalog,
    pub fnf_profiles: Vec<profiles::FnfProfile>,
    pub sober: profiles::SoberAdapter,
}

impl Default for Resolver {
    fn default() -> Self {
        Self {
            overrides: Vec::new(),
            steam_titles: BTreeMap::new(),
            catalog: catalog::OfflineCatalog::default(),
            fnf_profiles: profiles::default_fnf_profiles(),
            sober: profiles::SoberAdapter::default(),
        }
    }
}

impl Resolver {
    /// Resolve a target process given its ancestor chain (`chain[0]` is the target,
    /// followed by parent, grandparent, ...).
    pub fn resolve_chain(&self, chain: &[ProcessFacts]) -> GameIdentity {
        let Some(target) = chain.first() else {
            return GameIdentity::desktop(None, None, false);
        };

        let runtime = detect_runtime(chain);
        let steam_env_id = find_steam_env_id(chain);
        let compatdata_id = find_compatdata_app_id(chain);
        let window_steam_id = find_steam_window_class_id(chain);
        let resolved_steam_id = steam_env_id.or(compatdata_id).or(window_steam_id);

        // 1. Manual override always wins.
        for ov in &self.overrides {
            if ov.matches(target, resolved_steam_id) {
                return GameIdentity {
                    id: ov.id.clone(),
                    display_name: ov.display_name.clone(),
                    steam_app_id: ov.steam_app_id.or(resolved_steam_id),
                    confidence: Confidence::ManualOverride,
                    provenance: Provenance::ManualOverride,
                    capture_context: CaptureContext {
                        pid: Some(target.pid),
                        exe_name: target.exe_name.clone(),
                        runtime,
                        active_window: target.is_active_window,
                    },
                };
            }
        }

        // 2. Launchers (always) and common desktop/system apps (when focused as active window)
        // are filtered to Desktop fallback. Audio-emitting non-active apps (e.g. Discord Flatpak)
        // keep their app identity for audio routing.
        if is_launcher(target) || (target.is_active_window && is_desktop_app(target)) {
            return GameIdentity::desktop(
                Some(target.pid),
                target.exe_name.clone(),
                target.is_active_window,
            );
        }

        // 3. Dedicated Sober -> Roblox adapter (with optional local log inspection).
        if let Some(sober_id) = self.sober.resolve(chain) {
            return GameIdentity {
                id: sober_id.id,
                display_name: sober_id.display_name,
                steam_app_id: None,
                confidence: Confidence::High,
                provenance: Provenance::KnownRule,
                capture_context: CaptureContext {
                    pid: Some(target.pid),
                    exe_name: target.exe_name.clone(),
                    runtime: if target.flatpak_id.is_some() {
                        RuntimeKind::Flatpak
                    } else {
                        runtime
                    },
                    active_window: target.is_active_window,
                },
            };
        }

        // 4. Known game rules: osu!stable (Wine), osu!lazer (AppImage/Flatpak),
        //    Minecraft via Prism Launcher, Friday Night Funkin' variants.
        if let Some((id, name, known_runtime)) = detect_osu(chain, runtime) {
            return GameIdentity {
                id: id.to_owned(),
                display_name: name.to_owned(),
                steam_app_id: None,
                confidence: Confidence::High,
                provenance: Provenance::KnownRule,
                capture_context: CaptureContext {
                    pid: Some(target.pid),
                    exe_name: target.exe_name.clone(),
                    runtime: known_runtime,
                    active_window: target.is_active_window,
                },
            };
        }

        if let Some((id, name)) = detect_minecraft(chain) {
            return GameIdentity {
                id: id.to_owned(),
                display_name: name.to_owned(),
                steam_app_id: None,
                confidence: Confidence::High,
                provenance: Provenance::KnownRule,
                capture_context: CaptureContext {
                    pid: Some(target.pid),
                    exe_name: target.exe_name.clone(),
                    runtime,
                    active_window: target.is_active_window,
                },
            };
        }

        if let Some(prof) = profiles::match_fnf_profile(&self.fnf_profiles, chain) {
            return GameIdentity {
                id: prof.id.clone(),
                display_name: prof.display_name.clone(),
                steam_app_id: resolved_steam_id,
                confidence: Confidence::High,
                provenance: Provenance::KnownRule,
                capture_context: CaptureContext {
                    pid: Some(target.pid),
                    exe_name: target.exe_name.clone(),
                    runtime,
                    active_window: target.is_active_window,
                },
            };
        }

        // 5. Steam native / Proton / Wine via env, compatdata, or Hyprland `steam_app_<id>` window class.
        if let Some(app_id) = resolved_steam_id {
            let provenance = if steam_env_id.is_some() {
                if target.env.contains_key("SteamAppId") || target.env.contains_key("SteamGameId") {
                    Provenance::SteamEnv
                } else {
                    Provenance::ProcessTree
                }
            } else if compatdata_id.is_some() {
                Provenance::SteamCompatdata
            } else {
                Provenance::WindowSignal
            };
            let display_name = self
                .steam_titles
                .get(&app_id)
                .cloned()
                .or_else(|| find_steam_install_folder(chain))
                .or_else(|| clean_exe_title(target.exe_name.as_deref()))
                .unwrap_or_else(|| format!("Steam App {app_id}"));

            return GameIdentity {
                id: format!("steam:{app_id}"),
                display_name,
                steam_app_id: Some(app_id),
                confidence: Confidence::High,
                provenance,
                capture_context: CaptureContext {
                    pid: Some(target.pid),
                    exe_name: target.exe_name.clone(),
                    runtime,
                    active_window: target.is_active_window,
                },
            };
        }

        // 6. Steam install folder without AppID.
        if let Some(folder) = find_steam_install_folder(chain) {
            return GameIdentity {
                id: format!("steam-folder:{}", slugify(&folder)),
                display_name: folder,
                steam_app_id: None,
                confidence: Confidence::Medium,
                provenance: Provenance::SteamInstallPath,
                capture_context: CaptureContext {
                    pid: Some(target.pid),
                    exe_name: target.exe_name.clone(),
                    runtime,
                    active_window: target.is_active_window,
                },
            };
        }

        // 7. Offline catalog match (`GameCatalog.json` / `detectable.json`).
        if let Some(hit) = self.catalog.lookup(target) {
            return GameIdentity {
                id: hit.id,
                display_name: hit.display_name,
                steam_app_id: None,
                confidence: if hit.path_specific {
                    Confidence::High
                } else {
                    Confidence::Medium
                },
                provenance: Provenance::OfflineCatalog,
                capture_context: CaptureContext {
                    pid: Some(target.pid),
                    exe_name: target.exe_name.clone(),
                    runtime,
                    active_window: target.is_active_window,
                },
            };
        }

        // 8. Flatpak app ID.
        if let Some(fp_id) = target.flatpak_id.as_deref().filter(|s| !s.is_empty()) {
            let display_name = fp_id
                .rsplit('.')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or(fp_id)
                .to_owned();
            return GameIdentity {
                id: format!("flatpak:{fp_id}"),
                display_name,
                steam_app_id: None,
                confidence: Confidence::High,
                provenance: Provenance::FlatpakId,
                capture_context: CaptureContext {
                    pid: Some(target.pid),
                    exe_name: target.exe_name.clone(),
                    runtime: RuntimeKind::Flatpak,
                    active_window: target.is_active_window,
                },
            };
        }

        // 8. Native executable / window signal fallback.
        if let Some(exe) = target.exe_name.as_deref().filter(|s| !s.is_empty()) {
            if is_desktop_shell(exe) {
                return GameIdentity::desktop(
                    Some(target.pid),
                    Some(exe.to_owned()),
                    target.is_active_window,
                );
            }
            let display_name = clean_exe_title(Some(exe)).unwrap_or_else(|| exe.to_owned());
            let provenance = if target.window_class.is_some() || target.window_title.is_some() {
                Provenance::WindowSignal
            } else {
                Provenance::Fallback
            };
            return GameIdentity {
                id: format!("native:{}", slugify(&display_name)),
                display_name,
                steam_app_id: None,
                confidence: Confidence::Low,
                provenance,
                capture_context: CaptureContext {
                    pid: Some(target.pid),
                    exe_name: Some(exe.to_owned()),
                    runtime,
                    active_window: target.is_active_window,
                },
            };
        }

        GameIdentity::desktop(Some(target.pid), None, target.is_active_window)
    }

    /// Resolve active app and audio-emitting apps into separate slots.
    pub fn resolve_snapshot(
        &self,
        active_chain: &[ProcessFacts],
        audio_chains: &[(Option<String>, Vec<ProcessFacts>)],
    ) -> DetectionSnapshot {
        let active_app = self.resolve_chain(active_chain);
        let audio_emitting_apps = audio_chains
            .iter()
            .filter_map(|(node_name, chain)| {
                let first = chain.first()?;
                Some(AudioAppIdentity {
                    pid: first.pid,
                    node_name: node_name.clone(),
                    identity: self.resolve_chain(chain),
                })
            })
            .collect();
        DetectionSnapshot {
            active_app,
            audio_emitting_apps,
        }
    }
}

/// Alt+Tab stability latch: retains the last confident non-desktop game while
/// focus briefly moves to desktop/launcher/browser, provided the game PID is alive.
#[derive(Debug, Clone)]
pub struct StickySession {
    grace_ms: u64,
    latched: Option<GameIdentity>,
    last_seen_ms: u64,
}

impl StickySession {
    pub fn new(grace_ms: u64) -> Self {
        Self {
            grace_ms,
            latched: None,
            last_seen_ms: 0,
        }
    }

    pub fn update(
        &mut self,
        candidate: GameIdentity,
        now_ms: u64,
        is_pid_alive: impl Fn(u32) -> bool,
    ) -> GameIdentity {
        if !candidate.is_desktop() && candidate.confidence >= Confidence::Medium {
            self.latched = Some(candidate.clone());
            self.last_seen_ms = now_ms;
            return candidate;
        }

        if let Some(latched) = &self.latched {
            let within_grace = now_ms.saturating_sub(self.last_seen_ms) <= self.grace_ms;
            let alive = latched
                .capture_context
                .pid
                .is_some_and(&is_pid_alive);
            if within_grace && alive {
                let mut kept = latched.clone();
                kept.capture_context.active_window = false;
                return kept;
            }
            self.latched = None;
        }

        candidate
    }
}

const LAUNCHERS: &[&str] = &[
    "steam",
    "steam.exe",
    "steamwebhelper",
    "steamwebhelper.exe",
    "lutris",
    "heroic",
    "prismlauncher",
    "epicgameslauncher.exe",
    "eadesktop.exe",
    "riotclientservices.exe",
];

const DESKTOP_SHELLS: &[&str] = &[
    "explorer.exe",
    "plasmashell",
    "gnome-shell",
    "hyprland",
    "sway",
    "kwin_wayland",
    "kwin_x11",
];

/// Common desktop/system applications that must never match game catalogs
/// (e.g. KDE file manager `/usr/bin/dolphin` vs Dolphin Emulator `dolphin-emu`).
const DESKTOP_APPS: &[&str] = &[
    // File managers
    "dolphin",
    "nautilus",
    "thunar",
    "nemo",
    "pcmanfm",
    "pcmanfm-qt",
    "caja",
    // Browsers
    "firefox",
    "firefox-bin",
    "chromium",
    "chrome",
    "google-chrome",
    "brave",
    "brave-browser",
    "vivaldi",
    "vivaldi-bin",
    "zen",
    "zen-bin",
    "librewolf",
    "waterfox",
    "opera",
    "msedge",
    "msedge.exe",
    // Terminals
    "alacritty",
    "kitty",
    "foot",
    "wezterm",
    "wezterm-gui",
    "ghostty",
    "konsole",
    "gnome-terminal",
    "gnome-terminal-server",
    "tilix",
    "xterm",
    "urxvt",
    "windowsterminal.exe",
    // Chat / comms
    "discord",
    "discord.exe",
    "discord-phoenix",
    "vesktop",
    "armcord",
    "webcord",
    "telegram-desktop",
    "signal-desktop",
    "slack",
    "element-desktop",
    // Editors / media / system
    "code",
    "code-oss",
    "codium",
    "cursor",
    "zed",
    "kate",
    "gedit",
    "spotify",
    "vlc",
    "mpv",
    "obs",
    "systemsettings",
    "pavucontrol",
    "shadowless-app",
    "shadowless-overlay",
    "shadowless-app.exe",
];

const DESKTOP_APP_IDS: &[&str] = &[
    "org.kde.dolphin",
    "org.gnome.nautilus",
    "org.mozilla.firefox",
    "com.discordapp.discord",
    "dev.vencord.vesktop",
    "org.telegram.desktop",
    "com.spotify.client",
    "io.github.zefth051.shadowless",
];

const STEAM_WRAPPERS: &[&str] = &[
    "reaper",
    "pressure-vessel",
    "pv-bwrap",
    "proton",
    "wine64-preloader",
    "wine-preloader",
    "wineserver",
];

fn is_launcher(facts: &ProcessFacts) -> bool {
    facts.exe_name.as_deref().is_some_and(|exe| {
        let lower = exe.to_ascii_lowercase();
        LAUNCHERS.contains(&lower.as_str())
    })
}

fn is_desktop_shell(exe: &str) -> bool {
    let lower = exe.to_ascii_lowercase();
    DESKTOP_SHELLS.contains(&lower.as_str())
}

pub(crate) fn is_desktop_app(facts: &ProcessFacts) -> bool {
    if facts.exe_name.as_deref().is_some_and(|exe| {
        let lower = exe.to_ascii_lowercase();
        DESKTOP_APPS.contains(&lower.as_str())
    }) {
        return true;
    }
    for id in [facts.window_class.as_deref(), facts.flatpak_id.as_deref()]
        .into_iter()
        .flatten()
    {
        let lower = id.trim().to_ascii_lowercase();
        if DESKTOP_APP_IDS.contains(&lower.as_str()) {
            return true;
        }
    }
    false
}

fn detect_osu(
    chain: &[ProcessFacts],
    runtime: RuntimeKind,
) -> Option<(&'static str, &'static str, RuntimeKind)> {
    let target = chain.first()?;
    let mut haystacks = Vec::new();
    if let Some(exe) = &target.exe_name {
        haystacks.push(exe.to_ascii_lowercase());
    }
    if let Some(path) = &target.exe_path {
        haystacks.push(path.to_ascii_lowercase());
    }
    if let Some(cwd) = &target.cwd {
        haystacks.push(cwd.to_ascii_lowercase());
    }
    for arg in &target.cmdline {
        haystacks.push(arg.to_ascii_lowercase());
    }
    let any_contains = |needle: &str| haystacks.iter().any(|h| h.contains(needle));

    // osu!lazer via Flatpak (sh.ppy.osu) or AppImage / native binary
    let is_lazer_flatpak = chain.iter().any(|p| {
        p.flatpak_id
            .as_deref()
            .is_some_and(|id| id.eq_ignore_ascii_case("sh.ppy.osu"))
    });
    if is_lazer_flatpak {
        return Some(("osu:lazer", "osu!lazer", RuntimeKind::Flatpak));
    }
    if any_contains("osu.appimage") || any_contains("osu-lazer") || any_contains("osu.game") {
        return Some(("osu:lazer", "osu!lazer", RuntimeKind::Native));
    }

    // osu!stable under Wine
    if any_contains("osu!.exe") {
        let rt = if runtime == RuntimeKind::Native {
            RuntimeKind::Wine
        } else {
            runtime
        };
        return Some(("osu:stable", "osu!", rt));
    }

    None
}

fn detect_minecraft(chain: &[ProcessFacts]) -> Option<(&'static str, &'static str)> {
    let target = chain.first()?;
    let is_java = target.exe_name.as_deref().is_some_and(|e| {
        let l = e.to_ascii_lowercase();
        l == "java" || l == "javaw" || l == "javaw.exe" || l == "java.exe"
    });
    if !is_java {
        return None;
    }

    let mut is_prism = false;
    let mut is_mc = false;
    for p in chain {
        if p.exe_name
            .as_deref()
            .is_some_and(|e| e.eq_ignore_ascii_case("prismlauncher"))
            || p.flatpak_id
                .as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case("org.prismlauncher.PrismLauncher"))
        {
            is_prism = true;
            is_mc = true;
        }
        for win_hint in [p.window_class.as_deref(), p.window_title.as_deref()]
            .into_iter()
            .flatten()
        {
            let l = win_hint.trim().to_ascii_lowercase();
            if l.starts_with("minecraft") {
                is_mc = true;
            }
        }
        let paths = p
            .cwd
            .as_ref()
            .into_iter()
            .chain(p.exe_path.as_ref())
            .chain(p.cmdline.iter());
        for text in paths {
            let l = text.to_ascii_lowercase();
            if l.contains("prismlauncher/instances") || l.contains("prismlauncher\\instances") {
                is_prism = true;
                is_mc = true;
            } else if l.contains("net.minecraft")
                || l.contains("com.mojang")
                || l.contains("/.minecraft")
                || l.contains("\\.minecraft")
                || l.contains("net.fabricmc")
                || l.contains("net.minecraftforge")
                || l.contains("net.neoforged")
                || l.contains("org.quiltmc")
                || l.contains("cpw.mods.bootstraplauncher")
                || l.contains("modrinth")
                || l.contains("multimc")
                || l.contains("atlauncher")
                || l.contains("gdlauncher")
            {
                is_mc = true;
            }
        }
    }
    if is_prism {
        Some(("minecraft:prism", "Minecraft"))
    } else if is_mc {
        Some(("minecraft:java", "Minecraft"))
    } else {
        None
    }
}

fn find_steam_window_class_id(chain: &[ProcessFacts]) -> Option<u32> {
    for p in chain {
        if let Some(class) = p.window_class.as_deref() {
            let lower = class.trim().to_ascii_lowercase();
            if let Some(rest) = lower.strip_prefix("steam_app_") {
                if let Ok(id) = rest.parse::<u32>() {
                    if id > 0 {
                        return Some(id);
                    }
                }
            }
        }
    }
    None
}

fn detect_runtime(chain: &[ProcessFacts]) -> RuntimeKind {
    let mut has_proton = false;
    let mut has_wine = false;
    let mut has_flatpak = false;

    for p in chain {
        if p.flatpak_id.is_some() {
            has_flatpak = true;
        }
        if p.env.contains_key("STEAM_COMPAT_DATA_PATH") {
            has_proton = true;
        }
        if p.env.contains_key("WINEPREFIX") {
            has_wine = true;
        }
        if let Some(exe) = p.exe_name.as_deref() {
            let l = exe.to_ascii_lowercase();
            if l.contains("proton") || l.contains("pressure-vessel") {
                has_proton = true;
            } else if l.contains("wine") {
                has_wine = true;
            }
        }
        for arg in &p.cmdline {
            let l = arg.to_ascii_lowercase();
            if l.contains("proton") || l.contains("compatdata") {
                has_proton = true;
            } else if l.contains("wine") {
                has_wine = true;
            }
        }
    }

    if has_proton {
        RuntimeKind::Proton
    } else if has_wine {
        RuntimeKind::Wine
    } else if has_flatpak {
        RuntimeKind::Flatpak
    } else if !chain.is_empty() {
        RuntimeKind::Native
    } else {
        RuntimeKind::Unknown
    }
}

fn find_steam_env_id(chain: &[ProcessFacts]) -> Option<u32> {
    for p in chain {
        for key in ["SteamAppId", "SteamGameId"] {
            if let Some(val) = p.env.get(key) {
                if let Ok(id) = val.trim().parse::<u32>() {
                    if id > 0 {
                        return Some(id);
                    }
                }
            }
        }
    }
    None
}

fn find_compatdata_app_id(chain: &[ProcessFacts]) -> Option<u32> {
    for p in chain {
        let candidates = p
            .env
            .get("STEAM_COMPAT_DATA_PATH")
            .into_iter()
            .chain(p.env.get("WINEPREFIX"))
            .chain(p.exe_path.as_ref())
            .chain(p.cwd.as_ref())
            .chain(p.cmdline.iter());

        for text in candidates {
            if let Some(id) = extract_compatdata_id(text) {
                return Some(id);
            }
        }
    }
    None
}

fn extract_compatdata_id(path: &str) -> Option<u32> {
    let normalized = path.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').collect();
    for pair in parts.windows(2) {
        if pair[0].eq_ignore_ascii_case("compatdata") {
            if let Ok(id) = pair[1].parse::<u32>() {
                if id > 0 {
                    return Some(id);
                }
            }
        }
    }
    None
}

fn find_steam_install_folder(chain: &[ProcessFacts]) -> Option<String> {
    for p in chain {
        let candidates = p
            .exe_path
            .as_ref()
            .into_iter()
            .chain(p.cwd.as_ref())
            .chain(p.cmdline.iter());
        for text in candidates {
            let normalized = text.replace('\\', "/");
            let parts: Vec<&str> = normalized.split('/').collect();
            for win in parts.windows(3) {
                if win[0].eq_ignore_ascii_case("steamapps")
                    && win[1].eq_ignore_ascii_case("common")
                    && !win[2].is_empty()
                {
                    return Some(win[2].to_owned());
                }
            }
        }
    }
    None
}

fn clean_exe_title(exe: Option<&str>) -> Option<String> {
    let raw = exe?.trim();
    if raw.is_empty() {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    if STEAM_WRAPPERS.contains(&lower.as_str()) {
        return None;
    }
    let stripped = raw
        .strip_suffix(".exe")
        .or_else(|| raw.strip_suffix(".EXE"))
        .unwrap_or(raw);
    if stripped.is_empty() {
        None
    } else {
        Some(stripped.to_owned())
    }
}

fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_end_matches('-').to_owned()
}
