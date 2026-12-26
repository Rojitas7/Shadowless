use shadowless_input::*;

fn ev(id: &str, down: bool, t: i64) -> InputEvent {
    InputEvent { id: id.into(), down, t_ms: t }
}

#[test]
fn every_builtin_layout_is_valid_with_a_nonempty_allowlist() {
    for id in BUILTIN_LAYOUT_IDS {
        let layout = Layout::builtin(id).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(layout.id, id);
        assert!(!layout.allowlist().is_empty());
    }
    assert!(Layout::builtin("none").is_err());
    assert!(Layout::builtin("../qwerty").is_err());
    assert!(Layout::builtin("qwerty-full").unwrap().records_typing_keys());
    assert!(!Layout::builtin("qwerty").unwrap().records_typing_keys());
}

#[test]
fn layout_validation_rejects_bad_input() {
    let good = r#"{"schema":1,"id":"x","name":"X","scope":"pad","width":2,"height":2,"elements":[{"id":"pad.south","label":"A","shape":"circle","x":0,"y":0,"w":1,"h":1}]}"#;
    assert!(Layout::from_slice(good.as_bytes()).is_ok());
    for bad in [
        good.replace("\"schema\":1", "\"schema\":2"),
        good.replace("pad.south", "key.A"),
        good.replace("\"w\":1,\"h\":1", "\"w\":9,\"h\":1"),
        good.replace("circle", "triangle"),
        good.replace("\"label\":\"A\"", "\"label\":\"toolongxx\""),
        good.replace("\"id\":\"x\"", "\"id\":\"none\""),
        good.replace("\"scope\":\"pad\"", "\"scope\":\"all\""),
        good.replace("\"elements\":[{", "\"elements\":[{\"id\":\"pad.south\",\"shape\":\"circle\",\"x\":0,\"y\":0,\"w\":1,\"h\":1},{"),
    ] {
        assert!(Layout::from_slice(bad.as_bytes()).is_err(), "{bad}");
    }
    assert!(Layout::from_slice(b"not json").is_err());
}

#[test]
fn recorder_round_trips_through_the_strict_reader_with_initial_held_state() {
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("clip.mp4");
    let mut recorder = InputRecorder::new("qwerty", 0);
    recorder.start();
    recorder.record(ev("key.w", true, 1000));
    recorder.record(ev("key.space", true, 1500));
    recorder.record(ev("key.space", false, 1600));
    recorder.record(ev("key.w", false, 2500));
    recorder.record(ev("key.bogus", true, 1700)); // outside the allowlist: dropped
    recorder.write_window_at(&clip, 1200, 3000, 3000).unwrap();
    let timeline = InputTimeline::load(&sidecar_path(&clip)).unwrap();
    assert_eq!(timeline.layout_id(), "qwerty");
    assert_eq!(timeline.duration_ms(), 1800);
    assert!(!timeline.truncated());
    // W was already held when the window opened.
    assert!(timeline.state_at(0).is_down("key.w"));
    assert!(!timeline.state_at(0).is_down("key.space"));
    assert!(timeline.state_at(300).is_down("key.space")); // 1500 - 1200
    assert!(!timeline.state_at(400).is_down("key.space"));
    assert!(!timeline.state_at(1300).is_down("key.w")); // 2500 - 1200
    // Seeking backwards is stateless.
    assert!(timeline.state_at(0).is_down("key.w"));
}

#[test]
fn reader_drops_foreign_ids_and_rejects_malformed_files() {
    let ok = r#"{"schema":1,"layout":"qwerty","durationMs":10,"events":[[0,"key.w",1],[5,"pad.south",1],[6,"key.w",0]]}"#;
    let timeline = InputTimeline::from_json(&serde_json::from_str(ok).unwrap()).unwrap();
    assert_eq!(timeline.event_count(), 2); // pad.south is not in the qwerty allowlist
    for bad in [
        r#"{"schema":2,"layout":"qwerty","events":[]}"#,
        r#"{"schema":1,"layout":"Qwerty","events":[]}"#,
        r#"{"schema":1,"layout":"custom","events":[]}"#,
        r#"{"schema":1,"layout":"qwerty","events":[[0,"key.w"]]}"#,
        r#"{"schema":1,"layout":"qwerty","events":[[0,"key.w",2]]}"#,
        r#"{"schema":1,"layout":"qwerty","events":[[-1,"key.w",1]]}"#,
        r#"{"schema":1,"layout":"qwerty","events":[[0,"KEY.W",1]]}"#,
    ] {
        assert!(InputTimeline::from_json(&serde_json::from_str(bad).unwrap()).is_err(), "{bad}");
    }
}

