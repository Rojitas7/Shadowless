# Repository licence audit

Source snapshot `ca93b541e8bc2d4f5268a9bab40b10ed6e7e23b6` on `duo/u040c-codex`. File scans cover the tracked tree at that commit. Contributor counts use all refs available to local Git at the time of the command. **CONFIRMED** means the cited repository evidence supports the stated declaration or text. **UNKNOWN** means the evidence leaves the grant, component mapping or version unresolved. Release-specific evidence applies to the artifacts cited in those records.

## Root licence and attribution

The exact root text is [LICENSE](../../../LICENSE), titled “GNU GENERAL PUBLIC LICENSE”, “Version 2, June 1991” (`LICENSE:1–2`). It is 339 lines and 18,092 bytes, Git blob `d159169d1050894d3ea3b98e1c965c4058208fe1`, SHA-256 `8177f97513213526df2cf6184d8ff986c675afb514d4e68a404010521b880643`. The retained Captail baseline `5f633f5:LICENSE` resolves to the same blob. To retrieve the exact bytes, use `git cat-file blob d159169d1050894d3ea3b98e1c965c4058208fe1`.

The repository's project grant is expressly **GPL-2.0-or-later**. The “or later” declaration is in `README.md:335`, `THIRD_PARTY_NOTICES.md:5–8` and `licenses/README.md:3`.

The supplemental texts are GPL version 3 (`licenses/GPL-3.0.txt:1–4`), LGPL version 3 (`licenses/LGPL-3.0.txt:1–4`) and LGPL version 2.1 (`licenses/LGPL-2.1.txt:1–4`). `licenses/README.md:4–12` identifies the FSF source and explains the scope of these generic texts.

| Named copyright holder or attribution | Evidence and scope |
| --- | --- |
| Free Software Foundation, Inc. | Copyright 1989, 1991 on the GPL v2 text, `LICENSE:4`. Copyright 2007 on the GPL v3 text, `linux/third_party/gpu-screen-recorder/LICENSE:4`. |
| Original authors of Captail, attributed to FaulMit | `THIRD_PARTY_NOTICES.md:5–8` states the original authors retain their copyrights. `store-listing/listing.json:67` names “faulmit and Shadowless contributors” in its 2026 notice. The notices do not identify an exhaustive set of holders or document assignments. |
| Hugh Bailey and contributors, Shadowless contributors | OBS Studio and the Shadowless adaptation respectively, `native/ProcessAudio/ShadowlessProcessAudio.cpp:8–9`. |
| dec05eba | Upstream GSR recorder, CLI and KMS helper manuals, `linux/third_party/gpu-screen-recorder/gpu-screen-recorder.1:822`, `linux/third_party/gpu-screen-recorder/gsr-cli.1:131`, `linux/third_party/gpu-screen-recorder/gsr-kms-server.1:65`. |
| NVIDIA Corporation, rxi, Sean Barrett and the Wayland protocol authors | GSR imports identify NVIDIA (`external/NvFBC.h:7`, `external/nvEncodeAPI.h:4`), rxi (`external/sj.h:1–2`), Sean Barrett (`external/stb_image_write.h:1689`), Sebastian Wick, Erwin Burema, AMD, Collabora, Xaver Hugl and Red Hat (`protocol/color-management-v1.xml:4–9`, `protocol/xdg-output-unstable-v1.xml:5`). Paths in this row are relative to `linux/third_party/gpu-screen-recorder/`. |
| Mark Terence Tiglao | Copyright 2025, reduced game catalogue source, `THIRD_PARTY_NOTICES.md:69–81`. |
| Mark Heath, havendv, .NET Foundation and Contributors | NAudio, H.NotifyIcon and .NET respectively, `licenses/third-party/windows/NAudio-c89fee9-license.txt:1`, `licenses/third-party/windows/H.NotifyIcon-bcaaabe-LICENSE.md:3`, `licenses/third-party/windows/dotnet-runtime-10.0.15-LICENSE.TXT:3`. Component-specific notices retain additional third-party holder statements. |

### Contributors

`git shortlog -sn --all`, names as printed by Git, including case and alias differences.

