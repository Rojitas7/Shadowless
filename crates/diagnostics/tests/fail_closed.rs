//! The export never parses free text for paths: a log line keeps only its developer-written template, plus
//! placeholder values whose whole shape is known to be safe (numbers, booleans, timestamps, OS error codes).
use shadowless_diagnostics::{notice, recent_lines, render_template, strip_quoted};

const PRIVATE: [&str; 6] = ["Private", "Draft", "alex", "Secret", "Alice", "Confidential"];

fn assert_private_free(out: &str) {
    for word in PRIVATE {
        assert!(!out.contains(word), "leaked {word:?}: {out:?}");
    }
}

#[test]
fn placeholder_values_are_kept_only_when_their_whole_shape_is_safe() {
    let out = render_template(
        "Shadowless: spool scan skipped {}: {error}",
        "Shadowless: spool scan skipped /home/alex/Private Draft: Permission denied (os error 13)",
    );
    assert_eq!(out, "Shadowless: spool scan skipped <…>: <…>");
    assert_eq!(render_template("kept {} clips in {}ms ({ok})", "kept 3 clips in 25ms (true)"), "kept 3 clips in 25ms (true)");
    assert_eq!(render_template("at {}", "at 2026-12-11T05:21:18.259Z"), "at 2026-12-11T05:21:18.259Z");
    // A bare word can be a file name, so it is never kept.
    assert_eq!(render_template("saved {}", "saved Secret"), "saved <…>");
    assert_eq!(render_template("literal {{braces}} {}", "literal {braces} 7"), "literal {braces} 7");
}

#[test]
fn alignment_tricks_cannot_reveal_a_value() {
    // A value containing the following literal text: whatever the split, only template text and safe values remain.
    let out = render_template("a {} b {}", "a Secret b Alice b Confidential");
    assert_private_free(&out);
    // A line that does not match its template at all keeps only the template.
    assert_eq!(render_template("x {} y", "totally Secret different"), "x <…> y");
    assert_private_free(&render_template("{}{}", "Private Draft 12"));
}

#[test]
fn quoted_debug_and_json_strings_are_removed_whole() {
    let out = strip_quoted(r#"2026-12-11T05:21:18.259Z engine-audio finalized file="Alice \"Secret\" Draft.mp4" streams=2"#);
    assert_eq!(out, "2026-12-11T05:21:18.259Z engine-audio finalized file=<…> streams=2");
    // Keys go too: maps can be keyed by names. Structured JSON uses key-based redaction instead.
    assert_eq!(strip_quoted(r#"{"source":"error","detail":"C:\\Users\\alex\\x","ok":true}"#), "{<…>:<…>,<…>:<…>,<…>:true}");
    // An unterminated quote removes the rest of the line.
    assert_eq!(strip_quoted(r#"reason="Private Draft"#), "reason=<…>");
}

#[test]
fn notices_reach_the_export_ring_already_redacted() {
    let path = "/home/alex/Private Draft.mp4";
    let files = 3;
    notice!("Shadowless: kept {} ({files} files)", path);
    shadowless_diagnostics::note("free text from somewhere /home/alex/Secret");
    let lines = recent_lines();
    let [.., kept, free] = lines.as_slice() else { panic!("two lines") };
    assert_eq!(kept, "Shadowless: kept <…> (3 files)");
    assert_eq!(free, "<unstructured line omitted>");
    assert_private_free(&lines.join("\n"));
}

#[test]
fn rc9diagrev_renderer_cases_stay_redacted() {
    // A literal that occurs again inside the rest makes the split ambiguous: every later value is hidden.
    assert_eq!(render_template("x {} b {}", "x 8675309 b FixtureName b 7"), "x <…> b <…>");
    // OS error codes are small (errno); a long digit run inside free text is not one.
    assert_eq!(render_template("e {}", "e Fixture (os error 8675309)"), "e <…>");
    // rc9diag2: an "(os error N)" suffix inside free text is indistinguishable from a real one, so none is kept.
    assert_eq!(render_template("e {}", "e Fixture (os error 4321)"), "e <…>");
    assert_eq!(render_template("e {}", "e Permission denied (os error 13)"), "e <…>");
}
