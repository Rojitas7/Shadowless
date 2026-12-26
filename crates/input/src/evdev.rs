//! Linux evdev input source: scans an input directory (default `/dev/input`), watches it with inotify for
//! hotplug, and turns allowlisted key/button/hat/trigger edges into [`InputEvent`]s on a worker thread.
//! Ported from `linux/overlays/input/source/evdev_source.cpp`; the OS access sits behind [`Backend`] so the
//! scan/retry/hotplug logic is testable with plain files and pipes.
//!
//! Privacy: only ids in the allowlist given at start are ever emitted; nothing is logged or persisted;
//! status details never contain device names or key data.

use crate::keymap::{Aggregator, DeviceState, RawEvent, TriggerRanges, ABS_HAT0X, ABS_HAT0Y, ABS_RZ, ABS_Z, EV_ABS, key_id};
use crate::types::{monotonic_ms, InputEvent, InputId};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CString;
use std::io;
use std::os::fd::RawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceStatus {
    Stopped,
    /// At least one readable device.
    Active,
    /// Devices exist but cannot be read.
    PermissionDenied,
    /// Nothing to read right now (hotplug may change this).
    NoDevices,
    Error(String),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Probe {
    pub ranges: TriggerRanges,
    /// Probing failed for a reason other than "not an input device": retry with backoff.
    pub probe_error: bool,
}

/// OS access, replaceable in tests. Descriptors returned by `open` are owned (and closed) by the source.
pub trait Backend: Send + 'static {
    fn open(&self, path: &Path) -> io::Result<RawFd>;
    /// `Some(info)` for a keyboard, mouse or gamepad; `None` when the node is not one (see `probe_error`).
    fn probe(&self, fd: RawFd) -> Result<Probe, Probe>;
    /// Currently held keys and trigger/hat positions, used for the initial resync and after SYN_DROPPED.
    fn snapshot(&self, fd: RawFd) -> Vec<RawEvent>;
}

#[derive(Clone, Copy)]
pub struct RetryPolicy {
    pub initial_ms: i64,
    pub max_ms: i64,
    pub max_attempts: u32,
}
impl Default for RetryPolicy {
    fn default() -> Self {
        RetryPolicy { initial_ms: 1000, max_ms: 30_000, max_attempts: 6 }
    }
}

pub struct EvdevSource {
    status: Arc<Mutex<SourceStatus>>,
    wake: RawFd,
    thread: Option<JoinHandle<()>>,
}

impl EvdevSource {
    /// Starts reading `/dev/input` through the real kernel interface.
    pub fn start(allowlist: BTreeSet<InputId>, sink: impl FnMut(InputEvent) + Send + 'static) -> io::Result<EvdevSource> {
        EvdevSource::start_with(PathBuf::from("/dev/input"), allowlist, Box::new(RealBackend), RetryPolicy::default(), Box::new(sink))
    }

    pub fn start_with(
        directory: PathBuf,
        allowlist: BTreeSet<InputId>,
        backend: Box<dyn Backend>,
        policy: RetryPolicy,
        sink: Box<dyn FnMut(InputEvent) + Send>,
    ) -> io::Result<EvdevSource> {
        let mut pipe = [0; 2];
        // SAFETY: valid two-element array for pipe2.
        if unsafe { libc::pipe2(pipe.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) } < 0 {
            return Err(io::Error::last_os_error());
        }
        let status = Arc::new(Mutex::new(SourceStatus::NoDevices));
        let mut worker = Worker::new(directory, allowlist, backend, policy, sink, status.clone(), pipe[0]);
        let thread = std::thread::Builder::new().name("input-evdev".into()).spawn(move || worker.run()).map_err(|e| {
            // SAFETY: descriptors created above and not yet shared.
            unsafe { libc::close(pipe[0]); libc::close(pipe[1]); }
            e
        })?;
        Ok(EvdevSource { status, wake: pipe[1], thread: Some(thread) })
    }

