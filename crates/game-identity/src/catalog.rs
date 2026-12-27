//! Offline game executable catalog (`GameCatalog.json` / `detectable.json`) with schema
//! validation, Adsum-style path-suffix + normalized-executable matching, collision disambiguation,
//! and safe fallback when missing or corrupt. Zero network access.

use crate::ProcessFacts;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

const GENERIC_BARE_EXES: &[&str] = &[
    "game.exe",
    "game",
    "launcher.exe",
    "launcher",
    "start.exe",
    "client.exe",
    "main.exe",
    "app.exe",
    "bootstrapper.exe",
    "unitycrashhandler64.exe",
    "unitycrashhandler32.exe",
    "ue4prereqsetup_x64.exe",
    "crashreporter.exe",
    "java.exe",
    "javaw.exe",
    "java",
    "python.exe",
    "python3",
    "electron.exe",
    "electron",
    "nw.exe",
];

const WRAPPER_EXES: &[&str] = &[
    "wine",
    "wine64",
    "wine-preloader",
    "wine64-preloader",
    "wineserver",
    "proton",
    "reaper",
    "pressure-vessel",
    "pv-bwrap",
    "gamemoderun",
    "mangohud",
    "env",
    "sh",
    "bash",
    "python",
    "python3",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogMatch {
    pub id: String,
    pub display_name: String,
    pub path_specific: bool,
}

#[derive(Debug, Default, Clone)]
pub struct OfflineCatalog {
    /// Multi-segment normalized path suffixes (e.g. `bin/win64/foo.exe`) -> game name.
    suffixes: Vec<(String, String)>,
    /// Normalized single executable basename -> candidate game names.
    by_exe: HashMap<String, Vec<String>>,
    /// Number of games loaded.
    game_count: usize,
}

#[derive(Deserialize)]
struct ShadowlessCatalogDoc {
    games: Vec<ShadowlessCatalogEntry>,
}

#[derive(Deserialize)]
struct ShadowlessCatalogEntry {
    n: String,
    e: Vec<String>,
}

#[derive(Deserialize)]
struct DetectableEntry {
    name: String,
    #[serde(default)]
    executables: Vec<DetectableExecutable>,
}

#[derive(Deserialize)]
struct DetectableExecutable {
    name: String,
    #[serde(default)]
    is_launcher: bool,
}

impl OfflineCatalog {
    pub fn is_empty(&self) -> bool {
        self.game_count == 0
    }

    pub fn game_count(&self) -> usize {
        self.game_count
    }

    /// Parse either Shadowless `GameCatalog.json` or Discord-format `detectable.json`.
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.is_empty() {
            return Err("catalog file is empty".into());
        }
        if let Ok(doc) = serde_json::from_slice::<ShadowlessCatalogDoc>(bytes) {
            if doc.games.is_empty() {
                return Err("catalog has zero games".into());
            }
            let mut cat = Self::default();
            for g in doc.games {
                cat.insert_game(&g.n, g.e.iter().map(String::as_str));
            }
            return if cat.game_count > 0 {
                Ok(cat)
            } else {
                Err("catalog had no valid entries".into())
            };
        }
        if let Ok(list) = serde_json::from_slice::<Vec<DetectableEntry>>(bytes) {
            if list.is_empty() {
                return Err("detectable catalog is empty".into());
            }
            let mut cat = Self::default();
            for g in list {
                let exes: Vec<&str> = g
                    .executables
                    .iter()
                    .filter(|e| !e.is_launcher)
                    .map(|e| e.name.as_str())
                    .collect();
                cat.insert_game(&g.name, exes.into_iter());
            }
            return if cat.game_count > 0 {
                Ok(cat)
            } else {
                Err("detectable catalog had no valid entries".into())
            };
        }
        Err("unrecognized offline catalog schema".into())
    }

    /// Try each candidate path in order and return the first valid catalog.
    /// Never fails fatally: returns an empty catalog if all paths are missing or corrupt.
    pub fn load_with_fallback(candidates: &[&Path]) -> Self {
        for path in candidates {
            if let Ok(bytes) = fs::read(path) {
                if let Ok(cat) = Self::from_json_bytes(&bytes) {
                    return cat;
                }
            }
        }
        Self::default()
    }

    fn insert_game<'a>(&mut self, raw_name: &str, exes: impl Iterator<Item = &'a str>) {
        let name = raw_name.trim();
        if name.is_empty() {
            return;
        }
        let mut added = false;
        for raw_exe in exes {
            let norm = normalize_rel_exe(raw_exe);
            if norm.is_empty() {
                continue;
            }
            added = true;
            if norm.contains('/') {
                self.suffixes.push((format!("/{norm}"), name.to_owned()));
            } else {
                let list = self.by_exe.entry(norm).or_default();
                if !list.iter().any(|existing| existing.eq_ignore_ascii_case(name)) {
                    list.push(name.to_owned());
                }
            }
        }
        if added {
            self.game_count += 1;
        }
    }

    /// Match a process against the offline catalog using path suffixes first (highest specificity),
    /// then single-exe lookup with install-path disambiguation on collisions.
    /// Inspects both `exe_path`/`exe_name` and `cmdline` so Wine/Proton loaders (`wine64-preloader`)
    /// resolve to the Windows `.exe` passed on the command line.
    pub fn lookup(&self, facts: &ProcessFacts) -> Option<CatalogMatch> {
        if self.is_empty() || crate::is_desktop_app(facts) {
            return None;
        }
        let exe_lower = facts
            .exe_name
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase());
        let is_wrapper = exe_lower
            .as_deref()
            .is_none_or(|e| WRAPPER_EXES.contains(&e));

        let mut candidate_paths: Vec<String> = Vec::new();
        if let Some(p) = facts.exe_path.as_deref().filter(|s| !s.trim().is_empty()) {
            candidate_paths.push(normalize_full_path(p));
        }
        if is_wrapper {
            for (idx, arg) in facts.cmdline.iter().enumerate() {
                let trimmed = arg.trim();
                if trimmed.is_empty() || trimmed.starts_with('-') {
                    continue;
                }
                let lower = trimmed.to_ascii_lowercase();
                if idx == 0 || trimmed.contains('/') || trimmed.contains('\\') || lower.ends_with(".exe") {
                    candidate_paths.push(normalize_full_path(trimmed));
                }
            }
        } else if facts.exe_path.is_none() {
            if let Some(first) = facts.cmdline.first().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                candidate_paths.push(normalize_full_path(first));
            }
        }

        // 1. Multi-segment suffix match (Adsum-style path match, e.g. `.../bin/win64/game.exe`).
        let mut best_suffix: Option<(&str, usize)> = None;
        for full in &candidate_paths {
            for (suffix, name) in &self.suffixes {
                if full.ends_with(suffix.as_str()) {
                    let len = suffix.len();
                    if best_suffix.is_none_or(|(_, prev)| len > prev) {
                        best_suffix = Some((name.as_str(), len));
                    }
                }
            }
        }
        if let Some((name, _)) = best_suffix {
            return Some(CatalogMatch {
                id: format!("catalog:{}", slug(name)),
                display_name: name.to_owned(),
                path_specific: true,
            });
        }

        // 2. Single executable basename lookup (skipping runtime wrappers like wine64-preloader).
        let mut basenames: Vec<String> = Vec::new();
        let mut push_base = |raw: &str| {
            let base = raw
                .trim()
                .replace('\\', "/")
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if base.is_empty() || WRAPPER_EXES.contains(&base.as_str()) {
                return;
            }
            if !basenames.iter().any(|existing| existing == &base) {
                basenames.push(base);
            }
        };
        if let Some(exe) = facts.exe_name.as_deref() {
            push_base(exe);
        }
        for path in &candidate_paths {
            push_base(path);
        }

        let mut context_parts: Vec<&str> = candidate_paths.iter().map(String::as_str).collect();
        let norm_cwd = facts.cwd.as_deref().map(normalize_full_path);
        if let Some(cwd) = norm_cwd.as_deref() {
            context_parts.push(cwd);
        }
        let hay_slug = slug(&context_parts.join(" "));

        for base in &basenames {
            let mut keys = vec![base.as_str()];
            let with_exe = (!base.ends_with(".exe")).then(|| format!("{base}.exe"));
            if let Some(ref exe_key) = with_exe {
                keys.push(exe_key.as_str());
            }
            for key in keys {
                let Some(candidates) = self.by_exe.get(key) else {
                    continue;
                };
                if candidates.len() == 1 && !GENERIC_BARE_EXES.contains(&key) {
                    let name = &candidates[0];
                    return Some(CatalogMatch {
                        id: format!("catalog:{}", slug(name)),
                        display_name: name.clone(),
                        path_specific: false,
                    });
                }
                if hay_slug.is_empty() {
                    continue;
                }
                let mut matched: Option<&str> = None;
                let mut ambiguous = false;
                for cand in candidates {
                    let cand_slug = slug(cand);
                    if cand_slug.len() >= 4 && hay_slug.contains(&cand_slug) {
                        if matched.is_some() {
                            ambiguous = true;
                            break;
                        }
                        matched = Some(cand.as_str());
                    }
                }
                if !ambiguous {
                    if let Some(name) = matched {
                        return Some(CatalogMatch {
                            id: format!("catalog:{}", slug(name)),
                            display_name: name.to_owned(),
                            path_specific: true,
                        });
                    }
                }
            }
        }
        None
    }
}

fn normalize_rel_exe(raw: &str) -> String {
    raw.trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .trim_start_matches('/')
        .to_ascii_lowercase()
}

fn normalize_full_path(raw: &str) -> String {
    let s = raw.trim().replace('\\', "/").to_ascii_lowercase();
    if s.starts_with('/') {
        s
    } else {
        format!("/{s}")
    }
}

fn slug(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}
