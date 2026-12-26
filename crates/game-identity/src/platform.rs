//! Platform adapters for reading process facts without injection or memory reads.

use crate::ProcessFacts;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Whitelisted environment keys inspected for game/runtime identity.
/// All other variables are ignored to protect user privacy and bound memory.
pub const ALLOWED_ENV_KEYS: &[&str] = &[
    "SteamAppId",
    "SteamGameId",
    "FLATPAK_ID",
    "WINEPREFIX",
    "STEAM_COMPAT_DATA_PATH",
];

/// Platform-agnostic provider of process metadata for a single PID.
pub trait ProcessFactProvider {
    fn read_process_facts(&self, pid: u32) -> Option<ProcessFacts>;
    fn is_pid_alive(&self, pid: u32) -> bool;

    /// Walk `pid` and its ancestors up to `max_depth` (bounded to avoid loops).
    fn read_ancestor_chain(&self, start_pid: u32, max_depth: usize) -> Vec<ProcessFacts> {
        let mut chain = Vec::new();
        let mut seen = HashSet::new();
        let mut current = start_pid;

        for _ in 0..max_depth {
            if current == 0 || !seen.insert(current) {
                break;
            }
            let Some(facts) = self.read_process_facts(current) else {
                break;
            };
            let next = facts.ppid.unwrap_or(0);
            chain.push(facts);
            current = next;
        }
        chain
    }
}

/// Linux `/proc` adapter. Parameterized by `proc_root` (default `/proc`) so
/// unit tests can exercise it against synthetic directory fixtures.
#[derive(Debug, Clone)]
pub struct LinuxProcProvider {
    proc_root: PathBuf,
}

impl Default for LinuxProcProvider {
    fn default() -> Self {
        Self::new("/proc")
    }
}

impl LinuxProcProvider {
    pub fn new(proc_root: impl Into<PathBuf>) -> Self {
        Self { proc_root: proc_root.into() }
    }

    fn pid_dir(&self, pid: u32) -> PathBuf {
        self.proc_root.join(pid.to_string())
    }
}

impl ProcessFactProvider for LinuxProcProvider {
    fn is_pid_alive(&self, pid: u32) -> bool {
        self.pid_dir(pid).is_dir()
    }

    fn read_process_facts(&self, pid: u32) -> Option<ProcessFacts> {
        let dir = self.pid_dir(pid);
        if !dir.is_dir() {
            return None;
        }

        let (comm, ppid, start_time) = parse_proc_stat(&dir.join("stat"));
        let exe_path = fs::read_link(dir.join("exe"))
            .ok()
            .map(|p| p.to_string_lossy().into_owned());
        let exe_name = exe_path
            .as_deref()
            .and_then(|p| Path::new(p).file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .or(comm);
        let cmdline = parse_nul_list(&dir.join("cmdline"));
        let cwd = fs::read_link(dir.join("cwd"))
            .ok()
            .map(|p| p.to_string_lossy().into_owned());
        let env = parse_whitelisted_env(&dir.join("environ"));
        let flatpak_id = env
            .get("FLATPAK_ID")
            .cloned()
            .or_else(|| parse_flatpak_info(&dir.join("root/.flatpak-info")));

        Some(ProcessFacts {
            pid,
            ppid,
            start_time,
            exe_name,
            exe_path,
            cmdline,
            cwd,
            env,
            flatpak_id,
            window_title: None,
            window_class: None,
            is_active_window: false,
        })
    }
}

fn parse_proc_stat(path: &Path) -> (Option<String>, Option<u32>, Option<u64>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return (None, None, None);
    };
    // Format: "<pid> (<comm>) <state> <ppid> ... <starttime (field 22)>"
    let Some(open) = raw.find('(') else {
        return (None, None, None);
    };
    let Some(close) = raw.rfind(')') else {
        return (None, None, None);
    };
    if close <= open {
        return (None, None, None);
    }
    let comm = raw[open + 1..close].trim().to_owned();
    let rest = raw[close + 1..].trim_start();
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // fields[0] = state (field 3), fields[1] = ppid (field 4), fields[19] = starttime (field 22)
    let ppid = fields.get(1).and_then(|s| s.parse::<u32>().ok());
    let start_time = fields.get(19).and_then(|s| s.parse::<u64>().ok());
    (
        if comm.is_empty() { None } else { Some(comm) },
        ppid,
        start_time,
    )
}

