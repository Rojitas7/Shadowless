//! Extensible game-specific adapters and data-driven profiles (Sober / FNF engines).

use crate::ProcessFacts;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Data-driven profile for matching Friday Night Funkin' engines/mods without hardcoding
/// a rigid list inside the core resolver.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FnfProfile {
    pub id: String,
    pub display_name: String,
    pub tokens: Vec<String>,
}

/// Built-in default FNF profiles; additional profiles can be loaded from JSON config.
pub fn default_fnf_profiles() -> Vec<FnfProfile> {
    vec![
        FnfProfile {
            id: "native:fnf-psych".into(),
            display_name: "Friday Night Funkin' (Psych Engine)".into(),
            tokens: vec!["psychengine".into(), "psych engine".into(), "psych-engine".into()],
        },
        FnfProfile {
            id: "native:fnf-codename".into(),
            display_name: "Friday Night Funkin' (Codename Engine)".into(),
            tokens: vec!["codenameengine".into(), "codename engine".into()],
        },
        FnfProfile {
            id: "native:fnf-kade".into(),
            display_name: "Friday Night Funkin' (Kade Engine)".into(),
            tokens: vec!["kadeengine".into(), "kade engine".into()],
        },
        FnfProfile {
            id: "native:fnf-vslice".into(),
            display_name: "Friday Night Funkin' (V-Slice)".into(),
            tokens: vec![
                "v-slice".into(),
                "vslice".into(),
                "funkin.exe".into(),
                "/funkin".into(),
                "friday night funkin".into(),
            ],
        },
    ]
}

/// Load extra FNF profiles from a JSON file and prepend them before the defaults so user
/// profiles can override or extend built-in rules. Falls back safely to defaults on error.
pub fn load_fnf_profiles(path: Option<&Path>) -> Vec<FnfProfile> {
    let mut profiles = Vec::new();
    if let Some(p) = path {
        if let Ok(bytes) = fs::read(p) {
            if let Ok(custom) = serde_json::from_slice::<Vec<FnfProfile>>(&bytes) {
                for prof in custom {
                    if !prof.id.trim().is_empty()
                        && !prof.display_name.trim().is_empty()
                        && !prof.tokens.is_empty()
                    {
                        profiles.push(prof);
                    }
                }
            }
        }
    }
    profiles.extend(default_fnf_profiles());
    profiles
}

pub fn match_fnf_profile<'a>(
    profiles: &'a [FnfProfile],
    chain: &[ProcessFacts],
) -> Option<&'a FnfProfile> {
    let mut haystack = String::new();
    for facts in chain {
        for part in [
            facts.exe_name.as_deref(),
            facts.exe_path.as_deref(),
            facts.cwd.as_deref(),
            facts.window_title.as_deref(),
            facts.window_class.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            haystack.push(' ');
            haystack.push_str(&part.to_ascii_lowercase());
        }
        for arg in &facts.cmdline {
            haystack.push(' ');
            haystack.push_str(&arg.to_ascii_lowercase());
        }
    }

    for prof in profiles {
        if prof
            .tokens
            .iter()
            .any(|tok| !tok.is_empty() && haystack.contains(&tok.to_ascii_lowercase()))
        {
            return Some(prof);
        }
    }
    None
}

/// Dedicated Sober (Roblox on Linux) adapter with optional read-only log inspection.
#[derive(Debug, Clone, Default)]
pub struct SoberAdapter {
    log_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoberIdentity {
    pub id: String,
    pub display_name: String,
    pub place_id: Option<u64>,
}

impl SoberAdapter {
    pub fn from_env() -> Self {
        let log_dir = std::env::var_os("HOME").map(|h| {
            PathBuf::from(h).join(".var/app/org.vinegarhq.Sober/data/sober/sober_logs")
        });
        Self { log_dir }
    }

    pub fn with_log_dir(dir: impl Into<PathBuf>) -> Self {
        Self {
            log_dir: Some(dir.into()),
        }
    }

    pub fn is_sober(chain: &[ProcessFacts]) -> bool {
        chain.iter().any(|f| {
            f.flatpak_id
                .as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case("org.vinegarhq.Sober"))
                || f.exe_name
                    .as_deref()
                    .is_some_and(|e| e.eq_ignore_ascii_case("sober"))
        })
    }

    /// Resolve Sober to Roblox, optionally enriching with a local `placeId` from the newest
    /// accessible Sober log file (read-only, bounded to last 64 KiB, never fails if unreadable).
    pub fn resolve(&self, chain: &[ProcessFacts]) -> Option<SoberIdentity> {
        if !Self::is_sober(chain) {
            return None;
        }
        let place_id = self
            .log_dir
            .as_deref()
            .and_then(read_latest_sober_place_id);
        Some(SoberIdentity {
            id: "roblox:sober".into(),
            display_name: "Roblox".into(),
            place_id,
        })
    }
}

fn read_latest_sober_place_id(dir: &Path) -> Option<u64> {
    let entries = fs::read_dir(dir).ok()?;
    let newest = entries
        .flatten()
        .filter(|e| e.path().is_file())
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())?;
    let bytes = fs::read(newest.path()).ok()?;
    let slice = if bytes.len() > 64 * 1024 {
        &bytes[bytes.len() - 64 * 1024..]
    } else {
        &bytes[..]
    };
    let text = String::from_utf8_lossy(slice);
    // Scan from newest line backwards for `placeId=<digits>` or `placeId": <digits>`
    for line in text.lines().rev() {
        if let Some(id) = extract_place_id(line) {
            return Some(id);
        }
    }
    None
}

fn extract_place_id(line: &str) -> Option<u64> {
    let lower = line.to_ascii_lowercase();
    for needle in ["placeid=", "placeid\":", "place_id="] {
        if let Some(pos) = lower.find(needle) {
            let rest = line[pos + needle.len()..].trim_start_matches(|c: char| c == ' ' || c == '"' || c == ':');
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(id) = digits.parse::<u64>() {
                if id > 0 {
                    return Some(id);
                }
            }
        }
    }
    None
}