| Name | Commits |
| --- | ---: |
| Zefth051 | 168 |
| FaulMit | 62 |
| claude | 11 |
| codex | 6 |
| dependabot[bot] | 2 |
| Codex | 1 |
| Zefth | 1 |
| halsatif | 1 |

## SPDX headers by top-level area

Search basis: `git grep -nI 'SPDX-License-Identifier' HEAD`. Header counts below are file-leading identifier declarations. The two XZ script copies and two REUSE file headers all live in the preserved third-party evidence.

| Top-level area | Header count by licence ID |
| --- | --- |
| `licenses/` | `0BSD` 2, `BSD-3-Clause` 1, `curl` 1 |
| Root files, `.github/`, `docs/`, `installer/`, `linux/`, `native/`, `packaging/`, `prototypes/`, `site/`, `src/`, `store-listing/`, `tools/` | 0 in each area |

Header evidence: `licenses/third-party/linux/xz/upstream-xz/build-aux/license-check.sh:2`, `licenses/third-party/mpv/notices/xz/build-aux/license-check.sh:2`, `licenses/third-party/linux/libssh2/upstream-libssh2/REUSE.toml:3`, `licenses/third-party/linux/curl/upstream-curl/REUSE.toml:1`.

The same search returns 555 matching lines, all under `licenses/`. Alongside the four headers, there are 450 REUSE TOML assignments, 92 stand-alone identifier lines inside copied notices and nine inline mentions or table rows. The 92 notice lines by expression are `Unicode-3.0` 74, `BSD-3-Clause` 5, `Apache-2.0 OR MIT` 3, `0BSD` 1, `GPL-2.0-or-later` 2, `MIT` 2, `GPL-2.0 WITH Linux-syscall-note` 2, `LicenseRef-PD-hp OR CC0-1.0 OR 0BSD OR MIT-0 OR MIT` 2 and `Apache-2.0 WITH LLVM-exception` 1. These are occurrence counts, including copied notices and alternate licence terms.

## Component inventory

### Project source, Windows dependencies and native modules

