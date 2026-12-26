//! Diagnostic bundle for support: a sanitized report plus the recent Core log, written as one ZIP the user reviews
//! and shares themselves. Nothing is uploaded. Mirrors the Windows exporter's rules (paths, URLs, addresses,
//! identifiers, window/device names and secrets removed; best effort, so the README tells the user to review).

use std::collections::VecDeque;
use std::io::{self, Write};
use std::path::Path;
use std::sync::Mutex;

pub const MAX_LINE_CHARS: usize = 420;
pub const RING_LINES: usize = 400;
pub const README: &str = "Sanitized by Shadowless. Log lines keep only Shadowless's own message text and numbers; every \
name, path, device, window title and free-text error message is replaced by <…> where it is recorded. The report holds \
capture state, capabilities and settings without names. No recordings, clips, settings files, input events or memory \
dumps. Review the contents before sharing. Nothing is uploaded automatically.";

static RING: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

/// Mirrors a line to stderr. Free text has no known-safe shape, so the export ring only records that it was omitted.
pub fn note(line: &str) {
    note_safe(line, "<unstructured line omitted>");
}

/// Mirrors `line` to stderr and records `export`, its already redacted form, for the support bundle.
pub fn note_safe(line: &str, export: &str) {
    eprintln!("{line}");
    if let Ok(mut ring) = RING.lock() {
        if ring.len() >= RING_LINES {
            ring.pop_front();
        }
        ring.push_back(export.chars().take(2000).collect());
    }
}

pub fn recent_lines() -> Vec<String> {
    RING.lock().map(|r| r.iter().cloned().collect()).unwrap_or_default()
}

/// Same as `eprintln!` plus the bounded export ring, which keeps only the format string's own text and placeholder
/// values whose whole shape is safe (see `render_template`). Redaction happens here, at the source.
#[macro_export]
macro_rules! notice {
    ($fmt:literal $($rest:tt)*) => {{
        let line = format!($fmt $($rest)*);
        $crate::note_safe(&line, &$crate::render_template($fmt, &line))
    }};
}

const REDACTED: &str = "<…>";

/// Rebuilds `line` from its format string `template`: literal text comes from the template, and each placeholder
/// shows its value from `line` only when `safe_value` accepts it. Nothing else of `line` can reach the output,
/// so a value that hides text from the template, or a line that does not match it, never reveals anything.
pub fn render_template(template: &str, line: &str) -> String {
    let parts = template_parts(template);
    let mut out = String::new();
    let mut rest = Some(line);
    for (index, (literal, placeholder)) in parts.iter().enumerate() {
        out.push_str(literal);
        rest = rest.and_then(|r| r.strip_prefix(literal.as_str()));
        if !placeholder {
            continue;
        }
        // The value runs to the next literal text (or the end); on any mismatch later values stay redacted.
        let next = parts.get(index + 1).map(|(text, _)| text.as_str()).unwrap_or("");
        // A literal that occurs twice in the rest makes the split ambiguous (an argument may contain it): hide the rest.
        let value = rest.and_then(|r| if next.is_empty() { (index + 2 == parts.len()).then_some(r.len()) }
            else { r.find(next).filter(|&at| r.rfind(next) == Some(at)) })
            .map(|end| { let r = rest.unwrap(); (&r[..end], &r[end..]) });
        match value {
            Some((value, after)) => {
                out.push_str(&safe_value(value));
                rest = Some(after);
            }
            None => {
                out.push_str(REDACTED);
                rest = None;
            }
        }
    }
    out
}

/// (literal text, followed by a placeholder) pairs of a format string; `{{` and `}}` are literal braces.
fn template_parts(template: &str) -> Vec<(String, bool)> {
    let mut parts = Vec::new();
    let mut literal = String::new();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => { chars.next(); literal.push('{'); }
            '}' if chars.peek() == Some(&'}') => { chars.next(); literal.push('}'); }
            '{' => {
                for c in chars.by_ref() { if c == '}' { break; } }
                parts.push((std::mem::take(&mut literal), true));
            }
            c => literal.push(c),
        }
    }
    parts.push((literal, false));
    parts
}

