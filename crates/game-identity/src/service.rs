//! Service boundary: `DetectionService` producing `CaptureContext` with
//! recording-session latching, game-switch hysteresis, and `(pid, start_time)` caching.

use crate::cache::{IdentityCache, ProcessKey};
use crate::platform::ProcessFactProvider;
use crate::window::ActiveWindowInfo;
use crate::{AudioAppIdentity, Confidence, GameIdentity, Resolver};

/// Service-level capture context separating stable recording identity,
/// live active app, and audio-emitting apps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureContext {
    /// Stable latched identity for a recording session.
    pub capture_identity: GameIdentity,
    /// Currently focused foreground application.
    pub active_app: GameIdentity,
    /// Audio-emitting applications resolved independently.
    pub audio_emitting_apps: Vec<AudioAppIdentity>,
}

/// Configuration for `DetectionService`.
#[derive(Debug, Clone, Copy)]
pub struct ServiceConfig {
    pub cache_ttl_ms: u64,
    pub cache_max_entries: usize,
    pub max_ancestor_depth: usize,
    /// Required sustained duration before switching a latched recording to another recognised game.
    pub switch_hysteresis_ms: u64,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            cache_ttl_ms: 30_000,
            cache_max_entries: 256,
            max_ancestor_depth: 12,
            switch_hysteresis_ms: 3_000,
        }
    }
}

/// Stateful game-identity detection service.
#[derive(Debug, Clone)]
pub struct DetectionService {
    pub resolver: Resolver,
    pub cache: IdentityCache,
    config: ServiceConfig,
    recording: bool,
    latched: Option<GameIdentity>,
    pending_switch: Option<(GameIdentity, u64)>,
}

impl DetectionService {
    pub fn new(resolver: Resolver, config: ServiceConfig) -> Self {
        Self {
            resolver,
            cache: IdentityCache::new(config.cache_ttl_ms, config.cache_max_entries),
            config,
            recording: false,
            latched: None,
            pending_switch: None,
        }
    }

    pub fn start_recording(&mut self) {
        self.recording = true;
        self.pending_switch = None;
    }

    pub fn stop_recording(&mut self) {
        self.recording = false;
        self.latched = None;
        self.pending_switch = None;
    }

    pub fn is_recording(&self) -> bool {
        self.recording
    }

    /// Resolve a single PID using the `(pid, start_time)` cache when available.
    pub fn resolve_pid(
        &mut self,
        provider: &dyn ProcessFactProvider,
        pid: u32,
        window_hint: Option<&ActiveWindowInfo>,
        now_ms: u64,
    ) -> GameIdentity {
        let Some(target) = provider.read_process_facts(pid) else {
            self.cache.invalidate(pid);
            return GameIdentity::desktop(Some(pid), None, window_hint.is_some());
        };

        let cache_key = target.start_time.map(|st| ProcessKey { pid, start_time: st });
        if let Some(key) = cache_key {
            if let Some(mut cached) = self.cache.get(key, now_ms) {
                cached.capture_context.active_window = window_hint.is_some();
                return cached;
            }
        }

        let mut chain = provider.read_ancestor_chain(pid, self.config.max_ancestor_depth);
        if let Some(first) = chain.first_mut() {
            if let Some(win) = window_hint {
                first.is_active_window = true;
                if first.window_class.is_none() {
                    first.window_class = win.class.clone();
                }
                if first.window_title.is_none() {
                    first.window_title = win.title.clone();
                }
            }
        }

        let resolved = self.resolver.resolve_chain(&chain);
        if let Some(key) = cache_key {
            self.cache.insert(key, resolved.clone(), now_ms);
        }
        resolved
    }

    /// Update service state from the current active window and audio-emitting PIDs.
    pub fn tick(
        &mut self,
        provider: &dyn ProcessFactProvider,
        active_window: Option<&ActiveWindowInfo>,
        audio_pids: &[(u32, Option<String>)],
        now_ms: u64,
    ) -> CaptureContext {
        let active_app = match active_window.and_then(|w| w.pid) {
            Some(pid) => self.resolve_pid(provider, pid, active_window, now_ms),
            None => GameIdentity::desktop(None, None, false),
        };

        let audio_emitting_apps = audio_pids
            .iter()
            .map(|(pid, node_name)| {
                let identity = self.resolve_pid(provider, *pid, None, now_ms);
                AudioAppIdentity {
                    pid: *pid,
                    node_name: node_name.clone(),
                    identity,
                }
            })
            .collect();

        let capture_identity = self.update_capture_latch(&active_app, now_ms);

        CaptureContext {
            capture_identity,
            active_app,
            audio_emitting_apps,
        }
    }

    /// Update the latched recording identity directly from a pre-resolved `GameIdentity`.
    pub fn update_capture_latch(&mut self, active_app: &GameIdentity, now_ms: u64) -> GameIdentity {
        let is_recognised_game =
            !active_app.is_desktop() && active_app.confidence >= Confidence::Medium;

        if !self.recording {
            if is_recognised_game {
                self.latched = Some(active_app.clone());
                return active_app.clone();
            }
            self.latched = None;
            return GameIdentity::desktop(
                active_app.capture_context.pid,
                active_app.capture_context.exe_name.clone(),
                active_app.capture_context.active_window,
            );
        }

        // Recording is active:
        // - Unknown stays Unknown if nothing was latched yet.
        // - Ordinary Alt+Tab to non-game apps does NOT relabel a latched game.
        // - Switching to another recognised game updates after hysteresis.
        if !is_recognised_game {
            self.pending_switch = None;
            return match &self.latched {
                Some(latched) => {
                    let mut kept = latched.clone();
                    kept.capture_context.active_window = false;
                    kept
                }
                None => GameIdentity::desktop(
                    active_app.capture_context.pid,
                    active_app.capture_context.exe_name.clone(),
                    active_app.capture_context.active_window,
                ),
            };
        }

        match &self.latched {
            None => {
                self.latched = Some(active_app.clone());
                self.pending_switch = None;
                active_app.clone()
            }
            Some(latched) if latched.id == active_app.id => {
                self.pending_switch = None;
                self.latched = Some(active_app.clone());
                active_app.clone()
            }
            Some(latched) => {
                let should_switch = match &self.pending_switch {
                    Some((pending, first_seen)) if pending.id == active_app.id => {
                        now_ms.saturating_sub(*first_seen) >= self.config.switch_hysteresis_ms
                    }
                    _ => {
                        self.pending_switch = Some((active_app.clone(), now_ms));
                        self.config.switch_hysteresis_ms == 0
                    }
                };

                if should_switch {
                    self.latched = Some(active_app.clone());
                    self.pending_switch = None;
                    active_app.clone()
                } else {
                    let mut kept = latched.clone();
                    kept.capture_context.active_window = false;
                    kept
                }
            }
        }
    }
}