fn parse_nul_list(path: &Path) -> Vec<String> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    bytes
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect()
}

fn parse_whitelisted_env(path: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Ok(bytes) = fs::read(path) else {
        return map;
    };
    for entry in bytes.split(|&b| b == 0).filter(|s| !s.is_empty()) {
        let text = String::from_utf8_lossy(entry);
        if let Some((k, v)) = text.split_once('=') {
            if ALLOWED_ENV_KEYS.contains(&k) && !v.is_empty() {
                map.insert(k.to_owned(), v.to_owned());
            }
        }
    }
    map
}

fn parse_flatpak_info(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name=") {
            let id = rest.trim();
            if !id.is_empty() {
                return Some(id.to_owned());
            }
        }
    }
    None
}

/// Read-only Windows process-fact adapter using Win32 APIs:
/// `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)`, `QueryFullProcessImageNameW`,
/// `GetProcessTimes` (for PID-reuse-safe `start_time`), and `CreateToolhelp32Snapshot` (for `ppid`).
/// Zero injection, zero process memory reads.
#[derive(Debug, Default, Clone)]
pub struct WindowsProcessProvider;

#[cfg(windows)]
impl ProcessFactProvider for WindowsProcessProvider {
    fn read_process_facts(&self, pid: u32) -> Option<ProcessFacts> {
        use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
        use windows_sys::Win32::System::Threading::{
            GetProcessTimes, OpenProcess, QueryFullProcessImageNameW,
            PROCESS_QUERY_LIMITED_INFORMATION,
        };

        if pid == 0 {
            return None;
        }
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }

        let mut buf = vec![0u16; 32768];
        let mut len = buf.len() as u32;
        let exe_path = unsafe {
            if QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) != 0 && len > 0 {
                Some(String::from_utf16_lossy(&buf[..len as usize]))
            } else {
                None
            }
        };

        let mut creation = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let mut exit = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let mut kernel = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let mut user = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let start_time = unsafe {
            if GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) != 0 {
                Some(((creation.dwHighDateTime as u64) << 32) | (creation.dwLowDateTime as u64))
            } else {
                None
            }
        };
        unsafe { CloseHandle(handle) };

        let exe_name = exe_path
            .as_deref()
            .and_then(|p| Path::new(p).file_name())
            .map(|n| n.to_string_lossy().into_owned());
        let ppid = windows_parent_pid(pid);

        Some(ProcessFacts {
            pid,
            ppid,
            start_time,
            exe_name,
            exe_path,
            cmdline: Vec::new(),
            cwd: None,
            env: BTreeMap::new(),
            flatpak_id: None,
            window_title: None,
            window_class: None,
            is_active_window: false,
        })
    }

    fn is_pid_alive(&self, pid: u32) -> bool {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        const STILL_ACTIVE: u32 = 259;
        if pid == 0 {
            return false;
        }
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return false;
            }
            let mut code = 0u32;
            let ok = GetExitCodeProcess(handle, &mut code) != 0 && code == STILL_ACTIVE;
            CloseHandle(handle);
            ok
        }
    }
}

#[cfg(windows)]
fn windows_parent_pid(target_pid: u32) -> Option<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ppid = None;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                if entry.th32ProcessID == target_pid {
                    if entry.th32ParentProcessID != 0 {
                        ppid = Some(entry.th32ParentProcessID);
                    }
                    break;
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        ppid
    }
}

#[cfg(not(windows))]
impl ProcessFactProvider for WindowsProcessProvider {
    fn read_process_facts(&self, _pid: u32) -> Option<ProcessFacts> {
        None
    }

    fn is_pid_alive(&self, _pid: u32) -> bool {
        false
    }
}
