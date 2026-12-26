//! Local Steam library discovery and VDF/ACF manifest parsing (read-only, offline).

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Discover standard local Steam root directories under `home`.
///
/// Checks native Steam (`~/.steam/steam`, `~/.local/share/Steam`) and
/// Flatpak Steam (`~/.var/app/com.valvesoftware.Steam/...`).
pub fn discover_steam_roots(home: &Path) -> Vec<PathBuf> {
    let candidates = [
        home.join(".steam/steam"),
        home.join(".local/share/Steam"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
        home.join(".var/app/com.valvesoftware.Steam/.steam/steam"),
    ];

    let mut seen = HashSet::new();
    let mut roots = Vec::new();
    for path in candidates {
        if path.is_dir() {
            let key = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if seen.insert(key) {
                roots.push(path);
            }
        }
    }
    roots
}

/// Parse `libraryfolders.vdf` and return all declared library root paths.
pub fn parse_library_folders_vdf(content: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    for line in content.lines() {
        if let Some((key, val)) = parse_kv_line(line) {
            if key.eq_ignore_ascii_case("path") && !val.is_empty() {
                let unescaped = unescape_vdf(&val);
                if seen.insert(unescaped.clone()) {
                    paths.push(PathBuf::from(unescaped));
                }
            }
        }
    }
    paths
}

/// Parse a Steam `appmanifest_<appid>.acf` file into `(appid, display_name)`.
pub fn parse_app_manifest_acf(content: &str) -> Option<(u32, String)> {
    let mut app_id: Option<u32> = None;
    let mut name: Option<String> = None;

    for line in content.lines() {
        if let Some((key, val)) = parse_kv_line(line) {
            if key.eq_ignore_ascii_case("appid") {
                if let Ok(id) = val.trim().parse::<u32>() {
                    if id > 0 {
                        app_id = Some(id);
                    }
                }
            } else if key.eq_ignore_ascii_case("name") && !val.trim().is_empty() {
                name = Some(unescape_vdf(val.trim()));
            }
        }
        if app_id.is_some() && name.is_some() {
            break;
        }
    }

    Some((app_id?, name?))
}

/// Load `AppID -> Title` from the given Steam root directories and any
/// additional libraries listed in their `libraryfolders.vdf`.
pub fn load_steam_titles_from_roots(roots: &[PathBuf]) -> BTreeMap<u32, String> {
    let mut libraries = Vec::new();
    let mut seen_libs = HashSet::new();

    for root in roots {
        let canon = fs::canonicalize(root).unwrap_or_else(|_| root.clone());
        if seen_libs.insert(canon) {
            libraries.push(root.clone());
        }

        for vdf_rel in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
            let vdf_path = root.join(vdf_rel);
            if let Ok(content) = fs::read_to_string(&vdf_path) {
                for lib in parse_library_folders_vdf(&content) {
                    let lib_canon = fs::canonicalize(&lib).unwrap_or_else(|_| lib.clone());
                    if seen_libs.insert(lib_canon) {
                        libraries.push(lib);
                    }
                }
            }
        }
    }

    let mut titles = BTreeMap::new();
    for lib in libraries {
        let steamapps = lib.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let name_str = file_name.to_string_lossy();
            if name_str.starts_with("appmanifest_") && name_str.ends_with(".acf") {
                if let Ok(content) = fs::read_to_string(entry.path()) {
                    if let Some((app_id, title)) = parse_app_manifest_acf(&content) {
                        titles.entry(app_id).or_insert(title);
                    }
                }
            }
        }
    }

    titles
}

/// Discover standard local Steam root directories on Windows (read-only).
pub fn discover_windows_steam_roots() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    for env_key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(base) = std::env::var_os(env_key).filter(|v| !v.is_empty()) {
            candidates.push(PathBuf::from(base).join("Steam"));
        }
    }
    for fallback in [
        r"C:\Program Files (x86)\Steam",
        r"C:\Program Files\Steam",
        r"C:\Steam",
        r"D:\Steam",
    ] {
        candidates.push(PathBuf::from(fallback));
    }

    let mut seen = HashSet::new();
    let mut roots = Vec::new();
    for path in candidates {
        if path.is_dir() {
            let key = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if seen.insert(key) {
                roots.push(path);
            }
        }
    }
    roots
}

/// Discover Steam roots for the current platform and load all local `appmanifest_*.acf` titles.
pub fn load_local_steam_titles() -> BTreeMap<u32, String> {
    #[cfg(windows)]
    {
        let roots = discover_windows_steam_roots();
        load_steam_titles_from_roots(&roots)
    }
    #[cfg(not(windows))]
    {
        let Some(home) = std::env::var_os("HOME") else {
            return BTreeMap::new();
        };
        let roots = discover_steam_roots(Path::new(&home));
        load_steam_titles_from_roots(&roots)
    }
}

/// Extract a `"key" "value"` pair from a single VDF/ACF line.
fn parse_kv_line(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if !trimmed.starts_with('"') {
        return None;
    }
    let mut iter = trimmed.char_indices();
    let key = read_quoted(&mut iter, trimmed)?;
    let val = read_quoted(&mut iter, trimmed)?;
    Some((key, val))
}

fn read_quoted(iter: &mut std::str::CharIndices<'_>, src: &str) -> Option<String> {
    // Advance to opening quote
    let start = loop {
        let (idx, ch) = iter.next()?;
        if ch == '"' {
            break idx + 1;
        }
    };
    let mut escaped = false;
    while let Some((idx, ch)) = iter.next() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            return Some(src[start..idx].to_owned());
        }
    }
    None
}

fn unescape_vdf(s: &str) -> String {
    s.replace("\\\\", "\\").replace("\\\"", "\"")
}
