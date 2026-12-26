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
    pub fn lookup(&self, facts: &ProcessFacts) -> Option<CatalogMatch> {
        if self.is_empty() {
            return None;
        }
        let norm_full_path = facts
            .exe_path
            .as_deref()
            .or_else(|| facts.cmdline.first().map(String::as_str))
            .map(normalize_full_path);

        // 1. Multi-segment suffix match (Adsum-style path match, e.g. `.../bin/win64/game.exe`).
        if let Some(full) = norm_full_path.as_deref() {
            let mut best: Option<(&str, usize)> = None;
            for (suffix, name) in &self.suffixes {
                if full.ends_with(suffix.as_str()) {
                    let len = suffix.len();
                    if best.is_none_or(|(_, prev)| len > prev) {
                        best = Some((name.as_str(), len));
                    }
                }
            }
            if let Some((name, _)) = best {
                return Some(CatalogMatch {
                    id: format!("catalog:{}", slug(name)),
                    display_name: name.to_owned(),
                    path_specific: true,
                });
            }
        }

        // 2. Single executable basename lookup.
        let exe_key = facts
            .exe_name
            .as_deref()
            .or_else(|| {
                norm_full_path
                    .as_deref()
                    .and_then(|p| p.rsplit('/').next())
            })
            .map(|s| s.trim().to_ascii_lowercase())?;

        if exe_key.is_empty() {
            return None;
        }
        let candidates = self.by_exe.get(&exe_key)?;
        if candidates.len() == 1 && !GENERIC_BARE_EXES.contains(&exe_key.as_str()) {
            let name = &candidates[0];
            return Some(CatalogMatch {
                id: format!("catalog:{}", slug(name)),
                display_name: name.clone(),
                path_specific: false,
            });
        }

        // 3. Collision or generic-exe disambiguation via install path / cwd.
        let context_haystack = [
            norm_full_path.as_deref().unwrap_or(""),
            &facts
                .cwd
                .as_deref()
                .map(normalize_full_path)
                .unwrap_or_default(),
        ]
        .join(" ");
        let hay_slug = slug(&context_haystack);
        if hay_slug.is_empty() {
            return None;
        }
        let mut matched: Option<&str> = None;
        for cand in candidates {
            let cand_slug = slug(cand);
            if cand_slug.len() >= 4 && hay_slug.contains(&cand_slug) {
                if matched.is_some() {
                    return None; // Still ambiguous
                }
                matched = Some(cand.as_str());
            }
        }
        matched.map(|name| CatalogMatch {
            id: format!("catalog:{}", slug(name)),
            display_name: name.to_owned(),
            path_specific: true,
        })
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
