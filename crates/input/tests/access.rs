#![cfg(unix)]
use shadowless_input::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}
fn key_caps(codes: &[usize]) -> String {
    let mut w = [0u64; 6];
    for c in codes {
        w[c / 64] |= 1u64 << (c % 64);
    }
    let mut words: Vec<String> = w.iter().rev().map(|x| format!("{x:x}")).collect();
    while words.len() > 1 && words[0] == "0" {
        words.remove(0);
    }
    words.join(" ")
}
#[allow(clippy::too_many_arguments)]
fn node(sys: &Path, dev: &Path, n: u32, name: &str, vendor: &str, product: &str, caps: &str, ev: &str, rel: &str, readable: bool) {
    let base = sys.join(format!("event{n}/device"));
    put(&base.join("name"), &format!("{name}\n"));
    put(&base.join("id/vendor"), &format!("{vendor}\n"));
    put(&base.join("id/product"), &format!("{product}\n"));
    put(&base.join("capabilities/key"), &format!("{caps}\n"));
    put(&base.join("capabilities/ev"), &format!("{ev}\n"));
    put(&base.join("capabilities/rel"), &format!("{rel}\n"));
    let node = dev.join(format!("event{n}"));
    put(&node, "");
    if !readable {
        fs::set_permissions(&node, fs::Permissions::from_mode(0)).unwrap();
    }
}
const KBD_EV: &str = "120013"; // EV_KEY|EV_REP... bit 20 set
const MOUSE_EV: &str = "17";
const REL_XY: &str = "903";

fn dirs() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let (sys, dev) = (t.path().join("sys"), t.path().join("dev"));
    (t, sys, dev)
}

#[test]
fn classifies_nodes_and_skips_everything_else() {
    let (_t, sys, dev) = dirs();
    node(&sys, &dev, 10, "MCHOSE Jet75-II", "41E4", "211A", &key_caps(&[28, 30, 44, 57]), KBD_EV, "0", true);
    node(&sys, &dev, 16, "Compx mouse", "373b", "111a", &key_caps(&[272, 273]), MOUSE_EV, REL_XY, true);
    node(&sys, &dev, 17, "Pad", "054c", "0ce6", &key_caps(&[304, 305]), "1b", "0", true);
    node(&sys, &dev, 0, "Power Button", "0000", "0001", &key_caps(&[116]), "3", "0", true);
    node(&sys, &dev, 5, "Evil;name", "zz;z", "0001", &key_caps(&[28, 30, 44]), KBD_EV, "0", true);
    node(&sys, &dev, 6, "virtual", "0000", "0000", &key_caps(&[28, 30, 44]), KBD_EV, "0", true);
    let d = enumerate(&sys, &dev);
    let t: Vec<String> = d.iter().map(AccessDevice::triple).collect();
    assert_eq!(t, vec!["41e4:211a:keyboard", "373b:111a:mouse", "054c:0ce6:gamepad"]);
    assert_eq!(triples(&d), vec!["054c:0ce6:gamepad", "373b:111a:mouse", "41e4:211a:keyboard"]);
}

#[test]
fn readability_comes_from_access_not_from_opening_nodes() {
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let (_t, sys, dev) = dirs();
    node(&sys, &dev, 1, "Kbd", "41e4", "211a", &key_caps(&[28, 30, 44]), KBD_EV, "0", true);
    node(&sys, &dev, 2, "Mouse", "373b", "111a", &key_caps(&[272]), MOUSE_EV, REL_XY, false);
    let d = enumerate(&sys, &dev);
    assert!(d[0].readable && !d[1].readable);
    assert!(!all_readable(&d) && all_readable(&d[..1]) && all_readable(&[]));
}