    pub fn status(&self) -> SourceStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or(SourceStatus::Stopped)
    }

    /// Forgets devices that could not be opened and scans again now (user-driven retry, e.g. when the overlay
    /// editor opens: a permission change that sends no inotify attribute event is picked up this way).
    pub fn retry_inaccessible(&self) {
        // SAFETY: writing one byte from a live local to a pipe we own.
        unsafe { libc::write(self.wake, b"R".as_ptr().cast(), 1) };
    }

    /// Releases every device (emitting up edges for held ids) and joins the worker. Idempotent.
    pub fn stop(&mut self) {
        if let Some(thread) = self.thread.take() {
            // Closing the write end wakes poll even if retry commands filled the pipe.
            // SAFETY: we own the write end.
            unsafe { libc::close(self.wake) };
            self.wake = -1;
            let _ = thread.join();
        }
        if let Ok(mut status) = self.status.lock() {
            *status = SourceStatus::Stopped;
        }
    }
}

impl Drop for EvdevSource {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Device {
    fd: RawFd,
    state: DeviceState,
    pending: Vec<u8>,
    identity: libc::stat,
}
impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: the fd is owned by this device.
        unsafe { libc::close(self.fd) };
    }
}

#[derive(Default)]
struct Negative {
    rdev: u64,
    inode: u64,
    rejected: bool,
    configuration_failed: bool,
    error: i32,
    attempts: u32,
    delay_ms: i64,
    /// `None` means dormant.
    next_ms: Option<i64>,
}

struct Worker {
    directory: PathBuf,
    backend: Box<dyn Backend>,
    policy: RetryPolicy,
    sink: Box<dyn FnMut(InputEvent) + Send>,
    status: Arc<Mutex<SourceStatus>>,
    wake: RawFd,
    agg: Aggregator,
    monitor: RawFd,
    directory_watch: i32,
    parent_watch: i32,
    devices: BTreeMap<PathBuf, Device>,
    negative: BTreeMap<PathBuf, Negative>,
    denied: bool,
    failure: Option<String>,
    monitor_failure: Option<String>,
    debounce_deadline: Option<i64>,
    retry_deadline: Option<i64>,
}

const DEBOUNCE_MS: i64 = 30;

impl Worker {
    fn new(
        directory: PathBuf,
        allowlist: BTreeSet<InputId>,
        backend: Box<dyn Backend>,
        policy: RetryPolicy,
        sink: Box<dyn FnMut(InputEvent) + Send>,
        status: Arc<Mutex<SourceStatus>>,
        wake: RawFd,
    ) -> Worker {
        Worker {
            directory,
            backend,
            policy: RetryPolicy { initial_ms: policy.initial_ms.max(1), max_ms: policy.max_ms.max(policy.initial_ms.max(1)), max_attempts: policy.max_attempts.max(1) },
            sink,
            status,
            wake,
            agg: Aggregator::new(allowlist),
            monitor: -1,
            directory_watch: -1,
            parent_watch: -1,
            devices: BTreeMap::new(),
            negative: BTreeMap::new(),
            denied: false,
            failure: None,
            monitor_failure: None,
            debounce_deadline: None,
            retry_deadline: None,
        }
    }

    fn set_status(&self, value: SourceStatus) {
        if let Ok(mut s) = self.status.lock() {
            *s = value;
        }
    }

    fn emit(&mut self, events: Vec<InputEvent>) {
        for event in events {
            (self.sink)(event);
        }
    }

    fn update_status(&self) {
        let value = if !self.devices.is_empty() {
            SourceStatus::Active
        } else if self.denied {
            SourceStatus::PermissionDenied
        } else if let Some(f) = &self.failure {
            SourceStatus::Error(f.clone())
        } else {
            SourceStatus::NoDevices
        };
        self.set_status(value);
    }

