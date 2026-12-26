//! Core wrapper around `shadowless-game-identity`: combines platform process/window adapters,
//! offline catalog with safe fallback, local Steam library titles, Sober/FNF profiles,
//! `(pid, start_time)` cache, recording latch + hysteresis, and manual overrides.

use shadowless_game_identity::catalog::OfflineCatalog;
use shadowless_game_identity::platform::ProcessFactProvider;
use shadowless_game_identity::profiles::{load_fnf_profiles, SoberAdapter};
use shadowless_game_identity::service::{DetectionService, ServiceConfig};
use shadowless_game_identity::steam::load_local_steam_titles;
use shadowless_game_identity::window::{default_active_window_adapter, ActiveWindowAdapter};
use shadowless_game_identity::{Confidence, GameIdentity, ManualOverride, Resolver};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

struct Inner {
    service: DetectionService,
    window: Box<dyn ActiveWindowAdapter + Send + Sync>,
    provider: Box<dyn ProcessFactProvider + Send + Sync>,
    started: Instant,
}

/// Thread-safe game detection handle shared between Core IPC, clip filing, and presence.
#[derive(Clone)]
pub struct SharedGameDetector {
    inner: Arc<Mutex<Inner>>,
}

impl SharedGameDetector {
    /// Build a detector for the current OS using optional offline catalog and FNF profile paths.
    /// Missing or corrupt files never fail startup.
    pub fn new(catalog_candidates: &[&Path], fnf_profiles_path: Option<&Path>) -> Self {
        let mut resolver = Resolver::default();
        resolver.steam_titles = load_local_steam_titles();
        resolver.catalog = OfflineCatalog::load_with_fallback(catalog_candidates);
        resolver.fnf_profiles = load_fnf_profiles(fnf_profiles_path);
        resolver.sober = SoberAdapter::from_env();

        let service = DetectionService::new(resolver, ServiceConfig::default());
        let window = default_active_window_adapter();
        let provider: Box<dyn ProcessFactProvider + Send + Sync> = {
            #[cfg(windows)]
            {
                Box::new(shadowless_game_identity::platform::WindowsProcessProvider)
            }
            #[cfg(not(windows))]
            {
                Box::new(shadowless_game_identity::platform::LinuxProcProvider::default())
            }
        };

        Self {
            inner: Arc::new(Mutex::new(Inner {
                service,
                window,
                provider,
                started: Instant::now(),
            })),
        }
    }

    /// Build a detector with injected adapters (for unit tests).
    pub fn with_adapters(
        resolver: Resolver,
        window: Box<dyn ActiveWindowAdapter + Send + Sync>,
        provider: Box<dyn ProcessFactProvider + Send + Sync>,
    ) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                service: DetectionService::new(resolver, ServiceConfig::default()),
                window,
                provider,
                started: Instant::now(),
            })),
        }
    }

    /// Resolve the current capture/active `GameIdentity`.
    pub fn detect_identity(&self) -> GameIdentity {
        let Ok(mut guard) = self.inner.lock() else {
            return GameIdentity::desktop(None, None, false);
        };
        let now_ms = guard.started.elapsed().as_millis() as u64;
        let win = guard.window.active_window();
        let Inner {
            service, provider, ..
        } = &mut *guard;
        let ctx = service.tick(provider.as_ref(), win.as_ref(), &[], now_ms);
        ctx.capture_identity
    }

    /// Convenience helper for per-game clip folder naming and presence.
    pub fn detect_display_name(&self) -> Option<String> {
        let id = self.detect_identity();
        if !id.is_desktop() && id.confidence >= Confidence::Medium {
            Some(id.display_name)
        } else {
            None
        }
    }

    pub fn set_recording(&self, recording: bool) {
        if let Ok(mut guard) = self.inner.lock() {
            if recording {
                guard.service.start_recording();
            } else {
                guard.service.stop_recording();
            }
        }
    }

    /// Add or replace a manual override rule and clear cached identities so it applies immediately.
    pub fn set_manual_override(&self, rule: ManualOverride) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.service.resolver.overrides.retain(|o| o.id != rule.id);
            guard.service.resolver.overrides.insert(0, rule);
            guard.service.cache = shadowless_game_identity::cache::IdentityCache::default();
        }
    }

    pub fn clear_manual_overrides(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.service.resolver.overrides.clear();
            guard.service.cache = shadowless_game_identity::cache::IdentityCache::default();
        }
    }
}

/// Resolve default offline catalog candidate paths beside the running executable or override path.
pub fn default_catalog_candidates(explicit: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = explicit {
        out.push(p.to_path_buf());
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("game-catalog.json"));
            out.push(dir.join("detectable.json"));
            if let Some(parent) = dir.parent() {
                out.push(parent.join("runtime").join("game-catalog.json"));
                out.push(parent.join("game-catalog.json"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use shadowless_game_identity::window::ActiveWindowInfo;
    use shadowless_game_identity::ProcessFacts;

    struct StaticWindow(ActiveWindowInfo);
    impl ActiveWindowAdapter for StaticWindow {
        fn adapter_name(&self) -> &'static str {
            "static-test"
        }
        fn active_window(&self) -> Option<ActiveWindowInfo> {
            Some(self.0.clone())
        }
    }

    struct StaticProvider(ProcessFacts);
    impl ProcessFactProvider for StaticProvider {
        fn read_process_facts(&self, pid: u32) -> Option<ProcessFacts> {
            (pid == self.0.pid).then(|| self.0.clone())
        }
        fn is_pid_alive(&self, pid: u32) -> bool {
            pid == self.0.pid
        }
    }

    #[test]
    fn manual_override_takes_effect_immediately_and_clears_cleanly() {
        let mut resolver = Resolver::default();
        resolver.steam_titles.insert(730, "Counter-Strike 2".into());
        let mut env = std::collections::BTreeMap::new();
        env.insert("SteamAppId".into(), "730".into());
        let facts = ProcessFacts {
            pid: 500,
            start_time: Some(42),
            exe_name: Some("cs2".into()),
            env,
            ..Default::default()
        };
        let win = ActiveWindowInfo {
            pid: Some(500),
            address: None,
            class: Some("cs2".into()),
            title: Some("Counter-Strike 2".into()),
        };
        let det = SharedGameDetector::with_adapters(
            resolver,
            Box::new(StaticWindow(win)),
            Box::new(StaticProvider(facts)),
        );
        assert_eq!(det.detect_display_name().as_deref(), Some("Counter-Strike 2"));

        det.set_manual_override(ManualOverride {
            match_steam_app_id: None,
            match_flatpak_id: None,
            match_exe_name: Some("cs2".into()),
            id: "manual:cs2-scrims".into(),
            display_name: "CS2 Scrims".into(),
            steam_app_id: Some(730),
        });
        assert_eq!(det.detect_display_name().as_deref(), Some("CS2 Scrims"));

        det.clear_manual_overrides();
        assert_eq!(det.detect_display_name().as_deref(), Some("Counter-Strike 2"));
    }
}
