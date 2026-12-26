//! Peripheral input access: enumerates input nodes from sysfs (never opening a device node), groups them into
//! physical devices, and runs the one-time, user-authorized permission setup through `pkexec` and the small
//! `shadowless-input-setup` helper. Nothing here runs as root; declining the system dialog leaves Shadowless fully
//! working without input capture. Ported from `linux/overlays/input/access/input_access.cpp`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const RULE_FILE: &str = "/etc/udev/rules.d/71-shadowless-input-access.rules";
const KEY_A: usize = 30;
const KEY_Z: usize = 44;
const KEY_ENTER: usize = 28;
const BTN_LEFT: usize = 272;
const BTN_SOUTH: usize = 304;
const BTN_EAST: usize = 305;
const MAX_GRANT: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    Keyboard,
    Mouse,
    Gamepad,
}
impl Class {
    pub fn name(self) -> &'static str {
        match self {
            Class::Keyboard => "keyboard",
            Class::Mouse => "mouse",
            Class::Gamepad => "gamepad",
        }
    }
}

/// One input node as seen in sysfs (name, USB/BT ids, class from key capabilities, readable by this user), or a
/// group of nodes of one physical device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessDevice {
    pub name: String,
    pub vendor: String,
    pub product: String,
    pub node: PathBuf,
    pub class: Class,
    pub event_number: u32,
    pub readable: bool,
    /// Group only: every classified node of the physical device.
    pub members: Vec<AccessDevice>,
    /// Group only: other classes with verified nodes (hybrid devices).
    pub alternatives: Vec<Class>,
}

impl AccessDevice {
    /// Groups nodes of one physical device.
    pub fn identity(&self) -> String {
        format!("{}:{}", self.vendor, self.product)
    }
    /// `41e4:211a:keyboard`, the helper's argument.
    pub fn triple(&self) -> String {
        format!("{}:{}:{}", self.vendor, self.product, self.class.name())
    }
    /// Group only: the same device seen as another verified class.
    pub fn as_class(&self, other: Class) -> AccessDevice {
        let mut result = self.clone();
        result.class = other;
        let matching: Vec<&AccessDevice> = self.members.iter().filter(|m| m.class == other).collect();
        result.readable = !matching.is_empty() && matching.iter().all(|m| m.readable);
        result.alternatives.clear();
        for member in &self.members {
            if member.class != other && !result.alternatives.contains(&member.class) {
                result.alternatives.push(member.class);
            }
        }
        result
    }
}

/// `^[0-9a-f]{4}:[0-9a-f]{4}:(keyboard|mouse|gamepad)$`
pub fn valid_triple(triple: &str) -> bool {
    let parts: Vec<&str> = triple.split(':').collect();
    let hex4 = |s: &str| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    parts.len() == 3 && hex4(parts[0]) && hex4(parts[1]) && matches!(parts[2], "keyboard" | "mouse" | "gamepad")
}

fn attribute(path: &Path) -> String {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(path) else { return String::new() };
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return String::new();
    }
    let mut text = String::new();
    let _ = file.take(4096).read_to_string(&mut text);
    text.trim().to_owned()
}

/// sysfs prints capability words as hex, highest word first, one machine word each.
fn has_key(words: &[&str], code: usize) -> bool {
    let bits = usize::BITS as usize;
    let index = code / bits;
    if index >= words.len() {
        return false;
    }
    u64::from_str_radix(words[words.len() - 1 - index], 16).is_ok_and(|word| (word >> (code % bits)) & 1 == 1)
}

