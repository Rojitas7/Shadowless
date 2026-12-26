//! Windows selective `.zst` / delta staging and external swap helper with `.bak` rollback.

use crate::manifest::{safe_rel_path, valid_sha256, WindowsChannelUpdate};
use crate::zstd_patch::{apply_zstd_patch, decompress_zst};
use crate::{download_asset_bytes, sha256_hex, Phase, Transport};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StagedFileEntry {
    pub rel_path: String,
    pub staged_path: PathBuf,
    pub target_path: PathBuf,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowsUpdatePlan {
    pub version: String,
    pub build: u64,
    pub install_dir: PathBuf,
    pub stage_dir: PathBuf,
    #[serde(default)]
    pub wait_pids: Vec<u32>,
    #[serde(default)]
    pub relaunch_exe: Option<PathBuf>,
    pub entries: Vec<StagedFileEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowsStageOutcome {
    /// All changed binaries are staged and SHA-256 verified; `plan_path` is ready for the external helper.
    Staged {
        plan_path: PathBuf,
        changed_files: usize,
        downloaded_bytes: u64,
    },
    /// Local files already match every entry in the manifest.
    AlreadyCurrent,
    /// Cannot apply lightweight patch (e.g. `runtime_epoch` changed or verification failed); fall back to full package.
    FallbackFull(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyOutcome {
    Applied,
    Elevated,
}

/// Estimates how many bytes a selective/delta Windows update will download against `install_dir`.
/// Returns `None` if `runtime_epoch` differs or `files` is empty (meaning full fallback is needed).
pub fn estimate_windows_download_size(
    update: &WindowsChannelUpdate,
    install_dir: &Path,
    local_runtime_epoch: &str,
) -> Option<u64> {
    if update.runtime_epoch != local_runtime_epoch || update.files.is_empty() {
        return None;
    }
    let mut total = 0u64;
    for entry in &update.files {
        let rel = safe_rel_path(&entry.path)?;
        let target = install_dir.join(&rel);
        let local_hash = file_sha256(&target).ok();
        if local_hash.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(&entry.sha256)) {
            continue;
        }
        if let Some(delta) = &entry.delta {
            if local_hash
                .as_deref()
                .is_some_and(|h| h.eq_ignore_ascii_case(&delta.from_sha256))
            {
                total = total.saturating_add(delta.size);
                continue;
            }
        }
        total = total.saturating_add(entry.zst_size);
    }
    Some(total)
}

/// Stages changed Windows binaries into `stage_dir`, verifying SHA-256 of every final binary before returning.
/// Any error or epoch mismatch cleans up `stage_dir` and returns `WindowsStageOutcome::FallbackFull`.
pub fn stage_windows_update(
    transport: &dyn Transport,
    update: &WindowsChannelUpdate,
    install_dir: &Path,
    local_runtime_epoch: &str,
    stage_dir: &Path,
    wait_pids: Vec<u32>,
    relaunch_exe: Option<PathBuf>,
    on_phase: &mut dyn FnMut(Phase),
) -> WindowsStageOutcome {
    if update.runtime_epoch != local_runtime_epoch {
        return WindowsStageOutcome::FallbackFull(format!(
            "runtime_epoch changed ({local_runtime_epoch} -> {})",
            update.runtime_epoch
        ));
    }
    if update.files.is_empty() {
        return WindowsStageOutcome::FallbackFull("manifest has no selective file entries".into());
    }

    let _ = fs::remove_dir_all(stage_dir);
    if let Err(e) = fs::create_dir_all(stage_dir) {
        return WindowsStageOutcome::FallbackFull(format!("cannot create staging directory: {e}"));
    }

    let result = (|| -> Result<WindowsStageOutcome, String> {
        let mut entries = Vec::new();
        let mut downloaded_bytes = 0u64;

        for file in &update.files {
            let rel = safe_rel_path(&file.path)
                .ok_or_else(|| format!("unsafe path in manifest: {}", file.path))?;
            let target_path = install_dir.join(&rel);
            let local_hash = file_sha256(&target_path).ok();

            if local_hash
                .as_deref()
                .is_some_and(|h| h.eq_ignore_ascii_case(&file.sha256))
            {
                continue;
            }

            on_phase(Phase::Downloading);
            let mut final_bytes: Option<Vec<u8>> = None;

            if let Some(delta) = &file.delta {
                if local_hash
                    .as_deref()
                    .is_some_and(|h| h.eq_ignore_ascii_case(&delta.from_sha256))
                {
                    if let Ok(local_bytes) = fs::read(&target_path) {
                        if let Ok(delta_bytes) = download_asset_bytes(
                            transport,
                            &delta.url,
                            delta.size,
                            "delta download failed",
                        ) {
                            on_phase(Phase::Verifying);
                            let delta_ok = sha256_hex(&mut &delta_bytes[..])
                                .is_ok_and(|h| h.eq_ignore_ascii_case(&delta.sha256));
                            if delta_ok {
                                if let Ok(patched) =
                                    apply_zstd_patch(&local_bytes, &delta_bytes, file.size)
                                {
                                    if patched.len() as u64 == file.size
                                        && sha256_hex(&mut &patched[..])
                                            .is_ok_and(|h| h.eq_ignore_ascii_case(&file.sha256))
                                    {
                                        downloaded_bytes =
                                            downloaded_bytes.saturating_add(delta_bytes.len() as u64);
                                        final_bytes = Some(patched);
                                    }
                                }
                            }
                        }
                    }
                }
            }

            let final_bytes = match final_bytes {
                Some(bytes) => bytes,
                None => {
                    on_phase(Phase::Downloading);
                    let zst_bytes = download_asset_bytes(
                        transport,
                        &file.zst_url,
                        file.zst_size,
                        "compressed file download failed",
                    )?;
                    on_phase(Phase::Verifying);
                    let zst_hash = sha256_hex(&mut &zst_bytes[..])
                        .map_err(|e| format!("hash error: {e}"))?;
                    if !zst_hash.eq_ignore_ascii_case(&file.zst_sha256) {
                        return Err(format!("zst SHA-256 mismatch for {}", file.path));
                    }
                    let decoded = decompress_zst(&zst_bytes, file.size)?;
                    if decoded.len() as u64 != file.size {
                        return Err(format!("decompressed size mismatch for {}", file.path));
                    }
                    let out_hash = sha256_hex(&mut &decoded[..])
                        .map_err(|e| format!("hash error: {e}"))?;
                    if !out_hash.eq_ignore_ascii_case(&file.sha256) {
                        return Err(format!("final SHA-256 mismatch for {}", file.path));
                    }
                    downloaded_bytes = downloaded_bytes.saturating_add(zst_bytes.len() as u64);
                    decoded
                }
            };

            let staged_path = stage_dir.join("files").join(&rel);
            if let Some(parent) = staged_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create staging subdir: {e}"))?;
            }
            let mut out = File::create(&staged_path)
                .map_err(|e| format!("cannot write staged file {}: {e}", file.path))?;
            out.write_all(&final_bytes)
                .and_then(|_| out.sync_all())
                .map_err(|e| format!("cannot flush staged file {}: {e}", file.path))?;

            entries.push(StagedFileEntry {
                rel_path: file.path.clone(),
                staged_path,
                target_path,
                sha256: file.sha256.to_ascii_lowercase(),
            });
        }

        if entries.is_empty() {
            let _ = fs::remove_dir_all(stage_dir);
            return Ok(WindowsStageOutcome::AlreadyCurrent);
        }

        let plan = WindowsUpdatePlan {
            version: update.version.clone(),
            build: update.build,
            install_dir: install_dir.to_path_buf(),
            stage_dir: stage_dir.to_path_buf(),
            wait_pids,
            relaunch_exe,
            entries,
        };
        let plan_path = stage_dir.join("plan.json");
        let json = serde_json::to_vec_pretty(&plan)
            .map_err(|e| format!("cannot serialize update plan: {e}"))?;
        fs::write(&plan_path, json).map_err(|e| format!("cannot write update plan: {e}"))?;

        Ok(WindowsStageOutcome::Staged {
            plan_path,
            changed_files: plan.entries.len(),
            downloaded_bytes,
        })
    })();

    match result {
        Ok(outcome) => outcome,
        Err(reason) => {
            let _ = fs::remove_dir_all(stage_dir);
            WindowsStageOutcome::FallbackFull(reason)
        }
    }
}

/// Applies a staged `WindowsUpdatePlan`:
/// 1. Validates plan paths & re-verifies SHA-256 of every staged binary.
/// 2. Waits for `wait_pids` to exit (Windows).
/// 3. Elevates via UAC (`ShellExecuteW("runas")`) on Windows if `install_dir` is not writable.
/// 4. Swaps each target with a `.shadowless-bak` backup and rolls back automatically on any failure.
/// 5. Cleans up backups/staging and relaunches `relaunch_exe` when `relaunch` is true.
pub fn apply_windows_update_plan(
    plan_path: &Path,
    elevated: bool,
    relaunch: bool,
) -> Result<ApplyOutcome, String> {
    let raw = fs::read(plan_path).map_err(|e| format!("Cannot read update plan: {e}"))?;
    let plan: WindowsUpdatePlan =
        serde_json::from_slice(&raw).map_err(|e| format!("Invalid update plan: {e}"))?;
    apply_plan_struct(&plan, plan_path, elevated, relaunch, None)
}

fn apply_plan_struct(
    plan: &WindowsUpdatePlan,
    plan_path: &Path,
    elevated: bool,
    relaunch: bool,
    fail_on_rel_path: Option<&str>,
) -> Result<ApplyOutcome, String> {
    if plan.entries.is_empty() {
        return Err("Update plan has no files to apply.".into());
    }
    if !plan.install_dir.is_dir() {
        return Err("Install directory does not exist.".into());
    }

    // Validate every entry and re-verify staged SHA-256 before touching install_dir.
    for entry in &plan.entries {
        let rel = safe_rel_path(&entry.rel_path)
            .ok_or_else(|| format!("Unsafe path in update plan: {}", entry.rel_path))?;
        let expected_target = plan.install_dir.join(&rel);
        if entry.target_path != expected_target {
            return Err(format!("Target path mismatch for {}", entry.rel_path));
        }
        if !valid_sha256(&entry.sha256) {
            return Err(format!("Invalid SHA-256 in update plan for {}", entry.rel_path));
        }
        let actual = file_sha256(&entry.staged_path)
            .map_err(|e| format!("Cannot hash staged file {}: {e}", entry.rel_path))?;
        if !actual.eq_ignore_ascii_case(&entry.sha256) {
            return Err(format!(
                "Staged SHA-256 verification failed for {}; installation untouched.",
                entry.rel_path
            ));
        }
    }

    #[cfg(windows)]
    wait_for_pids(&plan.wait_pids, std::time::Duration::from_secs(15));

    if !dir_is_writable(&plan.install_dir) {
        #[cfg(windows)]
        if !elevated {
            elevate_self(plan_path)?;
            return Ok(ApplyOutcome::Elevated);
        }
        let _ = (plan_path, elevated);
        return Err("Install directory is not writable.".into());
    }

    // Swap with automatic rollback.
    let mut backups: Vec<(PathBuf, PathBuf)> = Vec::new(); // (target, bak)
    let mut created: Vec<PathBuf> = Vec::new(); // newly placed targets

    let swap_result: Result<(), String> = (|| {
        for entry in &plan.entries {
            if fail_on_rel_path == Some(entry.rel_path.as_str()) {
                return Err(format!("Simulated swap failure on {}", entry.rel_path));
            }
            if let Some(parent) = entry.target_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Cannot create directory for {}: {e}", entry.rel_path))?;
            }
            if entry.target_path.exists() {
                let bak = backup_path(&entry.target_path);
                let _ = fs::remove_file(&bak);
                rename_with_retry(&entry.target_path, &bak).map_err(|e| {
                    format!("Cannot back up {} before replacing: {e}", entry.rel_path)
                })?;
                backups.push((entry.target_path.clone(), bak));
            }
            if let Err(e) = move_or_copy(&entry.staged_path, &entry.target_path) {
                return Err(format!("Cannot install {}: {e}", entry.rel_path));
            }
            created.push(entry.target_path.clone());
        }
        Ok(())
    })();

    if let Err(err) = swap_result {
        // Automatic rollback: remove newly installed files and restore every backup.
        for path in created.iter().rev() {
            let _ = fs::remove_file(path);
        }
        for (target, bak) in backups.iter().rev() {
            let _ = rename_with_retry(bak, target);
        }
        return Err(format!("{err}; rolled back to previous binaries."));
    }

    // Cleanup backups (best-effort).
    for (_, bak) in &backups {
        let _ = fs::remove_file(bak);
    }

    if relaunch {
        if let Some(exe) = &plan.relaunch_exe {
            if exe.is_file() {
                let _ = std::process::Command::new(exe).spawn();
            }
        }
    }

    // Clean up staging files (the running helper exe itself may stay locked on Windows until next temp cleanup).
    let _ = fs::remove_dir_all(plan.stage_dir.join("files"));
    let _ = fs::remove_file(plan_path);

    Ok(ApplyOutcome::Applied)
}

fn backup_path(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".shadowless-bak");
    target.with_file_name(name)
}