/// A placeholder value is shown only when its whole shape is known not to name anything: a number, a boolean,
/// `none`/`ok`, or a UTC timestamp. An OS error code is not kept: inside free text it cannot be told apart from a real one. Everything else is `<…>`.
/// Limit: a free-text argument made only of digits is shown; producers pass typed numbers or fixed names.
pub fn safe_value(value: &str) -> String {
    let number = |v: &str| { let v = v.strip_prefix('-').unwrap_or(v); !v.is_empty() && v.split('.').count() <= 2 && v.chars().all(|c| c.is_ascii_digit() || c == '.') && !v.starts_with('.') && !v.ends_with('.') };
    let timestamp = |v: &str| v.len() >= 20 && v.ends_with('Z') && v.as_bytes()[10] == b'T'
        && v.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | ':' | '.' | 'T' | 'Z'));
    if number(value) || timestamp(value) || matches!(value, "true" | "false" | "none" | "ok") {
        return value.to_owned();
    }
    REDACTED.to_owned()
}

/// Replaces every `"..."` string (Rust `{:?}` or JSON escaping, backslash-aware) with `<…>`. For text whose only
/// free-text channel is such quoting, like the engine log and the report's JSON.
pub fn strip_quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('"') {
        out.push_str(&rest[..start]);
        out.push_str(REDACTED);
        let inner = &rest[start + 1..];
        rest = closing_quote(inner, '"').map_or("", |end| &inner[end + 1..]);
    }
    out.push_str(rest);
    out
}

const SECRET_KEYS: [&str; 6] = ["authorization", "bearer", "token", "secret", "password", "api_key"];
/// Fields whose whole value is a path (`key=value` or `key: value`).
const PATH_KEYS: [&str; 8] = ["file", "path", "output", "output_root", "output_dir", "folder", "directory", "dir"];
const NAMED_KEYS: [&str; 8] = ["window", "window_title", "title", "device", "device_id", "device_name", "monitor_id", "name"];

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Removes everything private from one line.
pub fn sanitize_line(line: &str, identities: &[&str]) -> String {
    sanitize_line_with(line, identities, &[])
}

/// `private_roots` are absolute folders the caller knows are private (home, clips roots, config/state/runtime). A path
/// at or below one is removed to the end of its quote or clause, whatever it contains (spaces, no extension, Unicode),
/// in its literal or percent-encoded spelling. Quoted paths and path fields are removed whole; the token heuristic
/// below is only the fallback for paths under unknown roots.
pub fn sanitize_line_with(line: &str, identities: &[&str], private_roots: &[&str]) -> String {
    let mut text: String = line.chars().filter(|c| !matches!(*c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{7f}')).collect();
    text = redact_roots(&text, private_roots);
    text = redact_quoted_paths(&text);
    text = redact_keys(&text);
    text = redact_tokens(&text);
    for identity in identities {
        if identity.chars().count() >= 3 {
            text = replace_word_ci(&text, identity, "<user>");
        }
    }
    let text = text.trim().to_owned();
    if text.chars().count() <= MAX_LINE_CHARS { text } else { format!("{}…", text.chars().take(MAX_LINE_CHARS - 1).collect::<String>()) }
}

/// `key=value`, `key: value`, `Bearer xyz` for secret and window/device keys.
fn redact_keys(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    'outer: while i < text.len() {
        if !text.is_char_boundary(i) {
            i += 1;
            continue;
        }
        let at_word_start = i == 0 || !is_word(text[..i].chars().next_back().unwrap());
        if at_word_start {
            let secret = SECRET_KEYS.iter().find(|k| lower[i..].starts_with(*k));
            let named = NAMED_KEYS.iter().filter(|k| lower[i..].starts_with(*k)).max_by_key(|k| k.len());
            let path_key = PATH_KEYS.iter().filter(|k| lower[i..].starts_with(*k)).max_by_key(|k| k.len());
            let (key, secret, path) = match (secret, named, path_key) {
                (Some(k), _, _) => (*k, true, false),
                (None, n, Some(p)) if n.is_none_or(|n| p.len() >= n.len()) => (*p, false, true),
                (None, Some(k), _) => (*k, false, false),
                _ => ("", false, false),
            };
            if !key.is_empty() {
                let mut j = i + key.len();
                if j >= text.len() || !is_word(bytes[j] as char) {
                    while j < text.len() && bytes[j] == b' ' { j += 1; }
                    let sep = j < text.len() && (bytes[j] == b'=' || ((secret || path) && bytes[j] == b':'));
                    let bearer = secret && key == "bearer";
                    if sep || bearer || (secret && j > i + key.len()) {
                        if sep { j += 1; }
                        while j < text.len() && bytes[j] == b' ' { j += 1; }
                        if lower[j..].starts_with("bearer ") && !bearer { j += 7; }
                        let end = if j < text.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                            let q = bytes[j];
                            closing_quote(&text[j + 1..], q as char).map_or(text.len(), |p| j + 1 + p + 1)
                        } else if secret {
                            text[j..].find(|c: char| c.is_whitespace() || c == ',' || c == ';').map_or(text.len(), |p| j + p)
                        } else {
                            text[j..].find([',', ';']).map_or(text.len(), |p| j + p)
                        };
                        // "file=none success=false" keeps its fields, but only when everything after the sentinel is
                        // plain key=value fields; any other word may be a path.
                        let mut words = text[j..end].split_whitespace();
                        let empty_path = path && matches!(words.next(), None | Some("none" | "null" | "-"))
                            && words.all(|w| w.contains('=') && !w.contains(['/', '\\']));
                        if empty_path {
                            out.push_str(&text[i..j]);
                            i = j;
                            continue 'outer;
                        }
                        if end > j || sep {
                            out.push_str(&text[i..i + key.len()]);
                            out.push_str(if path { "=<path>" } else { "=<redacted>" });
                            i = end.max(j);
                            continue 'outer;
                        }
                    }
                }
            }
        }
        let c = text[i..].chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// Whitespace-separated tokens: paths, URLs, e-mails, IPv4, MAC addresses, UUIDs.
fn redact_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let ws = rest.len() - rest.trim_start().len();
        out.push_str(&rest[..ws]);
        rest = &rest[ws..];
        if rest.is_empty() { break; }
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let redacted = redact_token(&rest[..end]);
        rest = &rest[end..];
        let path = redacted.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '>').ends_with("<path>");
        if path && !redacted.ends_with([',', ';', ':']) {
            // Paths can contain spaces: absorb the file-name-like tail ("Clip 1.mp4") so it never leaks.
            if let Some((absorbed, trail)) = path_tail(rest) {
                out.push_str(redacted.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '>'));
                out.push_str(trail);
                rest = &rest[absorbed..];
                continue;
            }
        }
        out.push_str(&redacted);
    }
    out
}