/// Reads `<sys_root>/event*/device` only (no device node is opened). Nodes that are neither keyboard, mouse nor
/// gamepad, and virtual or anonymous devices, are skipped.
pub fn enumerate(sys_root: &Path, dev_root: &Path) -> Vec<AccessDevice> {
    let mut names: Vec<(u32, String)> = std::fs::read_dir(sys_root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let number = name.strip_prefix("event")?;
            (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then(|| number.parse().ok().map(|n| (n, name.clone()))).flatten()
        })
        .collect();
    names.sort_by(|a, b| a.1.cmp(&b.1)); // by name, like QDir::Name
    let mut devices = Vec::new();
    for (number, entry) in names {
        let base = sys_root.join(&entry).join("device");
        let name: String = attribute(&base.join("name")).chars().filter(|c| !c.is_control()).take(80).collect();
        let vendor = attribute(&base.join("id/vendor")).to_lowercase();
        let product = attribute(&base.join("id/product")).to_lowercase();
        let key_text = attribute(&base.join("capabilities/key"));
        let keys: Vec<&str> = key_text.split_whitespace().collect();
        let ev = u64::from_str_radix(&attribute(&base.join("capabilities/ev")), 16).ok();
        let rel = u64::from_str_radix(&attribute(&base.join("capabilities/rel")), 16).ok();
        let repeats = ev.is_some_and(|b| (b >> 20) & 1 == 1); // EV_REP: only real keyboards autorepeat
        let pointer = rel.is_some_and(|b| b & 3 == 3); // REL_X and REL_Y: excludes touchpads and tablets
        let class = if has_key(&keys, BTN_SOUTH) || has_key(&keys, BTN_EAST) {
            Class::Gamepad
        } else if repeats && has_key(&keys, KEY_A) && has_key(&keys, KEY_Z) && has_key(&keys, KEY_ENTER) {
            Class::Keyboard
        } else if pointer && has_key(&keys, BTN_LEFT) {
            Class::Mouse
        } else {
            continue;
        };
        let node = dev_root.join(&entry);
        let device = AccessDevice { name, vendor, product, node, class, event_number: number, readable: false, members: vec![], alternatives: vec![] };
        // A rule for an anonymous 0000:0000 device would match every virtual device.
        if !valid_triple(&device.triple()) || (device.vendor == "0000" && device.product == "0000") {
            continue;
        }
        let readable = access_ok(&device.node);
        devices.push(AccessDevice { readable, ..device });
    }
    devices
}

fn access_ok(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes())
        // SAFETY: valid NUL-terminated path.
        .is_ok_and(|c| unsafe { libc::access(c.as_ptr(), libc::R_OK) } == 0)
}

fn contains_word(text: &str, words: &[&str]) -> bool {
    let lower = text.to_lowercase();
    lower.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| words.contains(&w))
}

/// One entry per physical device (vendor:product) with its most likely class decided automatically from verified
/// capabilities and the device's own name. Extra HID interfaces (vendor, consumer, radio control) are folded in.
pub fn group_devices(nodes: &[AccessDevice]) -> Vec<AccessDevice> {
    let mut order: Vec<String> = Vec::new();
    let mut by_identity: BTreeMap<String, Vec<AccessDevice>> = BTreeMap::new();
    for node in nodes {
        let identity = node.identity();
        if !by_identity.contains_key(&identity) {
            order.push(identity.clone());
        }
        by_identity.entry(identity).or_default().push(node.clone());
    }
    let mut groups = Vec::new();
    for identity in order {
        let members = &by_identity[&identity];
        let count = |c: Class| members.iter().filter(|m| m.class == c).count();
        let (keyboards, mice, pads) = (count(Class::Keyboard), count(Class::Mouse), count(Class::Gamepad));
        let base = members.iter().map(|m| &m.name).min_by_key(|n| n.chars().count()).cloned().unwrap_or_default();
        let mouse_name = contains_word(&base, &["mouse", "mice", "trackball"]);
        let keyboard_name = contains_word(&base, &["keyboard", "keypad"]);
        let mut confident = true;
        let chosen = if pads > 0 {
            Class::Gamepad
        } else if mice > 0 && keyboards == 0 {
            Class::Mouse
        } else if mice == 0 {
            Class::Keyboard
        } else if mouse_name && !keyboard_name {
            Class::Mouse
        } else if keyboard_name && !mouse_name {
            Class::Keyboard
        } else if mice != keyboards {
            if mice > keyboards { Class::Mouse } else { Class::Keyboard } // the larger interface set wins
        } else {
            confident = false; // true hybrid: keep the keyboard default and offer the alternative
            Class::Keyboard
        };
        let mut group = members[0].clone();
        group.name = base;
        group.members = members.clone();
        group.event_number = members.iter().map(|m| m.event_number).min().unwrap_or(0);
        let mut group = group.as_class(chosen);
        if confident {
            group.alternatives.clear();
        }
        groups.push(group);
    }
    groups
}