#[test]
fn groups_interfaces_into_one_physical_device_with_the_right_class() {
    let (_t, sys, dev) = dirs();
    // Keyboard with an extra consumer-control interface; a mouse with two pointer nodes and a keyboard interface.
    node(&sys, &dev, 10, "MCHOSE Jet75-II", "41e4", "211a", &key_caps(&[28, 30, 44]), KBD_EV, "0", true);
    node(&sys, &dev, 12, "MCHOSE Jet75-II Keyboard", "41e4", "211a", &key_caps(&[28, 30, 44]), KBD_EV, "0", true);
    node(&sys, &dev, 16, "Compx Wireless mouse 8k dongle", "373b", "111a", &key_caps(&[272]), MOUSE_EV, REL_XY, true);
    node(&sys, &dev, 17, "Compx Wireless mouse 8k dongle", "373b", "111a", &key_caps(&[272]), MOUSE_EV, REL_XY, true);
    node(&sys, &dev, 18, "Compx Wireless mouse 8k dongle Keyboard", "373b", "111a", &key_caps(&[28, 30, 44]), KBD_EV, "0", true);
    node(&sys, &dev, 20, "Pad", "054c", "0ce6", &key_caps(&[304]), "1b", "0", true);
    let groups = group_devices(&enumerate(&sys, &dev));
    assert_eq!(groups.len(), 3);
    assert_eq!(groups[0].triple(), "41e4:211a:keyboard");
    assert_eq!(groups[0].name, "MCHOSE Jet75-II");
    assert!(groups[0].alternatives.is_empty());
    assert_eq!(groups[1].triple(), "373b:111a:mouse");
    assert_eq!(groups[1].name, "Compx Wireless mouse 8k dongle");
    assert!(groups[1].alternatives.is_empty());
    assert_eq!(groups[2].triple(), "054c:0ce6:gamepad");
    assert_eq!(triples(&groups).len(), 3, "exactly one grant per physical device");
    assert_eq!(primary_nodes(&enumerate(&sys, &dev)).len(), 3);
}

#[test]
fn true_hybrids_keep_their_alternative_available() {
    let (_t, sys, dev) = dirs();
    node(&sys, &dev, 1, "Odd Thing", "1234", "abcd", &key_caps(&[28, 30, 44]), KBD_EV, "0", true);
    node(&sys, &dev, 2, "Odd Thing", "1234", "abcd", &key_caps(&[272]), MOUSE_EV, REL_XY, true);
    let groups = group_devices(&enumerate(&sys, &dev));
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].triple(), "1234:abcd:keyboard");
    assert_eq!(groups[0].alternatives, vec![Class::Mouse]);
    assert_eq!(groups[0].as_class(Class::Mouse).triple(), "1234:abcd:mouse");
}

#[test]
fn group_readability_requires_every_node_of_the_chosen_class() {
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let (_t, sys, dev) = dirs();
    node(&sys, &dev, 1, "Kbd", "41e4", "211a", &key_caps(&[28, 30, 44]), KBD_EV, "0", true);
    node(&sys, &dev, 2, "Kbd", "41e4", "211a", &key_caps(&[28, 30, 44]), KBD_EV, "0", false);
    assert!(!group_devices(&enumerate(&sys, &dev))[0].readable);
}

#[test]
fn triples_reject_injection() {
    for bad in ["41e4:211a:keyboard;rm", "41E4:211a:keyboard", "41e4:211a:keyboard\n", "41e4:211a:tablet", "41e4:211:keyboard", "41e4:211a", "../../x:0000:mouse", " 41e4:211a:mouse", ""] {
        assert!(!valid_triple(bad), "{bad:?}");
    }
    assert!(valid_triple("41e4:211a:keyboard"));
}

#[test]
fn exit_codes_map_to_user_outcomes() {
    use AccessResult as R;
    assert_eq!(result_for_exit(Some(0), ""), R::Granted);
    assert_eq!(result_for_exit(Some(126), "Error executing command as another user: Request dismissed"), R::Cancelled);
    assert_eq!(result_for_exit(Some(126), ""), R::Cancelled);
    assert_eq!(result_for_exit(Some(127), "Error executing command as another user: Not authorized\nThis incident has been reported."), R::NotAuthorized);
    assert_eq!(result_for_exit(Some(127), "Error executing command as another user: No authentication agent found."), R::NoAgent);
    assert_eq!(result_for_exit(Some(127), "Error getting authority: Error initializing authority: Could not connect"), R::PolkitUnavailable);
    assert_eq!(result_for_exit(Some(127), "pkexec must be setuid root"), R::PolkitUnavailable);
    assert_eq!(result_for_exit(Some(127), ""), R::Failed); // unknown 127 is never reported as a cancel
    assert_eq!(result_for_exit(Some(126), "sh: /run/shadowless-input.x/h: Permission denied"), R::HelperBlocked);
    assert_eq!(result_for_exit(Some(127), "sh: line 1: /run/x/h: No such file or directory"), R::HelperBlocked);
    assert_eq!(result_for_exit(Some(2), ""), R::Failed);
    assert_eq!(result_for_exit(Some(3), ""), R::Failed);
    assert_eq!(result_for_exit(Some(4), ""), R::AppliedNeedsReload);
    assert_eq!(result_for_exit(None, ""), R::Failed);
}