/// Byte length of `rest` covering the furthest file-name-like token within the next 8, and that token's trailing
/// punctuation. Scanning stops at a token ending a clause (`,` `;` `:`) or one that starts a new path.
fn path_tail(rest: &str) -> Option<(usize, &str)> {
    let mut best = None;
    let mut offset = 0;
    for _ in 0..8 {
        let ws = rest[offset..].len() - rest[offset..].trim_start().len();
        let start = offset + ws;
        if start >= rest.len() { break; }
        let end = rest[start..].find(char::is_whitespace).map_or(rest.len(), |e| start + e);
        let token = &rest[start..end];
        if token.starts_with(['/', '\\', '~']) { break; }
        let core = token.trim_end_matches(|c: char| matches!(c, ')' | ']' | '}' | '"' | '\'' | '`' | ',' | ';' | '.' | ':'));
        let extension = core.rsplit_once('.').is_some_and(|(name, ext)| !name.is_empty() && (1..=5).contains(&ext.chars().count())
            && ext.starts_with(char::is_alphabetic) && ext.chars().all(char::is_alphanumeric));
        if core.contains(['/', '\\']) || extension {
            best = Some((end, &token[core.len()..]));
        }
        offset = end;
        if token.ends_with([',', ';', ':']) { break; }
    }
    best
}