/// Triples for the devices to grant: unique, valid, sorted; hostile or malformed ids are dropped.
pub fn triples(devices: &[AccessDevice]) -> Vec<String> {
    devices.iter().map(AccessDevice::triple).filter(|t| valid_triple(t)).collect::<BTreeSet<_>>().into_iter().collect()
}

/// The node of each physical device that the user most likely means (lowest event number).
pub fn primary_nodes(devices: &[AccessDevice]) -> Vec<AccessDevice> {
    let mut sorted = devices.to_vec();
    sorted.sort_by_key(|d| d.event_number);
    let mut seen = BTreeSet::new();
    sorted.into_iter().filter(|d| seen.insert(d.identity())).collect()
}

pub fn all_readable(devices: &[AccessDevice]) -> bool {
    devices.iter().all(|d| d.readable)
}

/// True when root controls the file and every directory above it, so nobody else can swap it between
/// authorization and execution. Symlinks are never trusted.
pub fn root_controlled(path: &Path) -> bool {
    let mut current = match std::path::absolute(path) {
        Ok(p) => p,
        Err(_) => return false,
    };
    loop {
        let Ok(meta) = std::fs::symlink_metadata(&current) else { return false };
        if meta.uid() != 0 || meta.mode() & 0o022 != 0 || meta.file_type().is_symlink() {
            return false;
        }
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => return true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessResult {
    Granted,
    Removed,
    /// Access ended for this session, but the system could not confirm the removal is saved (helper exit 6).
    RemovedUnconfirmed,
    CleanupPending,
    /// The user dismissed the system dialog (the only case that is not a problem).
    Cancelled,
    Failed,
    Unavailable,
    /// No polkit authentication agent runs in this session.
    NoAgent,
    /// Authentication was refused or the user is not allowed.
    NotAuthorized,
    /// polkit/pkexec itself is missing or broken.
    PolkitUnavailable,
    /// The system would not run the setup tool (for example a noexec mount).
    HelperBlocked,
    /// The access rule was written but udev did not apply it yet.
    AppliedNeedsReload,
}

impl AccessResult {
    /// The device access already ended, so Core must stop the reader now (fresh opens re-check permissions).
    pub fn access_ended(self) -> bool {
        matches!(self, Self::Removed | Self::RemovedUnconfirmed | Self::AppliedNeedsReload | Self::CleanupPending)
    }
}

/// pkexec exits 126 when the dialog is dismissed and 127 for every other refusal or error, so the merged
/// stdout/stderr is needed to tell them apart. Helper exit codes: 2 invalid request, 3 I/O error, 4 rule written
/// but udev reload failed, 5 incomplete ACL cleanup, 6 removed but not confirmed on disk. `exit_code` is `None` when the process did not exit normally.
pub fn result_for_exit(exit_code: Option<i32>, output: &str) -> AccessResult {
    let Some(code) = exit_code else { return AccessResult::Failed };
    if code == 0 {
        return AccessResult::Granted;
    }
    if matches!(code, 3 | 4)
        && output.lines().next()
            .and_then(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .is_some_and(|state| state["cleanup_pending"].as_bool() == Some(true))
    {
        return AccessResult::CleanupPending;
    }
    let text = output.to_lowercase();
    let has = |needle: &str| text.contains(needle);
    if code == 126 || code == 127 {
        if has("authentication agent") {
            return AccessResult::NoAgent;
        }
        if has("not authorized") || has("authentication failed") || has("authentication error") {
            return AccessResult::NotAuthorized;
        }
        if has("error getting authority") || has("must be setuid root") || has("polkit") || has("pkexec: command not found") {
            return AccessResult::PolkitUnavailable;
        }
        if ["permission denied", "not executable", "noexec", "operation not permitted", "no such file", "not found", "sha256"].iter().any(|n| has(n)) {
            return AccessResult::HelperBlocked;
        }
        // sh also returns 126 when it cannot execute the staged helper, so the tool output decides above.
        return if code == 126 { AccessResult::Cancelled } else { AccessResult::Failed };
    }
    match code {
        4 => AccessResult::AppliedNeedsReload,
        6 => AccessResult::RemovedUnconfirmed,
        5 => AccessResult::CleanupPending,
        _ => AccessResult::Failed,
    }
}

pub fn message_for(result: AccessResult, exit_code: i32) -> String {
    match result {
        AccessResult::Granted => "Input access enabled.".into(),
        AccessResult::Removed => "Input access removed.".into(),
        AccessResult::RemovedUnconfirmed => "Input access was removed for this session, but your system could not confirm the change was saved. If Shadowless reports the removal as incomplete after a restart, select Revoke access again.".into(),
        AccessResult::CleanupPending => "Input access removal is incomplete. Select Revoke access to try again.".into(),
        AccessResult::Cancelled => "Authorization was cancelled. Shadowless works normally without input capture.".into(),
        AccessResult::NoAgent => "Your desktop has no authentication agent, so the system cannot show its password dialog. Start one (Hyprland: hyprpolkitagent; others: polkit-kde-agent, polkit-gnome) or use the manual steps below.".into(),
        AccessResult::NotAuthorized => "Your system did not authorize the change (wrong password, or this account is not allowed to administer the system). Try again, or ask an administrator. Shadowless works normally without input capture.".into(),
        AccessResult::PolkitUnavailable => "The system authorization service (polkit) is not available, so the access cannot be set up here. Install or start polkit, or use the manual steps below. Shadowless works normally without input capture.".into(),
        AccessResult::HelperBlocked => "Your system would not let the setup tool run (for example a read-only or no-execute mount). Use the manual steps below. Shadowless works normally without input capture.".into(),
        AccessResult::AppliedNeedsReload => "The change was saved, but your system has not applied it yet. Reconnect the devices, or sign out and back in.".into(),
        AccessResult::Unavailable => "Automatic setup is not available on this system.".into(),
        AccessResult::Failed => match exit_code {
            2 => "The setup tool rejected the request, so nothing was changed. This is a bug in Shadowless; the manual steps below still work.".into(),
            3 => "Could not save the access rule (the system rules folder may be read-only). Nothing was changed. Use the manual steps below.".into(),
            _ => format!("The setup did not finish (error {exit_code}). Nothing was changed; Shadowless works normally without input capture."),
        },
    }
}

/// Runs as root through pkexec when the helper is not root-owned (AppImage, dev builds). Root, not the user,
/// creates the directory and file, the helper bytes arrive on stdin, and they must match the hash passed in the
/// (unforgeable) argv. A user-controlled copy of the helper is therefore never executed as root, and nothing can
/// be swapped after authorization.
const RUN_SCRIPT: &str = "set -eu; sum=$1; base=$2; shift 2; umask 077; \
d=$(mktemp -d \"$base/shadowless-input.XXXXXXXX\"); trap 'rm -rf \"$d\"' EXIT; \
cat > \"$d/h\"; printf '%s  %s\\n' \"$sum\" \"$d/h\" | sha256sum -c - >/dev/null; chmod 0700 \"$d/h\"; \"$d/h\" \"$@\"";

#[derive(Clone, Debug)]
pub struct AccessOutcome {
    pub result: AccessResult,
    pub message: String,
    /// Technical detail of the run (exit code and tool output) for support, not for the main message.
    pub diagnostics: String,
}

/// Prepares and runs the privileged setup. Calls block until the system dialog finishes: run them off the UI
/// thread.
pub struct InputAccess {
    launcher: Option<PathBuf>,
    helper: Option<PathBuf>,
    rule_file: PathBuf,
    staging_base: PathBuf,
}

impl InputAccess {
    /// Finds `pkexec` on PATH and the shipped helper relative to `app_dir` and in the system locations.
    pub fn discover(app_dir: &Path) -> InputAccess {
        let launcher = std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths).map(|d| d.join("pkexec")).find(|p| p.is_file() && is_executable(p))
        });
        let candidates = [
            app_dir.join("../libexec/shadowless/shadowless-input-setup"),
            app_dir.join("shadowless-input-setup"),
            PathBuf::from("/usr/libexec/shadowless/shadowless-input-setup"),
            PathBuf::from("/usr/lib/shadowless/shadowless-input-setup"),
        ];
        let helper = candidates.into_iter().find(|p| p.is_file() && is_executable(p)).and_then(|p| p.canonicalize().ok());
        InputAccess { launcher, helper, rule_file: PathBuf::from(RULE_FILE), staging_base: PathBuf::from("/run") }
    }

    pub fn for_testing(launcher: PathBuf, helper: PathBuf, rule_file: PathBuf, staging_base: PathBuf) -> InputAccess {
        InputAccess { launcher: Some(launcher), helper: Some(helper), rule_file, staging_base }
    }

    pub fn helper_path(&self) -> Option<&Path> {
        self.helper.as_deref()
    }
    /// pkexec and a helper are both present.
    pub fn available(&self) -> bool {
        self.launcher.is_some() && self.helper.is_some()
    }
    pub fn rule_installed(&self) -> bool {
        self.rule_file.is_file()
    }

    pub fn cleanup_pending(&self) -> bool {
        let mut path = self.rule_file.as_os_str().to_owned();
        path.push(".pending");
        Path::new(&path).is_file()
    }

    pub fn grant(&self, devices: &[AccessDevice]) -> AccessOutcome {
        let list = triples(devices);
        if list.is_empty() {
            return failed("No supported device was selected.");
        }
        if list.len() > MAX_GRANT {
            return failed("Too many devices selected (16 at most).");
        }
        let mut args = vec!["install".to_owned()];
        args.extend(list);
        self.run(&args)
    }

    /// Removes the rule through the same helper.
    pub fn revoke(&self) -> AccessOutcome {
        let mut outcome = self.run(&["remove".to_owned()]);
        let result = if self.cleanup_pending() {
            AccessResult::CleanupPending
        } else if outcome.result == AccessResult::Granted {
            AccessResult::Removed
        } else {
            outcome.result
        };
        if result != outcome.result {
            outcome.result = result;
            outcome.message = message_for(outcome.result, 0);
        }
        outcome
    }

    fn run(&self, helper_args: &[String]) -> AccessOutcome {
        let (Some(launcher), Some(helper)) = (&self.launcher, &self.helper) else {
            return AccessOutcome { result: AccessResult::Unavailable, message: message_for(AccessResult::Unavailable, 0), diagnostics: String::new() };
        };
        let mut command = Command::new(launcher);
        let mut payload = Vec::new();
        if root_controlled(helper) {
            command.arg(helper).args(helper_args);
        } else {
            match read_helper(helper) {
                Some(bytes) => payload = bytes,
                None => return failed("Could not read the setup helper."),
            }
            let Some(sum) = sha256_hex(&payload) else { return failed("Could not verify the setup helper.") };
            let shell = if Path::new("/usr/bin/sh").exists() { "/usr/bin/sh" } else { "/bin/sh" };
            command.arg(shell).arg("-c").arg(RUN_SCRIPT).arg("sh").arg(sum).arg(&self.staging_base).args(helper_args);
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(_) => return failed("The authorization tool could not be started."),
        };
        let stdin = child.stdin.take();
        let writer = std::thread::spawn(move || {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(&payload); // closing stdin ends the payload
            }
        });
        let output = child.wait_with_output();
        let _ = writer.join();
        let Ok(output) = output else { return failed("The authorization tool could not be started.") };
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&output.stderr));
        let text: String = text.trim().chars().take(600).collect();
        let code = output.status.code();
        let result = result_for_exit(code, &text);
        let diagnostics = format!("exit code {}, {}\n{}", code.unwrap_or(-1), if code.is_some() { "normal exit" } else { "crashed" }, text);
        AccessOutcome { result, message: message_for(result, code.unwrap_or(-1)), diagnostics }
    }
}

fn failed(message: &str) -> AccessOutcome {
    AccessOutcome { result: AccessResult::Failed, message: message.into(), diagnostics: String::new() }
}
fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.mode() & 0o111 != 0)
}
fn read_helper(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    (meta.len() <= 8 * 1024 * 1024).then(|| std::fs::read(path).ok()).flatten()
}

/// The hash is computed with the system `sha256sum` (the root-side script verifies with the same tool).
fn sha256_hex(bytes: &[u8]) -> Option<String> {
    let mut child = Command::new("sha256sum").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut stdin = child.stdin.take()?;
    let data = bytes.to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&data);
    });
    let output = child.wait_with_output().ok()?;
    let _ = writer.join();
    let sum = String::from_utf8_lossy(&output.stdout).split_whitespace().next()?.to_owned();
    (sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())).then_some(sum)
}