#[test]
fn retention_evicts_old_events_but_keeps_the_held_state() {
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("r.mp4");
    let mut recorder = InputRecorder::new("qwerty", 1000);
    recorder.start();
    recorder.record(ev("key.w", true, 100));
    recorder.record(ev("key.a", true, 5000)); // evicts the W press, which stays held
    recorder.write_window_at(&clip, 4900, 5200, 5200).unwrap();
    let timeline = InputTimeline::load(&sidecar_path(&clip)).unwrap();
    assert!(timeline.state_at(0).is_down("key.w"));
    assert!(timeline.state_at(200).is_down("key.a"));
}

#[test]
fn recorder_rejects_unknown_layouts_and_bad_windows_and_never_leaves_temp_files() {
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("c.mp4");
    let mut unknown = InputRecorder::new("nope", 0);
    unknown.start();
    assert!(unknown.write_window_at(&clip, 0, 10, 10).is_err());
    let mut recorder = InputRecorder::new("qwerty", 0);
    recorder.start();
    assert!(recorder.write_window_at(&clip, 10, 5, 10).is_err());
    // A missing directory fails without creating anything and without touching the clip.
    let missing = dir.path().join("missing/c.mp4");
    assert!(recorder.write_window_at(&missing, 0, 10, 10).is_err());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn recorder_ignores_events_before_start_and_after_stop() {
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("s.mp4");
    let mut recorder = InputRecorder::new("qwerty", 0);
    recorder.record(ev("key.w", true, 1));
    recorder.start();
    recorder.record(ev("key.a", true, 2));
    recorder.stop();
    recorder.record(ev("key.s", true, 3));
    recorder.write_window_at(&clip, 0, 10, 10).unwrap();
    let timeline = InputTimeline::load(&sidecar_path(&clip)).unwrap();
    assert_eq!(timeline.event_count(), 1);
}

#[test]
fn clip_windows() {
    assert_eq!(replay_clip_window(10_000, 3_000, 1_000), ClipWindow { start_ms: 7_000, end_ms: 10_000, valid: true });
    // Capture started more recently than the buffer length: shorter clip.
    assert_eq!(replay_clip_window(10_000, 30_000, 8_000), ClipWindow { start_ms: 8_000, end_ms: 10_000, valid: true });
    assert!(!replay_clip_window(10_000, 3_000, 0).valid);
    assert!(!replay_clip_window(500, 3_000, 1_000).valid);
    assert!(recording_clip_window(1_000, 2_000, false).valid);
    assert!(!recording_clip_window(1_000, 2_000, true).valid); // paused once
    assert!(!recording_clip_window(1_000, 500, false).valid);
}

#[test]
fn session_follows_capture_lifecycle_and_skips_unalignable_clips() {
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::Arc;
    let now = Arc::new(AtomicI64::new(1000));
    let clock = {
        let now = now.clone();
        move || now.load(Ordering::SeqCst)
    };
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("a.mp4");
    let mut s = SidecarSession::with_clock(clock);
    let state = SessionState { enabled: true, layout: "qwerty".into(), capture_active: true, recording_output: false, buffer_ms: 5000 };
    // Inactive until a capture runs.
    assert_eq!(s.write_clip(&clip, false), Outcome::Skipped);
    s.update(&state);
    assert!(s.active());
    assert!(s.allowlist().contains("key.w"));
    s.capture_started(false);
    now.store(2000, Ordering::SeqCst);
    s.record(ev("key.w", true, 2000));
    now.store(3000, Ordering::SeqCst);
    s.replay_save_requested(-1);
    assert_eq!(s.write_clip(&clip, false), Outcome::Written);
    let timeline = InputTimeline::load(&sidecar_path(&clip)).unwrap();
    assert_eq!(timeline.duration_ms(), 2000); // capture started 2s before the save, buffer is 5s
    // A recording that was paused once can no longer be aligned.
    let rec = dir.path().join("b.mp4");
    s.recording_started();
    s.recording_paused();
    assert_eq!(s.write_clip(&rec, true), Outcome::Skipped);
    assert!(!sidecar_path(&rec).exists());
    // Capture ending drops the history; a shutdown stays inactive.
    s.update(&SessionState { capture_active: false, ..state.clone() });
    assert!(!s.active());
    s.shutdown();
    s.update(&state);
    assert!(!s.active());
}

#[test]
fn changing_the_layout_starts_an_empty_history() {
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::Arc;
    let now = Arc::new(AtomicI64::new(1000));
    let clock = { let now = now.clone(); move || now.load(Ordering::SeqCst) };
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("l.mp4");
    let mut s = SidecarSession::with_clock(clock);
    let mut state = SessionState { enabled: true, layout: "qwerty".into(), capture_active: true, recording_output: true, buffer_ms: 0 };
    s.update(&state);
    s.capture_started(true);
    s.record(ev("key.w", true, 1100));
    state.layout = "arrows".into();
    s.update(&state);
    now.store(2000, Ordering::SeqCst);
    s.capture_started(true);
    s.recording_stop_requested();
    assert_eq!(s.write_clip(&clip, true), Outcome::Written);
    let timeline = InputTimeline::load(&sidecar_path(&clip)).unwrap();
    assert_eq!(timeline.layout_id(), "arrows");
    assert_eq!(timeline.event_count(), 0);
}

#[test]
fn compact_layout_geometry_round_trips_for_every_builtin() {
    for id in shadowless_input::BUILTIN_LAYOUT_IDS {
        let layout = shadowless_input::Layout::builtin(id).unwrap();
        let compact = layout.compact();
        let rows: Vec<Vec<&str>> = compact.split(';').map(|r| r.split('|').collect()).collect();
        assert_eq!(rows.len(), layout.elements.len(), "{id}");
        for (row, element) in rows.iter().zip(&layout.elements) {
            assert_eq!(row.len(), 7, "{id}: {row:?}");
            assert_eq!(row[0], element.id);
            assert_eq!(row[3].parse::<f64>().unwrap(), element.x);
            assert_eq!(row[6].parse::<f64>().unwrap(), element.h);
        }
        assert!(!compact.contains('"') && !compact.contains('\\'));
    }
}

#[cfg(unix)]
#[test]
fn sidecar_is_private_with_umask_0022() {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::CommandExt;
    const CHILD: &str = "SHADOWLESS_SIDECAR_UMASK_TEST";
    if std::env::var_os(CHILD).is_none() {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command.args(["--exact", "sidecar_is_private_with_umask_0022"]).env(CHILD, "1");
        // SAFETY: umask is async-signal-safe and affects only the child here.
        unsafe { command.pre_exec(|| { libc::umask(0o022); Ok(()) }); }
        let output = command.output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("clip.mp4");
    let mut recorder = InputRecorder::new("qwerty", 0);
    recorder.start();
    recorder.record(ev("key.w", true, 1000));
    recorder.write_window_at(&clip, 0, 2000, 2000).unwrap();
    let mode = std::fs::metadata(sidecar_path(&clip)).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn sidecar_does_not_unlink_an_existing_temp() {
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("clip.mp4");
    let temp = dir.path().join(format!(".clip.mp4.inputs.json.tmp-{}", std::process::id()));
    std::fs::write(&temp, b"another writer").unwrap();
    let mut recorder = InputRecorder::new("qwerty", 0);
    recorder.start();
    assert!(recorder.write_window_at(&clip, 0, 2000, 2000).is_err());
    assert_eq!(std::fs::read(temp).unwrap(), b"another writer");
}