    fn run(&mut self) {
        // SAFETY: plain syscall.
        self.monitor = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if self.monitor < 0 {
            self.monitor_failure = Some("Unable to monitor input devices.".into());
        }
        self.scan();
        loop {
            let now = monotonic_ms();
            let mut pollfds = vec![libc::pollfd { fd: self.wake, events: libc::POLLIN, revents: 0 }];
            if self.monitor >= 0 {
                pollfds.push(libc::pollfd { fd: self.monitor, events: libc::POLLIN, revents: 0 });
            }
            let first_device = pollfds.len();
            let paths: Vec<PathBuf> = self.devices.keys().cloned().collect();
            for path in &paths {
                pollfds.push(libc::pollfd { fd: self.devices[path].fd, events: libc::POLLIN, revents: 0 });
            }
            let deadline = [self.debounce_deadline, self.retry_deadline].into_iter().flatten().min();
            let timeout = deadline.map_or(-1, |d| (d - now).clamp(0, 60_000) as i32);
            // SAFETY: pollfds is a valid array of the stated length.
            let ready = unsafe { libc::poll(pollfds.as_mut_ptr(), pollfds.len() as libc::nfds_t, timeout) };
            if ready < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                self.failure = Some("Unable to poll input devices.".into());
                self.update_status();
                break;
            }
            if pollfds[0].revents & libc::POLLHUP != 0 || (pollfds[0].revents != 0 && self.control()) {
                break;
            }
            if self.monitor >= 0 && pollfds[1].revents != 0 {
                self.hotplug();
            }
            for (i, path) in paths.iter().enumerate() {
                if pollfds[first_device + i].revents != 0 {
                    self.read_device(path);
                }
            }
            let now = monotonic_ms();
            if self.debounce_deadline.is_some_and(|d| d <= now) || self.retry_deadline.is_some_and(|d| d <= now) {
                self.debounce_deadline = None;
                self.scan();
            }
        }
        self.shutdown();
    }

    /// Returns true when asked to stop.
    fn control(&mut self) -> bool {
        let mut buf = [0u8; 16];
        // SAFETY: reading into a local buffer from our pipe.
        let n = unsafe { libc::read(self.wake, buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            return n == 0;
        }
        self.negative.retain(|_, n| n.rejected);
        self.debounce_deadline = None;
        self.scan();
        false
    }

    fn shutdown(&mut self) {
        let paths: Vec<PathBuf> = self.devices.keys().cloned().collect();
        for path in paths {
            self.remove(&path);
        }
        self.negative.clear();
        if self.monitor >= 0 {
            // SAFETY: we own the inotify descriptor.
            unsafe { libc::close(self.monitor) };
            self.monitor = -1;
        }
        // SAFETY: the read end belongs to the worker.
        unsafe { libc::close(self.wake) };
        self.set_status(SourceStatus::Stopped);
    }

    fn remove(&mut self, path: &Path) {
        if let Some(mut device) = self.devices.remove(path) {
            let mut out = Vec::new();
            self.agg.release(&mut device.state, monotonic_ms(), &mut out);
            self.emit(out);
        }
    }

    fn read_device(&mut self, path: &Path) {
        // Bound each activation so an input flood cannot starve the loop.
        for _ in 0..16 {
            let Some(device) = self.devices.get_mut(path) else { return };
            let mut buffer = [0u8; EVENT_SIZE * 64];
            // SAFETY: reading into a local buffer from an owned descriptor.
            let count = unsafe { libc::read(device.fd, buffer.as_mut_ptr().cast(), buffer.len()) };
            if count < 0 {
                let error = io::Error::last_os_error();
                match error.kind() {
                    io::ErrorKind::Interrupted => continue,
                    io::ErrorKind::WouldBlock => return,
                    _ => {}
                }
                match error.raw_os_error() {
                    Some(libc::EACCES | libc::EPERM) => self.denied = true,
                    Some(libc::ENODEV | libc::EIO) => {}
                    _ => self.failure = Some("Unable to read an input device.".into()),
                }
                self.remove(path);
                self.update_status();
                return;
            }
            if count == 0 {
                self.remove(path);
                self.update_status();
                return;
            }
            device.pending.extend_from_slice(&buffer[..count as usize]);
            let now = monotonic_ms();
            let fd = device.fd;
            let mut out = Vec::new();
            while device.pending.len() >= EVENT_SIZE {
                let raw = parse_event(&device.pending[..EVENT_SIZE]);
                device.pending.drain(..EVENT_SIZE);
                let backend = &self.backend;
                self.agg.process(&mut device.state, raw, now, &mut || backend.snapshot(fd), &mut out);
            }
            self.emit(out);
        }
    }

    fn cached_status(&mut self, entry_rejected: bool, configuration_failed: bool, error: i32) {
        if entry_rejected {
            return;
        }
        if configuration_failed {
            self.failure = Some("Unable to configure an input device.".into());
        } else if error == libc::EACCES || error == libc::EPERM {
            self.denied = true;
        } else if error != libc::ENOENT && error != libc::ENODEV && error != 0 {
            self.failure = Some("Unable to open an input device.".into());
        }
    }

    fn failed_attempt(&mut self, path: &Path) {
        let policy = self.policy;
        let Some(entry) = self.negative.get_mut(path) else { return };
        entry.attempts += 1;
        entry.next_ms = None;
        if !entry.rejected && entry.attempts < policy.max_attempts {
            entry.delay_ms = if entry.delay_ms > 0 { (entry.delay_ms * 2).min(policy.max_ms) } else { policy.initial_ms };
            entry.next_ms = Some(monotonic_ms() + entry.delay_ms);
        }
        let (rejected, config, error) = (entry.rejected, entry.configuration_failed, entry.error);
        self.cached_status(rejected, config, error);
    }

    fn schedule_retry(&mut self) {
        self.retry_deadline = self.negative.values().filter_map(|n| n.next_ms).min();
    }

    fn watch_directory(&mut self) {
        if self.monitor < 0 {
            return;
        }
        let mask = libc::IN_CREATE | libc::IN_DELETE | libc::IN_MOVED_FROM | libc::IN_MOVED_TO | libc::IN_ATTRIB | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF;
        if self.directory_watch < 0 {
            if let Ok(c) = CString::new(self.directory.as_os_str().as_bytes()) {
                // SAFETY: valid NUL-terminated path.
                self.directory_watch = unsafe { libc::inotify_add_watch(self.monitor, c.as_ptr(), mask) };
            }
            if self.directory_watch < 0 {
                match io::Error::last_os_error().raw_os_error() {
                    Some(libc::EACCES | libc::EPERM) => self.denied = true,
                    Some(libc::ENOENT) => {}
                    _ => self.failure = Some("Unable to watch the input directory.".into()),
                }
            }
        }
        if self.parent_watch < 0 {
            if let Some(parent) = self.directory.parent().and_then(|p| CString::new(p.as_os_str().as_bytes()).ok()) {
                // SAFETY: valid NUL-terminated path.
                self.parent_watch = unsafe { libc::inotify_add_watch(self.monitor, parent.as_ptr(), mask) };
            }
        }
    }

    fn scan(&mut self) {
        self.failure = self.monitor_failure.clone();
        self.denied = false;
        self.watch_directory();
        let mut paths: BTreeMap<PathBuf, Option<libc::stat>> = BTreeMap::new();
        if let Ok(entries) = std::fs::read_dir(&self.directory) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(text) = name.to_str() else { continue };
                if !(text.len() > 5 && text.starts_with("event") && text[5..].bytes().all(|b| b.is_ascii_digit())) {
                    continue;
                }
                let path = entry.path();
                // If lookup fails (e.g. directory permissions), let open report and retry the error.
                paths.insert(path.clone(), stat(&path));
            }
        }
        let missing: Vec<PathBuf> = self
            .devices
            .iter()
            .filter(|(path, device)| match paths.get(*path) {
                None => true,
                Some(Some(found)) => !same_node(found, &device.identity),
                Some(None) => false,
            })
            .map(|(p, _)| p.clone())
            .collect();
        for path in missing {
            self.remove(&path);
        }
        self.negative.retain(|path, _| paths.contains_key(path));
        for (path, identity) in &paths {
            if self.devices.contains_key(path) {
                continue;
            }
            let zero: libc::stat = unsafe { std::mem::zeroed() };
            let identity = identity.unwrap_or(zero);
            let known = identity.st_mode != 0;
            let alias = known
                && self.devices.values().any(|active| {
                    if is_chr(identity.st_mode) {
                        is_chr(active.identity.st_mode) && identity.st_rdev == active.identity.st_rdev
                    } else {
                        same_node(&identity, &active.identity)
                    }
                });
            if alias {
                self.negative.remove(path);
                continue;
            }
            if let Some(cached) = self.negative.get(path) {
                if cached.rdev != identity.st_rdev || cached.inode != identity.st_ino {
                    self.negative.remove(path);
                }
            }
            if let Some(cached) = self.negative.get(path) {
                if cached.next_ms.map_or(true, |next| next > monotonic_ms()) {
                    let (r, c, e) = (cached.rejected, cached.configuration_failed, cached.error);
                    self.cached_status(r, c, e);
                    continue;
                }
            }
            let entry = self.negative.entry(path.clone()).or_default();
            entry.rdev = identity.st_rdev;
            entry.inode = identity.st_ino;
            entry.configuration_failed = false;
            // uinput can advertise a physical bus type. Its kernel input node still has a virtual parent.
            if is_chr(identity.st_mode) && is_virtual_node(identity.st_rdev) {
                entry.rejected = true;
                entry.next_ms = None;
                continue;
            }
            let fd = match self.backend.open(path) {
                Ok(fd) => fd,
                Err(error) => {
                    if let Some(entry) = self.negative.get_mut(path) {
                        entry.error = error.raw_os_error().unwrap_or(libc::EIO);
                    }
                    self.failed_attempt(path);
                    continue;
                }
            };
            // SAFETY: the descriptor was just opened and is owned here.
            let configured = unsafe {
                let flags = libc::fcntl(fd, libc::F_GETFL);
                flags >= 0 && libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) >= 0 && libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) >= 0
            };
            if !configured {
                // SAFETY: owned descriptor.
                unsafe { libc::close(fd) };
                if let Some(entry) = self.negative.get_mut(path) {
                    entry.configuration_failed = true;
                }
                self.failed_attempt(path);
                continue;
            }
            match self.backend.probe(fd) {
                Err(info) => {
                    // A device that is not a keyboard, mouse or gamepad is rejected for good; a failing probe
                    // (for example a node that is still initializing) is retried like an open error.
                    // SAFETY: owned descriptor.
                    unsafe { libc::close(fd) };
                    if let Some(entry) = self.negative.get_mut(path) {
                        entry.rejected = !info.probe_error;
                        if !entry.rejected {
                            entry.error = libc::EIO;
                        }
                    }
                    self.failed_attempt(path);
                }
                Ok(info) => {
                    self.negative.remove(path);
                    let mut device = Device { fd, state: DeviceState::default(), pending: Vec::new(), identity };
                    device.state.ranges = info.ranges;
                    // Publish held inputs from this successfully opened device, including after a reader restart.
                    let now = monotonic_ms();
                    let mut out = Vec::new();
                    for raw in self.backend.snapshot(fd) {
                        self.agg.process(&mut device.state, raw, now, &mut Vec::new, &mut out);
                    }
                    self.devices.insert(path.clone(), device);
                    self.emit(out);
                }
            }
        }
        self.schedule_retry();
        self.update_status();
    }

    fn hotplug(&mut self) {
        let mut buffer = [0u8; 4096];
        for _ in 0..16 {
            // SAFETY: reading into a local buffer from our inotify descriptor.
            let count = unsafe { libc::read(self.monitor, buffer.as_mut_ptr().cast(), buffer.len()) };
            if count < 0 {
                match io::Error::last_os_error().kind() {
                    io::ErrorKind::Interrupted => continue,
                    io::ErrorKind::WouldBlock => break,
                    _ => {}
                }
            }
            if count <= 0 {
                self.monitor_failure = Some("Unable to monitor input devices.".into());
                break;
            }
            let mut offset = 0usize;
            let header = std::mem::size_of::<libc::inotify_event>();
            while offset + header <= count as usize {
                // SAFETY: the kernel guarantees a whole inotify_event at this offset; read unaligned.
                let event: libc::inotify_event = unsafe { std::ptr::read_unaligned(buffer.as_ptr().add(offset).cast()) };
                let name_len = event.len as usize;
                let name_bytes = &buffer[offset + header..(offset + header + name_len).min(count as usize)];
                let end = name_bytes.iter().position(|b| *b == 0).unwrap_or(name_bytes.len());
                // A moved directory keeps its watch until explicitly removed.
                if event.mask & libc::IN_MOVE_SELF != 0 {
                    // SAFETY: valid descriptor and watch id.
                    unsafe { libc::inotify_rm_watch(self.monitor, event.wd) };
                }
                if event.mask & (libc::IN_IGNORED | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF) != 0 {
                    if event.wd == self.directory_watch {
                        self.directory_watch = -1;
                    }
                    if event.wd == self.parent_watch {
                        self.parent_watch = -1;
                    }
                }
                // A remove/recreate with the same name must close the old descriptor too.
                if event.wd == self.directory_watch && name_len > 0 {
                    let path = self.directory.join(std::ffi::OsStr::from_bytes(&name_bytes[..end]));
                    if event.mask & (libc::IN_DELETE | libc::IN_MOVED_FROM) != 0 {
                        self.negative.remove(&path);
                        self.remove(&path);
                    } else if event.mask & (libc::IN_CREATE | libc::IN_MOVED_TO) != 0 {
                        self.negative.remove(&path); // a new node under an old name: forget everything about it
                    } else if event.mask & libc::IN_ATTRIB != 0 && self.negative.get(&path).is_some_and(|n| !n.rejected) {
                        self.negative.remove(&path);
                    }
                }
                offset += header + name_len;
            }
        }
        self.schedule_retry();
        if self.debounce_deadline.is_none() {
            self.debounce_deadline = Some(monotonic_ms() + DEBOUNCE_MS);
        }
    }
}