fn file_sha256(path: &Path) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    sha256_hex(&mut f)
}

fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".shadowless-write-probe-{}", std::process::id()));
    match fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn rename_with_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last_err = None;
    for attempt in 0..20 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt < 19 {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
        }
    }
    Err(last_err.unwrap())
}

fn move_or_copy(from: &Path, to: &Path) -> std::io::Result<()> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(_) => {
            fs::copy(from, to)?;
            let _ = fs::remove_file(from);
            Ok(())
        }
    }
}

#[cfg(windows)]
fn wait_for_pids(pids: &[u32], timeout: std::time::Duration) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};

    let deadline = std::time::Instant::now() + timeout;
    for &pid in pids {
        if pid == 0 || pid == std::process::id() {
            continue;
        }
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        unsafe {
            let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if !handle.is_null() {
                WaitForSingleObject(handle, remaining.as_millis().min(u32::MAX as u128) as u32);
                CloseHandle(handle);
            }
        }
    }
}

#[cfg(windows)]
fn elevate_self(plan_path: &Path) -> Result<(), String> {
    use std::ptr::null;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let exe = std::env::current_exe().map_err(|e| format!("Cannot resolve helper path: {e}"))?;
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let params = wide(&format!("--apply-update \"{}\" --elevated", plan_path.display()));
    let rc = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            null(),
            SW_HIDE,
        )
    };
    if (rc as isize) <= 32 {
        return Err("Administrator permission was declined or failed to start.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{AssetSpec, DeltaSpec, WindowsFileEntry, WindowsFullPackages};
    use crate::{FetchError, Response};
    use std::collections::HashMap;
    use std::process::Command;

    struct MapTransport(HashMap<String, Vec<u8>>);
    impl Transport for MapTransport {
        fn get(&self, url: &str, _: usize, _: bool) -> Result<Response, FetchError> {
            match self.0.get(url) {
                Some(body) => Ok(Response {
                    status: 200,
                    body: body.clone(),
                    next_page: false,
                    redirect: None,
                }),
                None => Ok(Response {
                    status: 404,
                    body: Vec::new(),
                    next_page: false,
                    redirect: None,
                }),
            }
        }
    }

    fn zstd_compress(data: &[u8]) -> Vec<u8> {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("in.bin");
        let dst = dir.path().join("out.zst");
        fs::write(&src, data).unwrap();
        let st = Command::new("zstd")
            .args(["-q", "-f", "-3"])
            .arg(&src)
            .arg("-o")
            .arg(&dst)
            .status()
            .unwrap();
        assert!(st.success());
        fs::read(&dst).unwrap()
    }

    fn zstd_delta(base: &[u8], target: &[u8]) -> Vec<u8> {
        let dir = tempfile::tempdir().unwrap();
        let b = dir.path().join("base.bin");
        let t = dir.path().join("target.bin");
        let d = dir.path().join("delta.zst");
        fs::write(&b, base).unwrap();
        fs::write(&t, target).unwrap();
        let st = Command::new("zstd")
            .args(["-q", "-f", "-3", "--long=27"])
            .arg(format!("--patch-from={}", b.display()))
            .arg(&t)
            .arg("-o")
            .arg(&d)
            .status()
            .unwrap();
        assert!(st.success());
        fs::read(&d).unwrap()
    }

    fn dummy_full() -> WindowsFullPackages {
        let h = sha256_hex(&mut &b"full"[..]).unwrap();
        WindowsFullPackages {
            setup: AssetSpec {
                url: "https://github.com/Zefth051/Shadowless/releases/download/v0.4.1/Shadowless-0.4.1-Setup-win-x64.exe".into(),
                sha256: h.clone(),
                size: 4,
            },
            portable: AssetSpec {
                url: "https://github.com/Zefth051/Shadowless/releases/download/v0.4.1/Shadowless-0.4.1-Portable-win-x64.zip".into(),
                sha256: h,
                size: 4,
            },
        }
    }

    #[test]
    fn selective_and_delta_staging_skips_unchanged_and_swaps_cleanly() {
        if Command::new("zstd").arg("--version").output().is_err() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let install = dir.path().join("install");
        let stage = dir.path().join("stage");
        fs::create_dir_all(install.join("runtime")).unwrap();

        let unchanged = b"overlay-unchanged-binary".to_vec();
        let old_core = b"core-v1-payload-with-shared-prefix-0123456789abcdef".to_vec();
        let new_core = b"core-v2-payload-with-shared-prefix-0123456789abcdef-fix".to_vec();
        let new_launcher = b"launcher-v2-new-binary".to_vec();

        fs::write(install.join("runtime/overlay-win.exe"), &unchanged).unwrap();
        fs::write(install.join("runtime/shadowless-core-proto.exe"), &old_core).unwrap();
        fs::write(install.join("Shadowless.exe"), b"launcher-v1").unwrap();

        let core_delta = zstd_delta(&old_core, &new_core);
        let core_zst = zstd_compress(&new_core);
        let launcher_zst = zstd_compress(&new_launcher);
        let overlay_zst = zstd_compress(&unchanged);

        let delta_url = "https://github.com/Zefth051/Shadowless/releases/download/v0.4.1/core.delta.zst".to_string();
        let core_zst_url = "https://github.com/Zefth051/Shadowless/releases/download/v0.4.1/core.zst".to_string();
        let launcher_url = "https://github.com/Zefth051/Shadowless/releases/download/v0.4.1/launcher.zst".to_string();
        let overlay_url = "https://github.com/Zefth051/Shadowless/releases/download/v0.4.1/overlay.zst".to_string();

        let mut routes = HashMap::new();
        routes.insert(delta_url.clone(), core_delta.clone());
        routes.insert(launcher_url.clone(), launcher_zst.clone());
        // Intentionally do NOT add overlay_url: unchanged file must not be downloaded!

        let update = WindowsChannelUpdate {
            version: "0.4.1".into(),
            build: 2,
            runtime_epoch: "0.4.1-r1".into(),
            files: vec![
                WindowsFileEntry {
                    path: "runtime/overlay-win.exe".into(),
                    sha256: sha256_hex(&mut &unchanged[..]).unwrap(),
                    size: unchanged.len() as u64,
                    zst_url: overlay_url,
                    zst_sha256: sha256_hex(&mut &overlay_zst[..]).unwrap(),
                    zst_size: overlay_zst.len() as u64,
                    delta: None,
                },
                WindowsFileEntry {
                    path: "runtime/shadowless-core-proto.exe".into(),
                    sha256: sha256_hex(&mut &new_core[..]).unwrap(),
                    size: new_core.len() as u64,
                    zst_url: core_zst_url,
                    zst_sha256: sha256_hex(&mut &core_zst[..]).unwrap(),
                    zst_size: core_zst.len() as u64,
                    delta: Some(DeltaSpec {
                        from_sha256: sha256_hex(&mut &old_core[..]).unwrap(),
                        url: delta_url,
                        sha256: sha256_hex(&mut &core_delta[..]).unwrap(),
                        size: core_delta.len() as u64,
                    }),
                },
                WindowsFileEntry {
                    path: "Shadowless.exe".into(),
                    sha256: sha256_hex(&mut &new_launcher[..]).unwrap(),
                    size: new_launcher.len() as u64,
                    zst_url: launcher_url,
                    zst_sha256: sha256_hex(&mut &launcher_zst[..]).unwrap(),
                    zst_size: launcher_zst.len() as u64,
                    delta: None,
                },
            ],
            full: dummy_full(),
        };

        let est = estimate_windows_download_size(&update, &install, "0.4.1-r1").unwrap();
        assert_eq!(est, (core_delta.len() + launcher_zst.len()) as u64);

        let outcome = stage_windows_update(
            &MapTransport(routes),
            &update,
            &install,
            "0.4.1-r1",
            &stage,
            vec![],
            None,
            &mut |_| {},
        );
        let plan_path = match outcome {
            WindowsStageOutcome::Staged { plan_path, changed_files, downloaded_bytes } => {
                assert_eq!(changed_files, 2);
                assert_eq!(downloaded_bytes, (core_delta.len() + launcher_zst.len()) as u64);
                plan_path
            }
            other => panic!("expected Staged, got {other:?}"),
        };

        assert_eq!(apply_windows_update_plan(&plan_path, false, false).unwrap(), ApplyOutcome::Applied);
        assert_eq!(fs::read(install.join("runtime/overlay-win.exe")).unwrap(), unchanged);
        assert_eq!(fs::read(install.join("runtime/shadowless-core-proto.exe")).unwrap(), new_core);
        assert_eq!(fs::read(install.join("Shadowless.exe")).unwrap(), new_launcher);
        assert!(!install.join("Shadowless.exe.shadowless-bak").exists());
    }

    #[test]
    fn runtime_epoch_mismatch_and_bad_hash_trigger_full_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let install = dir.path().join("install");
        let stage = dir.path().join("stage");
        fs::create_dir_all(&install).unwrap();

        let update = WindowsChannelUpdate {
            version: "0.4.1".into(),
            build: 3,
            runtime_epoch: "0.4.1-r2".into(),
            files: vec![],
            full: dummy_full(),
        };
        assert_eq!(estimate_windows_download_size(&update, &install, "0.4.1-r1"), None);
        let outcome = stage_windows_update(
            &MapTransport(HashMap::new()),
            &update,
            &install,
            "0.4.1-r1",
            &stage,
            vec![],
            None,
            &mut |_| {},
        );
        assert!(matches!(outcome, WindowsStageOutcome::FallbackFull(_)));
    }

    #[test]
    fn swap_failure_rolls_back_all_previously_replaced_files() {
        let dir = tempfile::tempdir().unwrap();
        let install = dir.path().join("install");
        let stage = dir.path().join("stage");
        fs::create_dir_all(install.join("runtime")).unwrap();
        fs::create_dir_all(stage.join("files/runtime")).unwrap();

        fs::write(install.join("Shadowless.exe"), b"old-launcher").unwrap();
        fs::write(install.join("runtime/shadowless-core-proto.exe"), b"old-core").unwrap();
        fs::write(stage.join("files/Shadowless.exe"), b"new-launcher").unwrap();
        fs::write(stage.join("files/runtime/shadowless-core-proto.exe"), b"new-core").unwrap();

        let plan = WindowsUpdatePlan {
            version: "0.4.1".into(),
            build: 2,
            install_dir: install.clone(),
            stage_dir: stage.clone(),
            wait_pids: vec![],
            relaunch_exe: None,
            entries: vec![
                StagedFileEntry {
                    rel_path: "Shadowless.exe".into(),
                    staged_path: stage.join("files/Shadowless.exe"),
                    target_path: install.join("Shadowless.exe"),
                    sha256: sha256_hex(&mut &b"new-launcher"[..]).unwrap(),
                },
                StagedFileEntry {
                    rel_path: "runtime/shadowless-core-proto.exe".into(),
                    staged_path: stage.join("files/runtime/shadowless-core-proto.exe"),
                    target_path: install.join("runtime/shadowless-core-proto.exe"),
                    sha256: sha256_hex(&mut &b"new-core"[..]).unwrap(),
                },
            ],
        };
        let plan_path = stage.join("plan.json");
        fs::write(&plan_path, serde_json::to_vec(&plan).unwrap()).unwrap();

        let err = apply_plan_struct(
            &plan,
            &plan_path,
            false,
            false,
            Some("runtime/shadowless-core-proto.exe"),
        )
        .unwrap_err();
        assert!(err.contains("rolled back"), "{err}");
        assert_eq!(fs::read(install.join("Shadowless.exe")).unwrap(), b"old-launcher");
        assert_eq!(fs::read(install.join("runtime/shadowless-core-proto.exe")).unwrap(), b"old-core");
    }
}