| Component / path | Declared licence or preserved terms | Evidence | Status |
| --- | --- | --- | --- |
| Captail / Shadowless project source | GPL-2.0-or-later | `README.md:335`, `THIRD_PARTY_NOTICES.md:5–8`, `docs/DEPENDENCY_AUDIT.md:6–13`, `LICENSE:1–7` | CONFIRMED |
| `native/ObsBridge/` | Project-level GPL-2.0-or-later declaration. The bridge is present in Captail history at `cc6ced0` and builds from repository source. | `README.md:335`, `native/ObsBridge/CMakeLists.txt:2–7`, `src/Shadowless/Shadowless.csproj:135–151` | CONFIRMED |
| `native/ObsCaptureFixture/` | Project GPL-2.0-or-later declaration. D3D11/DXGI test fixture present in Captail history at `cc6ced0`. | `README.md:335`, `native/ObsCaptureFixture/CMakeLists.txt:2–7` | CONFIRMED |
| `native/PortableLauncher/` | Project GPL-2.0-or-later declaration. Windows launcher first appears on this history at Shadowless commit `42093e9`. | `README.md:335`, `native/PortableLauncher/CMakeLists.txt:2–11` | CONFIRMED |
| `native/ProcessAudio/` | GPL-2.0-or-later. Adapts process-loopback portions of OBS 32.2.2 `plugins/win-wasapi/win-wasapi.cpp`. Builds a minimal import library from `Obs.def` using the acquired SDK headers. | `native/ProcessAudio/README.md:8–22`, `native/ProcessAudio/ShadowlessProcessAudio.cpp:3–9`, `THIRD_PARTY_NOTICES.md:25–31` | CONFIRMED |
| Windows OBS Studio / libobs 32.2.2 and OBS SDK | GPL-2.0-or-later at OBS project level. Runtime and SDK acquired by the project build. | `THIRD_PARTY_NOTICES.md:16–31`, `src/Shadowless/Shadowless.csproj:92–107`, `licenses/third-party/obs/README.md:3–15` | CONFIRMED |
| OBS bundled libcaption and json11 | MIT and MIT wording, respectively | `licenses/third-party/obs/OBS-bundled/libcaption/LICENSE.txt:1–7`, `licenses/third-party/obs/OBS-bundled/json11/LICENSE.txt:1–9` | CONFIRMED |
| OBS bundled BLAKE2 | CC0, OpenSSL License or Apache-2.0, as stated in the preserved notice | `licenses/third-party/obs/OBS-bundled/blake2/LICENSE.blake2:1–9` | CONFIRMED |
| OBS bundled w32-pthreads | LGPL, with LGPL 2.1 text | `licenses/third-party/obs/w32-pthreads/README:3–6`, `licenses/third-party/obs/w32-pthreads/COPYING.LIB:1–2` | CONFIRMED |
| Windows BtbN FFmpeg, `n9.0.2-49-gc179411bbb` | Selected shared/static archives documented as LGPL builds with LGPL-3.0 text. Optional components carry separate terms. | `THIRD_PARTY_NOTICES.md:33–40`, `src/Shadowless/Shadowless.csproj:98–102`, `licenses/third-party/ffmpeg/README.md:3–7` | CONFIRMED |
| Windows libmpv, `git-bcde6b93cc` | mpv source default GPL-2.0-or-later, with a conditional LGPL-2.1-or-later configuration. Selected build records embedded FFmpeg with `--enable-gpl --enable-version3`. The exact aggregate DLL licence expression is unresolved in the repo. | `THIRD_PARTY_NOTICES.md:42–54`, `src/Shadowless/Shadowless.csproj:77–90`, `licenses/third-party/mpv/notices/mpv/Copyright:3–13`, `licenses/third-party/mpv/README.md:3–25` | UNKNOWN |
| Direct NuGet NAudio 2.3.0 and locked NAudio.Asio, .Core, .Midi, .Wasapi, .WinForms and .WinMM 2.3.0 | MIT at the NAudio project level. Two ProcessAudio QA executables also directly reference NAudio 2.3.0. | `src/Shadowless/Shadowless.csproj:26–29`, `src/Shadowless/packages.lock.json:14–26`, `src/Shadowless/packages.lock.json:41–85`, `THIRD_PARTY_NOTICES.md:58`, `licenses/third-party/windows/NAudio-c89fee9-license.txt:1–7`, `tools/ProcessAudioQa/Target/ProcessAudioQaTarget.csproj:18`, `tools/ProcessAudioQa/Target/Child/ProcessAudioQaChild.csproj:19` | CONFIRMED |
| Direct NuGet H.NotifyIcon.Wpf 2.4.1 and locked H.NotifyIcon 2.4.1 | MIT at the H.NotifyIcon project level | `src/Shadowless/Shadowless.csproj:28`, `src/Shadowless/packages.lock.json:5–12`, `src/Shadowless/packages.lock.json:33–39`, `THIRD_PARTY_NOTICES.md:59`, `licenses/third-party/windows/H.NotifyIcon-bcaaabe-LICENSE.md:1–8` | CONFIRMED |
| Locked H.GeneratedIcons.System.Drawing 2.4.1 | Transitive via H.NotifyIcon. The project-level MIT notice is preserved. A declaration explicitly naming this package was not found. | `src/Shadowless/packages.lock.json:28–39`, `THIRD_PARTY_NOTICES.md:56–63` | UNKNOWN |
| .NET SDK and WPF target, .NET/Windows Desktop runtime notices | Project targets `net10.0-windows10.0.22621.0`, WPF, win-x64. MIT is evidenced for .NET runtime, WPF and WinForms 10.0.15 in the audited Windows 0.3.0 draft. | `src/Shadowless/Shadowless.csproj:1–11`, `licenses/third-party/windows/README.md:3–8`, `licenses/third-party/windows/dotnet-runtime-10.0.15-LICENSE.TXT:1–3`, `licenses/third-party/windows/dotnet-wpf-10.0.15-LICENSE.TXT:1–3`, `licenses/third-party/windows/dotnet-winforms-10.0.15-LICENSE.TXT:1–3` | CONFIRMED |
| System.Drawing.Common 10.0.0 | MIT. Windows draft notice collection includes it and neither the project file nor its current lock declares it. | `THIRD_PARTY_NOTICES.md:60`, `licenses/third-party/windows/system.drawing.common-10.0.0-LICENSE.TXT:1–3`, `licenses/third-party/windows/README.md:5–8`, `src/Shadowless/packages.lock.json:3–87` | CONFIRMED |
| Microsoft.Win32.SystemEvents 10.0.0 | Draft NuGet third-party notices are preserved. Package-specific licence and current publish membership remain unresolved. | `licenses/third-party/windows/README.md:5–8`, `licenses/third-party/windows/microsoft.win32.systemevents-10.0.0-THIRD-PARTY-NOTICES.TXT:1`, `src/Shadowless/packages.lock.json:3–87` | UNKNOWN |
| Visual C++ app-local CRT DLLs | Release script copies `vcruntime140.dll`, `vcruntime140_1.dll` and `msvcp140.dll` from installed Visual Studio. The script cites the installation's `redist.txt`. Exact licence text and deployed CRT version are unresolved here. | `tools/BuildRelease.ps1:116`, `tools/AddVcRuntime.ps1:2–8`, `tools/AddVcRuntime.ps1:16–34` | UNKNOWN |
| Inno Setup compiler, Windows build tooling | Release workflow pins and verifies the installer for the compiler. The cited workflow supplies no licence text for the compiler or redistributed setup stub. | `.github/workflows/release.yml:113–142`, `docs/RELEASING.md:91–97` | UNKNOWN |
| `prototypes/core/` | Project GPL-2.0-or-later declaration. The Cargo manifest declares no third-party crate dependencies. | `README.md:335`, `prototypes/core/Cargo.toml:1–9` | CONFIRMED |