fn is_chr(mode: u32) -> bool {
    mode & libc::S_IFMT == libc::S_IFCHR
}
fn same_node(a: &libc::stat, b: &libc::stat) -> bool {
    a.st_dev == b.st_dev && a.st_ino == b.st_ino && a.st_rdev == b.st_rdev
}
fn stat(path: &Path) -> Option<libc::stat> {
    let c = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: valid path and out-pointer.
    (unsafe { libc::stat(c.as_ptr(), &mut st) } == 0).then_some(st)
}
fn is_virtual_node(rdev: u64) -> bool {
    let (major, minor) = (libc::major(rdev), libc::minor(rdev));
    std::fs::canonicalize(format!("/sys/dev/char/{major}:{minor}"))
        .is_ok_and(|p| p.starts_with("/sys/devices/virtual/input/"))
}

/// `struct input_event` on 64-bit Linux: timeval (16 bytes) + type + code + value.
const EVENT_SIZE: usize = std::mem::size_of::<libc::timeval>() + 8;
fn parse_event(bytes: &[u8]) -> RawEvent {
    let tv = std::mem::size_of::<libc::timeval>();
    RawEvent {
        kind: u16::from_ne_bytes([bytes[tv], bytes[tv + 1]]),
        code: u16::from_ne_bytes([bytes[tv + 2], bytes[tv + 3]]),
        value: i32::from_ne_bytes([bytes[tv + 4], bytes[tv + 5], bytes[tv + 6], bytes[tv + 7]]),
    }
}
/// Builds one `struct input_event` for tests and fixtures.
pub fn encode_event(event: RawEvent) -> Vec<u8> {
    let mut bytes = vec![0u8; std::mem::size_of::<libc::timeval>()];
    bytes.extend_from_slice(&event.kind.to_ne_bytes());
    bytes.extend_from_slice(&event.code.to_ne_bytes());
    bytes.extend_from_slice(&event.value.to_ne_bytes());
    bytes
}

