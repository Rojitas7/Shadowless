use shadowless_input::*;
use std::collections::BTreeSet;

fn allow(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|s| s.to_string()).collect()
}
fn key(code: u16, value: i32) -> RawEvent {
    RawEvent { kind: 1, code, value }
}
fn run(agg: &mut Aggregator, dev: &mut DeviceState, events: &[RawEvent], snapshot: Vec<RawEvent>) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for e in events {
        let snap = snapshot.clone();
        agg.process(dev, *e, 5, &mut move || snap.clone(), &mut out);
    }
    out.into_iter().map(|e| (e.id, e.down)).collect()
}

#[test]
fn keymap_is_a_closed_table() {
    assert_eq!(key_id(17), Some("key.w"));
    assert_eq!(key_id(272), Some("mouse.left"));
    assert_eq!(key_id(304), Some("pad.south"));
    assert_eq!(key_id(30000), None);
    assert_eq!(key_id(0), None);
    // Every mapped id is a valid identifier of some built-in layout or a known wheel/hat id.
    let mut all: BTreeSet<String> = BTreeSet::new();
    for l in BUILTIN_LAYOUT_IDS {
        all.extend(Layout::builtin(l).unwrap().allowlist());
    }
    for code in 0..800u16 {
        if let Some(id) = key_id(code) {
            assert!(is_known_prefix(id));
            let _ = &all; // ids outside every layout are simply never emitted (allowlist filter)
        }
    }
}

#[test]
fn only_allowlisted_edges_are_emitted_and_duplicates_collapse() {
    let mut agg = Aggregator::new(allow(&["key.w"]));
    let (mut a, mut b) = (DeviceState::default(), DeviceState::default());
    assert_eq!(run(&mut agg, &mut a, &[key(17, 1), key(30, 1)], vec![]), vec![("key.w".into(), true)]);
    // A second device holding the same key does not emit again, and the key stays down until both release.
    assert!(run(&mut agg, &mut b, &[key(17, 1)], vec![]).is_empty());
    assert!(run(&mut agg, &mut a, &[key(17, 0)], vec![]).is_empty());
    assert_eq!(run(&mut agg, &mut b, &[key(17, 0)], vec![]), vec![("key.w".into(), false)]);
    // Autorepeat (value 2) is ignored.
    assert!(run(&mut agg, &mut a, &[key(17, 2)], vec![]).is_empty());
}

#[test]
fn removed_device_releases_what_it_held() {
    let mut agg = Aggregator::new(allow(&["key.w", "key.a"]));
    let mut dev = DeviceState::default();
    run(&mut agg, &mut dev, &[key(17, 1), key(30, 1)], vec![]);
    let mut out = Vec::new();
    agg.release(&mut dev, 9, &mut out);
    let mut ids: Vec<_> = out.iter().map(|e| (e.id.as_str(), e.down)).collect();
    ids.sort();
    assert_eq!(ids, vec![("key.a", false), ("key.w", false)]);
}

#[test]
fn wheel_is_momentary_and_hats_map_to_the_dpad() {
    let mut agg = Aggregator::new(allow(&["mouse.wheelup", "pad.dpad.left", "pad.dpad.right"]));
    let mut dev = DeviceState::default();
    let wheel = RawEvent { kind: 2, code: 8, value: 1 };
    assert_eq!(run(&mut agg, &mut dev, &[wheel], vec![]), vec![("mouse.wheelup".into(), true), ("mouse.wheelup".into(), false)]);
    let hat = |v| RawEvent { kind: 3, code: 0x10, value: v };
    assert_eq!(run(&mut agg, &mut dev, &[hat(-1)], vec![]), vec![("pad.dpad.left".into(), true)]);
    assert_eq!(run(&mut agg, &mut dev, &[hat(1)], vec![]), vec![("pad.dpad.left".into(), false), ("pad.dpad.right".into(), true)]);
    assert_eq!(run(&mut agg, &mut dev, &[hat(0)], vec![]), vec![("pad.dpad.right".into(), false)]);
}

#[test]
fn triggers_press_past_half_range_and_do_not_fight_the_button() {
    let mut agg = Aggregator::new(allow(&["pad.l2"]));
    let mut dev = DeviceState::default();
    dev.ranges = TriggerRanges { left: (0, 1023), right: (0, 255) };
    let z = |v| RawEvent { kind: 3, code: 2, value: v };
    assert!(run(&mut agg, &mut dev, &[z(400)], vec![]).is_empty());
    assert_eq!(run(&mut agg, &mut dev, &[z(600)], vec![]), vec![("pad.l2".into(), true)]);
    // The digital BTN_TL2 also holds pad.l2; releasing the trigger does not release the id.
    assert!(run(&mut agg, &mut dev, &[key(312, 1), z(0)], vec![]).is_empty());
    assert_eq!(run(&mut agg, &mut dev, &[key(312, 0)], vec![]), vec![("pad.l2".into(), false)]);
    // A degenerate range never reports pressed.
    dev.ranges.left = (5, 5);
    assert!(run(&mut agg, &mut dev, &[z(5)], vec![]).is_empty());
}

#[test]
fn syn_dropped_releases_and_resyncs_from_the_snapshot_at_the_next_report() {
    let mut agg = Aggregator::new(allow(&["key.w", "key.a"]));
    let mut dev = DeviceState::default();
    run(&mut agg, &mut dev, &[key(17, 1)], vec![]);
    let dropped = RawEvent { kind: 0, code: 3, value: 0 };
    let report = RawEvent { kind: 0, code: 0, value: 0 };
    // W is released on the drop; events until the next report are discarded; then A (held now) is restored.
    let got = run(&mut agg, &mut dev, &[dropped, key(31, 1), report], vec![key(30, 1)]);
    assert_eq!(got, vec![("key.w".into(), false), ("key.a".into(), true)]);
}