### Linux engine, Linux dependencies and embedded assets

The `GSR` row in `docs/DEPENDENCY_AUDIT.md:21` describes the older external 6.1.5 setup. The current evidence records a vendored 6.1.7 engine and distinguishes the old draft (`linux/third_party/GSR_PROVENANCE.md:3–15`, `docs/platform-linux/DEPENDENCY_AUDIT.md:23`). GSR's upstream GPL v3 text is byte-identical to `licenses/GPL-3.0.txt` (SHA-256 `3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986`).

| Component / path | Declared licence or preserved terms | Evidence | Status |
| --- | --- | --- | --- |
| `linux/third_party/gpu-screen-recorder/` | GPL-3.0-only. GSR 6.1.7 imported from dec05eba, upstream commit `1d4946a16139b446e6308f741e9ba99f2ed5b3a7`. The repository records Shadowless changes and compiles the recorder and KMS helper. | `linux/third_party/GSR_PROVENANCE.md:3–23`, `linux/third_party/gpu-screen-recorder/README.md:268–269`, `linux/third_party/gpu-screen-recorder/LICENSE:1–6`, `linux/engine/build.sh:6–14` | CONFIRMED |
| `linux/engine/launch-recorder`, `linux/plugins/` and GSR's `plugin/plugin.h` | Shadowless project declaration and the upstream GSR GPL-3.0-only declaration are documented. The overlay builds against the header from the same imported GSR tree. A separate header or combined-plugin grant is unresolved. | `README.md:335`, `linux/third_party/GSR_PROVENANCE.md:7–20`, `linux/plugins/ShadowlessOverlay.pro:3–10`, `docs/platform-linux/DEPENDENCY_AUDIT.md:23` | UNKNOWN |
| GSR `external/NvFBC.h` and `external/nvEncodeAPI.h` | Inline NVIDIA grants use MIT wording. | `linux/third_party/gpu-screen-recorder/external/NvFBC.h:7–25`, `linux/third_party/gpu-screen-recorder/external/nvEncodeAPI.h:2–25` | CONFIRMED |
| GSR `external/stb_image_write.h` | MIT or Unlicense/public domain wording inline | `linux/third_party/gpu-screen-recorder/external/stb_image_write.h:1686–1723` | CONFIRMED |
| GSR `external/sj.h` | Public-domain statement by rxi, with no SPDX expression given | `linux/third_party/gpu-screen-recorder/external/sj.h:1–2` | CONFIRMED |
| GSR Wayland color management and xdg-output protocol XML | Inline MIT-style notices with the condition that the following paragraph also be retained, consistent with MIT-open-group wording. | `linux/third_party/gpu-screen-recorder/protocol/color-management-v1.xml:3–29`, `linux/third_party/gpu-screen-recorder/protocol/xdg-output-unstable-v1.xml:4–25` | CONFIRMED |
| GSR Meson subprojects | FFmpeg, LAME, mbedTLS, nv-codec-headers, Opus, SRT and x264 have tracked wrap declarations and some build glue/patches. Exact enabled fallback versions and licence mapping for a given engine build are unresolved here. | `linux/third_party/gpu-screen-recorder/meson.build:78–102`, `linux/third_party/gpu-screen-recorder/subprojects/ffmpeg.wrap:1`, `linux/third_party/GSR_PROVENANCE.md:33–36` | UNKNOWN |
| Linux Qt 6 and Qt modules | Recorded 6.12.0 package declaration includes LGPL-3.0-only and GPL-3.0-only options. Preserved Qt module REUSE records give file-scope terms and additional options. | `linux/app/ShadowlessLinux.pro:1`, `docs/platform-linux/DEPENDENCY_AUDIT.md:19`, `licenses/third-party/linux/qt6-multimedia/upstream-qtmultimedia/REUSE.toml:1–15` | CONFIRMED |
| Linux FFmpeg and libmpv | Recorded Arch FFmpeg `2:9.0.2-2.1` GPL-3.0-only and libmpv `1:0.41.0-6.1` GPL-2.0-or-later AND LGPL-2.1-or-later. | `docs/platform-linux/DEPENDENCY_AUDIT.md:20–21`, `linux/app/ShadowlessLinux.pro:20–21` | CONFIRMED |
| Linux LayerShellQt library and Wayland plugin | Recorded 6.8.2 baseline and later package updates. The tracked upstream dep5 file declares CC0-1.0 for `*.kdev4`. The library/plugin licence expression remains unresolved from that file. | `docs/platform-linux/DEPENDENCY_AUDIT.md:22`, `docs/platform-linux/DEPENDENCY_AUDIT.md:72–76`, `linux/app/ShadowlessLinux.pro:27–30`, `licenses/third-party/linux/layer-shell-qt/upstream-layer-shell-qt-6.8.2.tar.xz/layer-shell-qt-6.8.2/.reuse/dep5:1–8` | UNKNOWN |
| AppImage type2 runtime and linked sources | Runtime MIT. Preserved notices identify libfuse LGPL-2.1 and other FUSE files GPL-2.0, squashfuse BSD-2-Clause wording, musl and mimalloc MIT, zlib Zlib and zstd BSD-3-Clause alongside a GPL v2 text. | `linux/packaging/build_appimage.py:20`, `licenses/third-party/linux/README.md:18–21`, `licenses/third-party/linux/appimage-runtime/upstream/LICENSE.type2-runtime:1–7`, `licenses/third-party/linux/NOTICE_MANIFEST.json:7087–7146` | CONFIRMED |
| `src/Shadowless/Assets/GameCatalog.json`, also embedded on Linux | MIT. Reduced Discord Quest Completer catalogue from `53191138e647304dc7dce6a6ace77ae19f8309c3`. Full notice is in the root notices. | `THIRD_PARTY_NOTICES.md:67–99`, `src/Shadowless/Assets/GameCatalog.json:1`, `src/Shadowless/Shadowless.csproj:44–45`, `linux/app/resources.qrc:4` | CONFIRMED |
| Game badge artwork used by Discord presence | External artwork referenced via the pinned catalogue. Individual artwork provenance and terms are unresolved. | `src/Shadowless/DiscordPresence.cs:25–28`, `docs/agent/CAPTURE.md:128–131` | UNKNOWN |
| `src/Shadowless/Assets/ReplaySaved.wav`, `linux/app/assets/ReplaySaved.wav`, shipped icons and screenshot artwork | Asset-specific origin and declarations unresolved. The two WAV copies have identical bytes. | `src/Shadowless/Shadowless.csproj:38–47`, `linux/app/resources.qrc:3–37`, `docs/DEPENDENCY_AUDIT.md:37` | UNKNOWN |