// ---- real kernel backend ----

struct RealBackend;

const fn ioc_read(kind: u8, nr: u32, size: usize) -> libc::c_ulong {
    ((2u32 << 30) | ((size as u32) << 16) | ((kind as u32) << 8) | nr) as libc::c_ulong
}
const KEY_MAX: usize = 0x2ff;
const KEY_WORDS: usize = KEY_MAX / (std::mem::size_of::<libc::c_ulong>() * 8) + 1;
const EV_KEY: u32 = 1;
const BUS_VIRTUAL: u16 = 0x06;

#[repr(C)]
#[derive(Default)]
struct KernelInputId {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
}
#[repr(C)]
#[derive(Default)]
struct AbsInfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

fn bit(words: &[libc::c_ulong; KEY_WORDS], n: usize) -> bool {
    let width = std::mem::size_of::<libc::c_ulong>() * 8;
    n / width < KEY_WORDS && words[n / width] & (1 << (n % width)) != 0
}
fn abs(fd: RawFd, code: u16) -> Option<AbsInfo> {
    let mut info = AbsInfo::default();
    // SAFETY: EVIOCGABS writes one input_absinfo into `info`.
    let r = unsafe { libc::ioctl(fd, ioc_read(b'E', 0x40 + u32::from(code), std::mem::size_of::<AbsInfo>()), &mut info) };
    (r == 0).then_some(info)
}