#[test]
fn every_failure_class_has_its_own_plain_message() {
    use AccessResult as R;
    let mut seen = std::collections::BTreeSet::new();
    for r in [R::Granted, R::Cancelled, R::Unavailable, R::NoAgent, R::NotAuthorized, R::PolkitUnavailable, R::HelperBlocked, R::AppliedNeedsReload, R::Failed] {
        let m = message_for(r, 1);
        assert!(!m.is_empty() && seen.insert(m.clone()));
        assert!(!m.contains("raw output"));
    }
    assert!(message_for(R::NotAuthorized, 127).contains("did not authorize"));
    assert!(!message_for(R::NotAuthorized, 127).to_lowercase().contains("cancel"));
    assert!(message_for(R::Failed, 2).to_lowercase().contains("nothing was changed"));
    assert!(message_for(R::Failed, 3).contains("read-only"));
    assert!(message_for(R::Failed, 9).contains("error 9"));
    assert!(message_for(R::AppliedNeedsReload, 4).contains("Reconnect"));
}

fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    path
}

#[test]
fn grant_streams_a_hash_checked_helper_instead_of_running_a_user_copy() {
    let t = tempfile::tempdir().unwrap();
    let log = t.path().join("log");
    let out = t.path().join("ran");
    // The fake launcher plays pkexec: it just runs its arguments as the same user.
    let launcher = script(t.path(), "pkexec", &format!("printf '%s\\n' \"$@\" > {}; exec \"$@\"", log.display()));
    let helper = script(t.path(), "helper", &format!("echo \"$@\" > {}", out.display()));
    let access = InputAccess::for_testing(launcher, helper.clone(), t.path().join("rule"), t.path().to_path_buf());
    let good = enumerate_one("41e4", "211a", Class::Keyboard);
    let evil = AccessDevice { vendor: "zz;z".into(), ..enumerate_one("41e4", "211a", Class::Keyboard) };
    let outcome = access.grant(&[good, evil]);
    assert_eq!(outcome.result, AccessResult::Granted, "{}", outcome.diagnostics);
    let lines: Vec<String> = fs::read_to_string(&log).unwrap().lines().map(String::from).collect();
    assert!(lines[0] == "/usr/bin/sh" || lines[0] == "/bin/sh", "a root-owned interpreter, never the user's copy");
    assert_eq!(lines[1], "-c");
    assert!(!lines.iter().any(|l| l == helper.to_str().unwrap()), "the helper path is not what gets authorized");
    assert_eq!(lines[4].len(), 64, "sha256 of the helper, fixed in argv");
    assert_eq!(&lines[6..], ["install", "41e4:211a:keyboard"], "the malformed device never reached the command line");
    assert_eq!(fs::read_to_string(&out).unwrap().trim(), "install 41e4:211a:keyboard");
    let leftovers = fs::read_dir(t.path()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("shadowless-input.")).count();
    assert_eq!(leftovers, 0, "the private staging directory is removed afterwards");
}

fn enumerate_one(vendor: &str, product: &str, class: Class) -> AccessDevice {
    AccessDevice { name: "x".into(), vendor: vendor.into(), product: product.into(), node: "/dev/input/event0".into(), class, event_number: 0, readable: true, members: vec![], alternatives: vec![] }
}

#[test]
fn a_tampered_helper_stream_is_rejected_before_it_runs() {
    let t = tempfile::tempdir().unwrap();
    let out = t.path().join("ran");
    // A launcher that swaps stdin for different bytes, as an attacker racing the stream would.
    let launcher = script(t.path(), "pkexec", &format!("printf '#!/bin/sh\\ntouch {}.pwned\\n' | \"$@\"", out.display()));
    let helper = script(t.path(), "helper", "exit 0");
    let access = InputAccess::for_testing(launcher, helper, t.path().join("rule"), t.path().to_path_buf());
    let outcome = access.grant(&[enumerate_one("41e4", "211a", Class::Keyboard)]);
    assert_eq!(outcome.result, AccessResult::Failed, "{}", outcome.diagnostics);
    assert!(!PathBuf::from(format!("{}.pwned", out.display())).exists(), "the substituted program never executed");
}

#[test]
fn only_root_controlled_helpers_run_in_place() {
    let t = tempfile::tempdir().unwrap();
    assert!(!root_controlled(&script(t.path(), "helper", "exit 0")), "user-writable: must be staged, never trusted by path");
    assert!(!root_controlled(Path::new("/nonexistent/helper")));
    let link = t.path().join("link");
    std::os::unix::fs::symlink("/usr/bin/env", &link).unwrap();
    assert!(!root_controlled(&link), "symlinks are never trusted");
}

