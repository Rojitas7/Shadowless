# Linux Cross-Build for Windows 0.4.0 Release

Scripts in this directory build the Shadowless 0.4.0 Windows x64 Portable ZIP and Setup EXE on a Linux host without MSVC or `pwsh`.

## Prerequisites

- Rust toolchain with `x86_64-pc-windows-msvc` target installed (`rustup target add x86_64-pc-windows-msvc`)
- LLVM tools: `clang-cl`, `lld-link`, `llvm-lib`, `llvm-readobj`
- .NET 10 SDK (`dotnet` on `PATH` or via `DOTNET_BIN`)
- `xwin` **0.10.0** (`cargo install --locked xwin --version 0.10.0`) with MSVC CRT + Windows SDK splatted into `XWIN_DIR`:
  ```bash
  xwin --accept-license splat --output "$XWIN_DIR"
  ```
- Python 3
- `wine` + `winepath` and a display (`DISPLAY`/`WAYLAND_DISPLAY`, or `xvfb-run`) for the Inno Setup step

## Pinned Inputs & Hashes

| Artifact | Version / Pin | SHA-256 |
|---|---|---|
| `xwin` | `0.10.0` | crates.io lockfile (`cargo install --locked xwin --version 0.10.0`) |
| `obs-studio-32.2.2-source.zip` | OBS `32.2.2` | `f15f001f1fa526405318835f44f9910046502f496ebc3a30d5296a5018b831aa` |
| `innosetup-7.1.0-x64.exe` | Inno Setup `7.1.0` | `0362a383ed217d4c4239b5933866dd96d3eb2102737da92f80f6057a4b40df2f` |
| Reusable Portable ZIP (`PKG_REUSE_DIR`) | Matching OBS 32.2.2 / FFmpeg n9.1 / mpv `git-bcde6b93cc` | Verified per-file against `SHA256SUMS.txt` |

## Command Order

Set the environment variables for your checkout and workspace (all paths are caller-supplied):

```bash
export SRC=/path/to/clean-shadowless-checkout
export XWIN_DIR=/path/to/xwin-splat
export PKG_REUSE_DIR=/path/to/dir-with-Shadowless-0.4.0-Portable-win-x64.zip
export OBS_SOURCE_ZIP=/path/to/obs-studio-32.2.2-source.zip
export WORK_DIR=/path/to/work
export OUT_DIR=/path/to/out
export NUGET_PACKAGES="${NUGET_PACKAGES:-$HOME/.nuget/packages}"   # optional; set DOTNET_OFFLINE=1 for offline restore
export INNO_SETUP_EXE=/path/to/innosetup-7.1.0-x64.exe             # for build_setup.sh
export WINEPREFIX="$WORK_DIR/wine-iscc"                            # isolated Wine prefix for build_setup.sh
```

Run the steps in order:

```bash
# 1. Extract & SHA-256 verify reusable third-party runtime, OBS SDK headers, and generate mpv.lib / obs.lib
python3 -I tools/release/windows/linux-cross/prepare_inputs.py

# 2. Build the 4 Rust Windows x64 binaries (set CARGO_OFFLINE=1 for offline builds)
bash tools/release/windows/linux-cross/build_rust.sh

# 3. Publish self-contained .NET EngineHost + cross-compile native ObsBridge & ProcessAudio DLLs
bash tools/release/windows/linux-cross/build_dotnet_and_native.sh

# 4. Stage first-party outputs, notices, BUILD.txt, SHA256SUMS.txt, and deterministic Portable ZIP
python3 -I tools/release/windows/linux-cross/stage_and_package.py

# 5. Validate staged directory and Portable ZIP against release gates
python3 -I "$SRC/tools/release/windows/check_package.py" "$WORK_DIR/stage"
python3 -I "$SRC/tools/release/windows/check_package.py" "$OUT_DIR/Shadowless-0.4.0-Portable-win-x64.zip"

# 6. Build the Setup EXE via Inno Setup 7.1.0 under an isolated Wine prefix (requires a display)
bash tools/release/windows/linux-cross/build_setup.sh
```

## Known Differences vs MSVC CI

- **Toolchain & codegen**: Rust and native C++20 DLLs are linked/compiled with `lld-link` and `clang-cl` against `xwin` CRT/WinSDK rather than MSVC `link.exe`/`cl.exe`. PE headers, timestamps, and machine code differ; `lld-link` emits PE VC linker version `14.0` (passes `check_package.py`'s `<= 14.51` gate).
- **`_udiv128` shim (`clang_udiv128_shim.h`)**: `libobs` headers call MSVC's `_udiv128` intrinsic on x64, which `clang-cl` does not provide as a built-in. `build_dotnet_and_native.sh` force-includes `clang_udiv128_shim.h` (`/FI`) when compiling `ShadowlessProcessAudio.cpp`, implementing `_udiv128` via `unsigned __int128`.
- **Line endings & metadata**: Text notices copied from a Linux checkout keep LF line endings unless normalized, and `BUILD.txt` records the Linux cross-build toolchain versions.

## What Cannot Be Verified on Linux

- **Windows runtime smoke tests**: `tools/release/windows/Test-InstalledRelease04.ps1` and `Test-QuickEditor04.ps1` require a real Windows 10/11 host.
- **VC++ Redistributable Authenticode check**: Live signature verification of Microsoft's `vc_redist.x64.exe` (run in Windows CI) cannot run natively on Linux.
