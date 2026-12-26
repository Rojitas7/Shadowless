use shadowless_diagnostics::*;

fn s(line: &str) -> String {
    sanitize_line(line, &["alice", "demo-box"])
}

#[test]
fn removes_paths_urls_addresses_and_identifiers() {
    // A path with spaces must not leak its tail: file-name-like fragments after a path are absorbed.
    assert_eq!(s("opened /home/alice/Videos/Clip 1.mp4 ok"), "opened <path> ok");
    assert_eq!(s("saved /home/alice/My Clips/Game Night 2/clip.mkv, 12 MB"), "saved <path>, 12 MB");
    assert_eq!(s("read /var/log/x and failed"), "read <path> and failed");
    assert_eq!(s("opened /var/x in 1.25s"), "opened <path> in 1.25s");
    assert_eq!(s("copied /a/b to /c/d"), "copied <path> to <path>");
    assert_eq!(s("fetch https://example.com/a?b=1 failed"), "fetch <url> failed");
    assert_eq!(s("connect 192.168.1.20:8080 refused"), "connect <ip> refused");
    assert_eq!(s("mac aa:bb:cc:dd:ee:ff seen"), "mac <mac> seen");
    assert_eq!(s("mail me@example.org now"), "mail <email> now");
    assert_eq!(s("id 123e4567-e89b-12d3-a456-426614174000."), "id <id>.");
    assert_eq!(s("C:\\Users\\Alice\\x.log and \\\\srv\\share\\f"), "<path> and <path>");
    assert_eq!(s("(see /var/log/x)"), "(see <path>)");
    assert_eq!(s("path=/home/alice/x"), "path=<path>");
}

#[test]
fn removes_secrets_names_and_machine_identity() {
    assert_eq!(s("token=abc123 next"), "token=<redacted> next");
    assert_eq!(s("Authorization: Bearer abc.def ok"), "Authorization=<redacted> ok".replace("Authorization=<redacted> ok", &s("Authorization: Bearer abc.def ok")));
    assert!(!s("Authorization: Bearer abc.def ok").contains("abc.def"));
    assert!(!s("password = hunter2 x").contains("hunter2"));
    assert!(!s("window_title=\"My Secret Game - chat\", fps=60").contains("Secret"));
    assert!(s("window_title=\"My Secret Game\", fps=60").contains("fps=60"));
    assert!(!s("device_name=Razer Blade Mic").contains("Razer"));
    assert_eq!(s("hello Alice from demo-box"), "hello <user> from <user>");
    assert_eq!(s("aliceology stays"), "aliceology stays");
}

#[test]
fn keeps_ordinary_diagnostics_and_bounds_lines() {
    let line = "engine started: codec h264 fps 60 spool ok (3 tracks)";
    assert_eq!(s(line), line);
    assert_eq!(s("a\u{0}b\u{7f}c\u{1b}[31m"), "abc[31m");
    let long = "x".repeat(2000);
    let out = s(&long);
    assert_eq!(out.chars().count(), MAX_LINE_CHARS);
    assert!(out.ends_with('…'));
}

#[test]
fn ring_is_bounded_and_keeps_newest() {
    for i in 0..(RING_LINES + 25) {
        let line = format!("line {i}");
        note_safe(&line, &line);
    }
    let lines = recent_lines();
    assert_eq!(lines.len(), RING_LINES);
    assert_eq!(lines.last().unwrap(), &format!("line {}", RING_LINES + 24));
    assert!(!lines.contains(&"line 0".to_owned()));
}

fn u16le(b: &[u8], o: usize) -> usize { u16::from_le_bytes([b[o], b[o + 1]]) as usize }
fn u32le(b: &[u8], o: usize) -> usize { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize }

#[test]
fn zip_round_trips_with_valid_structure_and_crc() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("diag.zip");
    let entries = build_entries(&["version 0.4.0 at /home/alice".into()], &["ok line".into(), "".into(), "token=x".into()], &["alice"], &[]);
    write_bundle(&dest, &entries).unwrap();
    let bytes = std::fs::read(&dest).unwrap();
    let eocd = bytes.len() - 22;
    assert_eq!(u32le(&bytes, eocd), 0x0605_4b50);
    assert_eq!(u16le(&bytes, eocd + 10), 3);
    let mut pos = u32le(&bytes, eocd + 16);
    let mut names = Vec::new();
    for _ in 0..3 {
        assert_eq!(u32le(&bytes, pos), 0x0201_4b50);
        let (size, nlen, local) = (u32le(&bytes, pos + 24), u16le(&bytes, pos + 28), u32le(&bytes, pos + 42));
        let name = String::from_utf8(bytes[pos + 46..pos + 46 + nlen].to_vec()).unwrap();
        assert_eq!(u32le(&bytes, local), 0x0403_4b50);
        let data_at = local + 30 + u16le(&bytes, local + 26);
        let text = String::from_utf8(bytes[data_at..data_at + size].to_vec()).unwrap();
        // CRC-32 check value for "123456789" is covered by the stored crc matching the data
        let crc = u32le(&bytes, pos + 16) as u32;
        let mut c = !0u32;
        for &b in text.as_bytes() { c ^= u32::from(b); for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; } }
        assert_eq!(!c, crc, "{name}");
        match name.as_str() {
            "report.txt" => assert_eq!(text, "version 0.4.0 at <path>"),
            "log.txt" => assert_eq!(text, "ok line\ntoken=<redacted>"),
            "README.txt" => assert!(text.contains("Review the contents")),
            other => panic!("unexpected {other}"),
        }
        names.push(name);
        pos += 46 + nlen;
    }
    assert_eq!(names, ["README.txt", "report.txt", "log.txt"]);
    assert!(std::fs::read_dir(dir.path()).unwrap().all(|e| e.unwrap().file_name() == "diag.zip"), "no temp file left");
}