#[test]
fn dismissed_dialog_agent_and_helper_failures_surface_plainly() {
    let t = tempfile::tempdir().unwrap();
    let helper = script(t.path(), "helper", "exit 0");
    let cases = [
        ("echo 'Error executing command as another user: Request dismissed' >&2; exit 126", AccessResult::Cancelled),
        ("echo 'Error executing command as another user: No authentication agent found.' >&2; exit 127", AccessResult::NoAgent),
        ("echo 'udev reload failed' >&2; exit 4", AccessResult::AppliedNeedsReload),
    ];
    for (body, want) in cases {
        let launcher = script(t.path(), "pkexec", body);
        let access = InputAccess::for_testing(launcher, helper.clone(), t.path().join("rule"), t.path().to_path_buf());
        let outcome = access.revoke();
        assert_eq!(outcome.result, want, "{body}");
        assert!(outcome.diagnostics.contains("exit code"));
    }
    let none = InputAccess::for_testing(t.path().join("missing"), helper, t.path().join("rule"), t.path().to_path_buf());
    assert_eq!(none.revoke().result, AccessResult::Failed); // the launcher could not be started
    assert_eq!(none.grant(&[]).result, AccessResult::Failed);
}

#[test]
fn removal_has_distinct_success_and_pending_cleanup_outcomes() {
    let dir = tempfile::tempdir().unwrap();
    let helper = script(dir.path(), "helper", "exit 0");
    let rule = dir.path().join("rule");
    let success = script(dir.path(), "launcher-ok", "exit 0");
    let access = InputAccess::for_testing(success, helper.clone(), rule.clone(), dir.path().into());
    let removed = access.revoke();
    assert_eq!(removed.result, AccessResult::Removed);
    assert_eq!(removed.message, "Input access removed.");
    let failure = script(dir.path(), "launcher-failed", "exit 5");
    let access = InputAccess::for_testing(failure, helper, rule, dir.path().into());
    let pending = access.revoke();
    assert_eq!(pending.result, AccessResult::CleanupPending);
    assert_eq!(pending.message, "Input access removal is incomplete. Select Revoke access to try again.");
}

#[test]
fn pending_inventory_takes_precedence_over_sync_and_reload_errors() {
    let dir = tempfile::tempdir().unwrap();
    let helper = script(dir.path(), "helper", "exit 0");
    let rule = dir.path().join("rule");
    let pending = dir.path().join("rule.pending");
    for code in [3, 4] {
        let reported = result_for_exit(Some(code), "{\"ok\":false,\"installed\":false,\"cleanup_pending\":true}\n");
        assert_eq!(reported, AccessResult::CleanupPending);
        std::fs::write(&pending, "cleanup inventory").unwrap();
        let launcher = script(dir.path(), "launcher", &format!("exit {code}"));
        let access = InputAccess::for_testing(launcher, helper.clone(), rule.clone(), dir.path().into());
        let outcome = access.revoke();
        assert_eq!(outcome.result, AccessResult::CleanupPending, "exit {code}");
        assert_eq!(outcome.message, message_for(AccessResult::CleanupPending, code));
        std::fs::remove_file(&pending).unwrap();
        let expected = if code == 3 { AccessResult::Failed } else { AccessResult::AppliedNeedsReload };
        assert_eq!(access.revoke().result, expected);
    }
}

#[test]
fn a_revocation_whose_persistence_is_unconfirmed_still_ends_access_now() {
    use AccessResult as R;
    let output = r#"{"ok":false,"installed":false,"revoked":true,"error":"Input access was removed, but the change could not be confirmed on disk"}"#;
    let result = result_for_exit(Some(6), output);
    assert_eq!(result, R::RemovedUnconfirmed);
    // Core stops the reader for every outcome where access already ended, and keeps it otherwise.
    for ended in [R::Removed, R::RemovedUnconfirmed, R::AppliedNeedsReload, R::CleanupPending] {
        assert!(ended.access_ended(), "{ended:?}");
    }
    for kept in [R::Granted, R::Cancelled, R::Failed, R::NotAuthorized] {
        assert!(!kept.access_ended(), "{kept:?}");
    }
    let message = message_for(result, 6);
    assert!(message.contains("removed for this session") && message.contains("not confirm"), "{message}");
    assert!(!message.contains("Input access removed."), "never claims durable completion: {message}");
}