/// Removes every path at or below a known private root (see `sanitize_line_with`).
fn redact_roots(text: &str, roots: &[&str]) -> String {
    let mut forms: Vec<(String, bool)> = Vec::new();
    for root in roots {
        let root = root.trim_end_matches(['/', '\\']);
        if root.chars().count() < 3 { continue; }   // never "/" or a bare drive
        forms.push((root.to_ascii_lowercase(), false));
        forms.push((percent_encode(root).to_ascii_lowercase(), true));
        if root.contains('\\') { forms.push((root.replace('\\', "\\\\").to_ascii_lowercase(), false)); }
    }
    if forms.is_empty() { return text.to_owned(); }
    forms.sort_by_key(|(form, _)| std::cmp::Reverse(form.len()));
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        // A literal root only starts a path at a boundary ("mirror/home/x" and URLs are not paths); encoded forms
        // follow their own `%2F`, so they need no left boundary.
        // An absolute path that merely continues into the root ("/run/host/home/x") is still a path.
        let word = &text[text[..i].rfind(|c: char| c.is_whitespace() || matches!(c, '=' | '"' | '\'' | '(' | '[')).map_or(0, |p| p + 1)..i];
        let bounded = word.starts_with(['/', '\\'])
            || text[..i].chars().next_back().is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.')));
        let hit = forms.iter().find(|(form, encoded)| (bounded || *encoded) && lower[i..].starts_with(form.as_str())
            && text[i + form.len()..].chars().next().is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))));
        let Some((_, encoded)) = hit else {
            let c = text[i..].chars().next().unwrap();
            out.push(c);
            i += c.len_utf8();
            continue;
        };
        // The opening quote may sit before a `file://` or `\\?\` prefix.
        let lead = out.rfind(['"', '\'']).filter(|q| {
            let prefix = out[q + 1..].to_ascii_lowercase();
            matches!(prefix.as_str(), "" | "file://" | "file://localhost" | "\\\\?\\")
        });
        let quote = lead.and_then(|q| out[q..].chars().next());
        let rest = &text[i..];
        let end = match quote {
            Some(q) => closing_quote(rest, q).unwrap_or(rest.len()),
            None if *encoded => rest.find(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '"' | '\'')).unwrap_or(rest.len()),
            // An apostrophe is part of a bare name ("Alice's Draft"); quoted values were handled above.
            None => rest.find([',', ';', '"']).unwrap_or(rest.len()),
        };
        out.push_str("<path>");
        i += end;
    }
    out
}

/// Byte offset of the first `quote` in `text` not escaped by a backslash.
fn closing_quote(text: &str, quote: char) -> Option<usize> {
    let mut escaped = false;
    for (index, c) in text.char_indices() {
        if escaped { escaped = false; } else if c == '\\' { escaped = true; } else if c == quote { return Some(index); }
    }
    None
}

/// `"..."` / `'...'` values that are paths (Rust `{:?}` paths, quoted engine fields) are removed whole, spaces included.
fn redact_quoted_paths(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(['"', '\'']) {
        let quote = rest[start..].chars().next().unwrap();
        let opens = rest[..start].chars().next_back().is_none_or(|c| c.is_whitespace() || matches!(c, '=' | ':' | '(' | '['));
        let inner = &rest[start + 1..];
        let end = closing_quote(inner, quote).unwrap_or(inner.len());
        let value = &inner[..end];
        let lower = value.to_ascii_lowercase();
        let path = value.starts_with('/') && value[1..].starts_with(|c: char| c.is_alphanumeric() || c == '.')
            || value.starts_with("~/") || value.starts_with("\\\\") || lower.starts_with("file://") || is_drive_path(value);
        out.push_str(&rest[..=start]);
        if opens && path {
            out.push_str("<path>");
            rest = &inner[end..];
        } else {
            rest = inner;
        }
    }
    out.push_str(rest);
    out
}

fn percent_encode(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn redact_token(token: &str) -> String {
    let lead: String = token.chars().take_while(|c| matches!(c, '(' | '[' | '{' | '"' | '\'' | '<' | '`')).collect();
    let rest = &token[lead.len()..];
    let core_end = rest.trim_end_matches(|c: char| matches!(c, ')' | ']' | '}' | '"' | '\'' | '>' | '`' | ',' | ';' | '.' | ':')).len();
    let (core, trail) = rest.split_at(core_end);
    let core_l = core.to_ascii_lowercase();
    let replacement = if core_l.starts_with("http://") || core_l.starts_with("https://") {
        Some("<url>")
    } else if core_l.contains("file://") || core.starts_with('/') && core.len() > 1 && core[1..].contains(|c: char| c.is_alphanumeric())
        || core.starts_with("~/") || core.starts_with("\\\\") || is_drive_path(core) {
        Some("<path>")
    } else if is_email(core) {
        Some("<email>")
    } else if is_ipv4(core) {
        Some("<ip>")
    } else if is_mac(core) {
        Some("<mac>")
    } else if is_uuid(core) {
        Some("<id>")
    } else if let Some(eq) = core.find('=').filter(|p| *p > 0) {
        // key=/path or key=https://... : keep the key, redact the value
        let value = redact_token(&core[eq + 1..]);
        if value.starts_with('<') && value.ends_with('>') { return format!("{lead}{}={value}{trail}", &core[..eq]); }
        None
    } else {
        None
    };
    match replacement {
        Some(r) => format!("{lead}{r}{trail}"),
        None => token.to_owned(),
    }
}

fn is_drive_path(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}
fn is_email(s: &str) -> bool {
    match s.split_once('@') {
        Some((l, r)) => !l.is_empty() && r.contains('.') && !r.starts_with('.') && !r.ends_with('.')
            && l.chars().all(|c| c.is_ascii_alphanumeric() || "._%+-".contains(c)) && r.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c)),
        None => false,
    }
}
fn is_ipv4(s: &str) -> bool {
    let host = s.rsplit_once(':').map_or(s, |(h, p)| if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() { h } else { s });
    let parts: Vec<&str> = host.split('.').collect();
    parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.chars().all(|c| c.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|v| v <= 255))
}
fn is_mac(s: &str) -> bool {
    let sep = if s.contains(':') { ':' } else { '-' };
    let parts: Vec<&str> = s.split(sep).collect();
    parts.len() == 6 && parts.iter().all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()))
}
fn is_uuid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5 && [8, 4, 4, 4, 12].iter().zip(&parts).all(|(n, p)| p.len() == *n && p.chars().all(|c| c.is_ascii_hexdigit()))
}