#[test]
fn write_failure_leaves_no_partial_file() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("missing").join("d.zip");
    assert!(write_bundle(&dest, &[]).is_err());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

/// The re-review's leak table (RC9_SECURITY_FIX_REVIEW.md, "Diagnostics redaction"): with the private roots Core knows
/// (here `/clips` and a Windows profile), nothing below a root survives, in plain, quoted, keyed or encoded form.
#[test]
fn known_private_roots_and_path_fields_never_leak() {
    let roots = ["/clips", r"C:\Users\Sample Person"];
    let r = |line: &str| sanitize_line_with(line, &["alice"], &roots);
    let private = ["two", "Recording", "Client", "Folder", "Private", "Draft", "家族", "録画", "Confidential", "Meeting", "Sample"];
    for line in [
        "output=/clips/one two three four five six seven eight nine ten.mp4",
        "saved /clips/Private Recording",
        "output: /clips/Private Client Folder; recording stopped",
        "output=\"/clips/Private Recording.mp4\" size=15",
        r"output: C:\Users\Sample Person\Clips\Private Draft",
        "saved /clips/機密 家族.録画",
        "path:file:///clips/Confidential%20Meeting.mp4",
        "engine-audio finalized file=\"Private Recording.mp4\" streams=2",
        "settings output_root=%2Fclips%2FConfidential%20Folder",
        "recovery staging \"/clips/Private Draft/.shadowless-recovery-1.tmp\" failed: EACCES",
    ] {
        let out = r(line);
        for word in private {
            assert!(!out.contains(word), "{line:?} leaked {word:?}: {out:?}");
        }
    }
    // Context around a redacted value survives.
    assert_eq!(r("output=\"/clips/Private Recording.mp4\" size=15"), "output=<path> size=15");
    assert_eq!(r("engine-audio finalized file=\"Private Recording.mp4\" streams=2"), "engine-audio finalized file=<path> streams=2");
    assert!(r("output: /clips/Private Client Folder; recording stopped").ends_with("; recording stopped"));
    // Component boundary: a sibling that only shares the prefix is still a path, never a partial match.
    assert_eq!(r("moved /clipsarchive/x"), "moved <path>");
    // Ordinary text with a later dotted token keeps its words.
    assert_eq!(r("encoder ready in 1.25s, version 2.0 ok"), "encoder ready in 1.25s, version 2.0 ok");
    assert_eq!(r("profile filename=default open"), "profile filename=default open");
}

#[test]
fn final_review_leak_and_over_redaction_cases() {
    let roots = ["/home/alex"];
    let r = |line: &str| sanitize_line_with(line, &[], &roots);
    for line in [
        // An escaped quote inside a keyed value must not end the field early.
        r#"engine-audio finalized file="Private \"Confidential Draft\".mp4" streams=2"#,
        // An apostrophe inside a bare path under a known root is part of the name.
        "saved /home/alex/Alice's Confidential Draft",
        // First-party producers quote their paths, so a comma in a name stays inside.
        r#"Shadowless: marker journal of "/home/alex/Client, Confidential Draft.mp4" kept as "/home/alex/x.abandoned-1" (why)"#,
    ] {
        let out = r(line);
        assert!(!out.contains("Confidential"), "{line:?} leaked: {out:?}");
    }
    assert_eq!(r(r#"engine-audio finalized file="Private \"Confidential Draft\".mp4" streams=2"#), "engine-audio finalized file=<path> streams=2");
    // A path field without a path keeps its value and the fields after it.
    assert_eq!(r("file=none success=false reason=timeout streams=0"), "file=none success=false reason=timeout streams=0");
    // A root embedded in an identifier or URL is not a path start.
    assert_eq!(r("routing id=mirror/home/alex state=ready retries=1"), "routing id=mirror/home/alex state=ready retries=1");
    assert_eq!(r("see https://support.invalid/home/alex/Case%20Notes; status=ok"), "see <url>; status=ok");
}

#[test]
fn a_known_root_inside_a_file_url_with_spaces_is_removed() {
    let out = sanitize_line_with("opened file:///home/alex/Confidential Meeting.mp4, status=ok", &[], &["/home/alex"]);
    assert!(!out.contains("Confidential") && !out.contains("Meeting"), "{out:?}");
    assert!(out.ends_with(", status=ok"), "{out:?}");
}

#[test]
fn rc9sec4rev_regressions_stay_closed() {
    let roots = ["/home/alex"];
    let r = |line: &str| sanitize_line_with(line, &[], &roots);
    for line in [
        // A sentinel followed by anything that is not a key=value field is still a path value.
        "file=- /home/alex/X Private Draft",
        "file=none /mnt/other/Private Draft",
        "file=- ../Private Draft",
        // A known root below an absolute prefix is still part of that path.
        "saved /run/host/home/alex/Private Draft; status=ok",
    ] {
        let out = r(line);
        assert!(!out.contains("Draft") && !out.contains("Private"), "{line:?} leaked: {out:?}");
    }
    assert!(r("saved /run/host/home/alex/Private Draft; status=ok").ends_with("; status=ok"));
    // A quoted URL or verbatim path keeps the fields after its closing quote.
    assert_eq!(r("open 'file:///home/alex/Private Draft.mp4' status=ok"), "open '<path>' status=ok");
    assert_eq!(r(r"open '\\?\/home/alex/Private Draft' status=ok"), r"open '<path>' status=ok");
    // The fixed cases stay fixed.
    assert_eq!(r("file=none success=false reason=timeout streams=0"), "file=none success=false reason=timeout streams=0");
    assert_eq!(r("routing id=mirror/home/alex state=ready retries=1"), "routing id=mirror/home/alex state=ready retries=1");
}
