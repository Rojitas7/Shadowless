#![cfg(target_os = "linux")]
use shadowless_input::*;
use std::collections::{BTreeSet, HashMap};
use std::io;
use std::os::fd::RawFd;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Backend over pipes: `event<N>` files in the directory map to a pipe whose write end the test keeps.
#[derive(Clone, Default)]
struct Fake {
    pipes: Arc<Mutex<HashMap<String, RawFd>>>,
    deny: Arc<Mutex<BTreeSet<String>>>,
    reject: Arc<Mutex<BTreeSet<String>>>,
    held_keys: Arc<Mutex<Vec<u16>>>,
}
impl Fake {
    fn write(&self, name: &str, events: &[RawEvent]) {
        let fd = self.pipes.lock().unwrap()[name];
        for e in events {
            let bytes = encode_event(*e);
            assert_eq!(unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) }, bytes.len() as isize);
        }
    }
    fn close(&self, name: &str) {
        let fd = self.pipes.lock().unwrap().remove(name).unwrap();
        unsafe { libc::close(fd) };
    }
}
impl Backend for Fake {
    fn open(&self, path: &Path) -> io::Result<RawFd> {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if self.deny.lock().unwrap().contains(&name) {
            return Err(io::Error::from_raw_os_error(libc::EACCES));
        }
        let mut fds = [0; 2];
        assert_eq!(unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_NONBLOCK) }, 0);
        self.pipes.lock().unwrap().insert(name, fds[1]);
        Ok(fds[0])
    }
    fn probe(&self, fd: RawFd) -> Result<Probe, Probe> {
        let _ = fd;
        // The device name is not visible here; rejection is decided per open order via the `reject` set size.
        if !self.reject.lock().unwrap().is_empty() {
            return Err(Probe::default());
        }
        Ok(Probe::default())
    }
    fn snapshot(&self, _fd: RawFd) -> Vec<RawEvent> {
        self.held_keys.lock().unwrap().iter().map(|c| RawEvent { kind: 1, code: *c, value: 1 }).collect()
    }
}

fn key(code: u16, value: i32) -> RawEvent {
    RawEvent { kind: 1, code, value }
}
fn allow(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|s| s.to_string()).collect()
}
fn start(dir: &Path, fake: &Fake, ids: &[&str]) -> (EvdevSource, Receiver<InputEvent>) {
    let (tx, rx) = channel();
    let policy = RetryPolicy { initial_ms: 20, max_ms: 80, max_attempts: 4 };
    let source = EvdevSource::start_with(dir.to_path_buf(), allow(ids), Box::new(fake.clone()), policy, Box::new(move |e| {
        let _ = tx.send(e);
    }))
    .unwrap();
    (source, rx)
}
fn wait_status(source: &EvdevSource, want: SourceStatus) {
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        if source.status() == want {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("status {:?}, wanted {:?}", source.status(), want);
}
fn next(rx: &Receiver<InputEvent>) -> (String, bool) {
    let e = rx.recv_timeout(Duration::from_secs(3)).expect("event");
    (e.id, e.down)
}

#[test]
fn reads_edges_from_a_device_that_exists_at_start_and_releases_on_stop() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("event0"), b"").unwrap();
    std::fs::write(dir.path().join("mouse0"), b"").unwrap(); // ignored: not event<digits>
    let fake = Fake::default();
    let (mut source, rx) = start(dir.path(), &fake, &["key.w", "key.a"]);
    wait_status(&source, SourceStatus::Active);
    fake.write("event0", &[key(17, 1), key(30, 1), key(48, 1)]); // b is not allowlisted
    assert_eq!(next(&rx), ("key.w".into(), true));
    assert_eq!(next(&rx), ("key.a".into(), true));
    source.stop();
    // Up edges for everything still held, then nothing more.
    let mut released = vec![next(&rx), next(&rx)];
    released.sort();
    assert_eq!(released, vec![("key.a".into(), false), ("key.w".into(), false)]);
    assert_eq!(source.status(), SourceStatus::Stopped);
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
}

#[test]
fn already_held_inputs_are_synchronised_when_the_device_opens() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("event3"), b"").unwrap();
    let fake = Fake::default();
    *fake.held_keys.lock().unwrap() = vec![17];
    let (_source, rx) = start(dir.path(), &fake, &["key.w"]);
    assert_eq!(next(&rx), ("key.w".into(), true));
}

#[test]
fn hotplug_adds_and_removes_devices_and_releases_held_keys() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::default();
    let (source, rx) = start(dir.path(), &fake, &["key.w"]);
    wait_status(&source, SourceStatus::NoDevices);
    std::fs::write(dir.path().join("event1"), b"").unwrap();
    wait_status(&source, SourceStatus::Active);
    fake.write("event1", &[key(17, 1)]);
    assert_eq!(next(&rx), ("key.w".into(), true));
    std::fs::remove_file(dir.path().join("event1")).unwrap();
    assert_eq!(next(&rx), ("key.w".into(), false)); // stuck-key protection
    wait_status(&source, SourceStatus::NoDevices);
}

#[test]
fn a_closed_device_is_dropped_and_its_keys_released() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("event0"), b"").unwrap();
    let fake = Fake::default();
    let (source, rx) = start(dir.path(), &fake, &["key.w"]);
    wait_status(&source, SourceStatus::Active);
    fake.write("event0", &[key(17, 1)]);
    assert_eq!(next(&rx), ("key.w".into(), true));
    fake.close("event0"); // EOF on read
    assert_eq!(next(&rx), ("key.w".into(), false));
    wait_status(&source, SourceStatus::NoDevices);
}

#[test]
fn permission_denied_is_reported_and_user_retry_picks_up_a_fixed_permission() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("event0"), b"").unwrap();
    let fake = Fake::default();
    fake.deny.lock().unwrap().insert("event0".into());
    let (source, rx) = start(dir.path(), &fake, &["key.w"]);
    wait_status(&source, SourceStatus::PermissionDenied);
    fake.deny.lock().unwrap().clear();
    source.retry_inaccessible();
    wait_status(&source, SourceStatus::Active);
    fake.write("event0", &[key(17, 1)]);
    assert_eq!(next(&rx), ("key.w".into(), true));
}

#[test]
fn rejected_nodes_are_never_retried_and_do_not_open_again() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("event0"), b"").unwrap();
    let fake = Fake::default();
    fake.reject.lock().unwrap().insert("any".into());
    let (source, _rx) = start(dir.path(), &fake, &["key.w"]);
    wait_status(&source, SourceStatus::NoDevices);
    std::thread::sleep(Duration::from_millis(300)); // several retry periods
    assert_eq!(fake.pipes.lock().unwrap().len(), 1, "opened exactly once");
}