fn replace_word_ci(text: &str, word: &str, with: &str) -> String {
    let (lt, lw) = (text.to_lowercase(), word.to_lowercase());
    if lt.len() != text.len() { return text.to_owned(); }
    let mut out = String::new();
    let mut last = 0;
    let mut from = 0;
    while let Some(p) = lt[from..].find(&lw) {
        let s = from + p;
        let e = s + lw.len();
        let before = text[..s].chars().next_back().is_none_or(|c| !is_word(c));
        let after = text[e..].chars().next().is_none_or(|c| !is_word(c));
        if before && after {
            out.push_str(&text[last..s]);
            out.push_str(with);
            last = e;
        }
        from = e;
    }
    out.push_str(&text[last..]);
    out
}

/// One bundle entry.
pub struct Entry {
    pub name: String,
    pub text: String,
}

/// Bundle: README, `report.txt` (already sanitized by the caller through `sanitize_line`) and `log.txt`.
pub fn build_entries(report: &[String], log: &[String], identities: &[&str], private_roots: &[&str]) -> Vec<Entry> {
    let clean = |lines: &[String]| lines.iter().map(|l| sanitize_line_with(l, identities, private_roots)).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    vec![
        Entry { name: "README.txt".into(), text: README.into() },
        Entry { name: "report.txt".into(), text: clean(report) },
        Entry { name: "log.txt".into(), text: clean(log) },
    ]
}

/// Writes the bundle atomically (temp file in the same directory, then rename).
pub fn write_bundle(destination: &Path, entries: &[Entry]) -> io::Result<()> {
    let dir = destination.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let temp = dir.join(format!(".{}.{}.tmp", destination.file_name().map_or("diagnostics".into(), |n| n.to_string_lossy().into_owned()), std::process::id()));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        write_zip(&mut file, entries)?;
        file.sync_all()?;
        std::fs::rename(&temp, destination)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// Minimal ZIP (stored, UTF-8 names, fixed timestamp for reproducible output).
pub fn write_zip(out: &mut impl Write, entries: &[Entry]) -> io::Result<()> {
    let mut central = Vec::new();
    let mut offset = 0u32;
    for entry in entries {
        let data = entry.text.as_bytes();
        let (crc, size, name) = (crc32(data), data.len() as u32, entry.name.as_bytes());
        let mut local = Vec::new();
        local.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        local.extend_from_slice(&[20, 0, 0, 8, 0, 0, 0, 0, 0x21, 0]); // version, flags (UTF-8), stored, time, date 1980-01-01
        local.extend_from_slice(&crc.to_le_bytes());
        local.extend_from_slice(&size.to_le_bytes());
        local.extend_from_slice(&size.to_le_bytes());
        local.extend_from_slice(&(name.len() as u16).to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(name);
        out.write_all(&local)?;
        out.write_all(data)?;
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&[20, 0, 20, 0, 0, 8, 0, 0, 0, 0, 0x21, 0]);
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&[0; 8]); // extra, comment, disk, internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name);
        offset += (local.len() + data.len()) as u32;
    }
    out.write_all(&central)?;
    let mut end = Vec::new();
    end.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    end.extend_from_slice(&[0; 4]);
    end.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    end.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    end.extend_from_slice(&(central.len() as u32).to_le_bytes());
    end.extend_from_slice(&offset.to_le_bytes());
    end.extend_from_slice(&0u16.to_le_bytes());
    out.write_all(&end)
}