impl Backend for RealBackend {
    fn open(&self, path: &Path) -> io::Result<RawFd> {
        let c = CString::new(path.as_os_str().as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        // SAFETY: valid NUL-terminated path.
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC) };
        if fd < 0 { Err(io::Error::last_os_error()) } else { Ok(fd) }
    }

    fn probe(&self, fd: RawFd) -> Result<Probe, Probe> {
        let mut keys = [0 as libc::c_ulong; KEY_WORDS];
        // SAFETY: EVIOCGBIT(EV_KEY) fills the bit array of the stated size.
        let r = unsafe { libc::ioctl(fd, ioc_read(b'E', 0x20 + EV_KEY, std::mem::size_of_val(&keys)), keys.as_mut_ptr()) };
        if r < 0 {
            let error = io::Error::last_os_error().raw_os_error();
            // ENOTTY/EINVAL: not an evdev node at all.
            return Err(Probe { probe_error: !matches!(error, Some(libc::ENOTTY | libc::EINVAL)), ..Probe::default() });
        }
        let mut id = KernelInputId::default();
        // SAFETY: EVIOCGID writes one input_id.
        if unsafe { libc::ioctl(fd, ioc_read(b'E', 2, std::mem::size_of::<KernelInputId>()), &mut id) } == 0 && id.bustype == BUS_VIRTUAL {
            return Err(Probe::default());
        }
        const KEY_A: usize = 30;
        const KEY_Z: usize = 44;
        const KEY_ENTER: usize = 28;
        const BTN_LEFT: usize = 0x110;
        const BTN_SOUTH: usize = 0x130;
        const BTN_EAST: usize = 0x131;
        let keyboard = bit(&keys, KEY_A) && bit(&keys, KEY_Z) && bit(&keys, KEY_ENTER);
        let mouse = bit(&keys, BTN_LEFT);
        let gamepad = bit(&keys, BTN_SOUTH) || bit(&keys, BTN_EAST);
        if !keyboard && !mouse && !gamepad {
            return Err(Probe::default());
        }
        let mut ranges = TriggerRanges::default();
        let range = |code| abs(fd, code).map(|a| (a.minimum, a.maximum));
        ranges.left = if gamepad { range(ABS_Z).unwrap_or((0, 0)) } else { (0, 0) };
        ranges.right = if gamepad { range(ABS_RZ).unwrap_or((0, 0)) } else { (0, 0) };
        Ok(Probe { ranges, probe_error: false })
    }

    fn snapshot(&self, fd: RawFd) -> Vec<RawEvent> {
        let mut out = Vec::new();
        let mut keys = [0 as libc::c_ulong; KEY_WORDS];
        // SAFETY: EVIOCGKEY fills the key state bit array of the stated size.
        if unsafe { libc::ioctl(fd, ioc_read(b'E', 0x18, std::mem::size_of_val(&keys)), keys.as_mut_ptr()) } >= 0 {
            for code in 0..=KEY_MAX {
                if bit(&keys, code) && key_id(code as u16).is_some() {
                    out.push(RawEvent { kind: crate::keymap::EV_KEY, code: code as u16, value: 1 });
                }
            }
        }
        for code in [ABS_HAT0X, ABS_HAT0Y, ABS_Z, ABS_RZ] {
            if let Some(info) = abs(fd, code) {
                out.push(RawEvent { kind: EV_ABS, code, value: info.value });
            }
        }
        out
    }
}