### Transitive notice indexes

The following tracked indexes give component-by-component paths to original declarations and copyright notices. A notice inventory can include optional, test and build inputs as well as shipped components. The rows capture the index scope and known limits.

| Component / path | Declared licence or preserved terms | Evidence | Status |
| --- | --- | --- | --- |
| `licenses/third-party/obs/` | 74 indexed notice files for OBS dependency and source archives. The directory also preserves build provenance and mappings for the reviewed Portable. | `licenses/third-party/obs/SOURCES.json:1–14`, `licenses/third-party/obs/README.md:3–23` | CONFIRMED |
| `licenses/third-party/ffmpeg/` | 2,738 indexed notice chunks, including compiler and Rust dependencies. Cargo metadata gives component expressions such as Apache-2.0 OR MIT, 0BSD OR MIT OR Apache-2.0, and Unlicense OR MIT. The index records inline-only headers and the upstream-package omissions. | `licenses/third-party/ffmpeg/SOURCES.json:1–11`, `licenses/third-party/ffmpeg/SOURCES.json:24679–24693`, `licenses/third-party/ffmpeg/rust/CRATE_NOTICES.txt:46`, `licenses/third-party/ffmpeg/rust/CRATE_NOTICES.txt:528`, `licenses/third-party/ffmpeg/rust/CRATE_NOTICES.txt:944`, `licenses/third-party/ffmpeg/README.md:20–34` | CONFIRMED |
| `licenses/third-party/mpv/` | 88 selected source components with original notice filenames. The tracked review records shared-build evidence from the standalone executable's PDB and direct DLL evidence for mpv and FFmpeg. | `licenses/third-party/mpv/SOURCE_MANIFEST.json:1–9`, `licenses/third-party/mpv/README.md:3–36` | CONFIRMED |
| `licenses/third-party/linux/` | 2,625 indexed notice records for package, Rust and runtime sources. MIT, Apache-2.0, Unicode-3.0, GPL and LGPL texts appear among the component notices. The source supplement and artifact receipts identify the applicable packages and exact versions. | `licenses/third-party/linux/NOTICE_MANIFEST.json:1–20`, `licenses/third-party/linux/README.md:8–37`, `docs/platform-linux/DEPENDENCY_AUDIT.md:56–86` | CONFIRMED |

### Vendored files without a standalone component licence

- The GSR import has a top-level `LICENSE`. The NVIDIA, stb and sj headers under `external/` and the Wayland XML files under `protocol/` carry the inline evidence listed above. `sj.h` supplies a two-line origin and public-domain statement.
- The vendored reduced game catalogue has no adjacent licence file. Its full MIT notice is preserved in `THIRD_PARTY_NOTICES.md:79–99`.
- The standalone Windows FFmpeg inventory reports an empty `components_without_standalone_text` list and names three header-only notice components. It also records 18 crate cases where original package licence files were omitted and upstream or canonical text was collected (`licenses/third-party/ffmpeg/SOURCES.json:24679–24693`, `licenses/third-party/ffmpeg/README.md:20–27`).
- The tracked WAV and icon assets have no adjacent component licence or established third-party origin in the cited evidence. GSR's Meson wraps describe build inputs whose source trees are absent from the tracked GSR import.

## Questions for external verification

1. What exact licences and copyright notices accompany the published Windows libmpv DLL and its statically linked components, the Visual C++ CRT DLLs, the Inno Setup output stub, and the package metadata for H.GeneratedIcons.System.Drawing and Microsoft.Win32.SystemEvents?
2. What exact licences and revision-level declarations apply to the LayerShellQt binary/plugin and GSR plugin header? Which system libraries or Meson fallback sources does the selected Linux engine build use, and which tracked notices map to those versions?
3. Do the release downloads and source supplements for the candidate hashes match the dependency, source and notice inventories in this tree, including the .NET runtime version and optional versus shipped dependencies?
4. Who created the notification sound, icons and screenshot artwork, and which declarations apply to them and the externally referenced game artwork? Are there additional project copyright notices or contribution agreements outside the tree?
