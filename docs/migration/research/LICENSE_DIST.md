# Windows binary distribution provenance

Scope: the 0.4.0 Windows x64 candidate pins for libmpv, standalone FFmpeg,
the app-local Visual C++ CRT, and the OBS runtime. Binary paths below are
relative to the application runtime directory. [ADR 0008](../../agent/decisions/0008-licence-gpl3-or-later.md)
holds the public distribution gate.

## Acquisition pins

SHA-256 values identify download archives. The binary table below maps
individual payload files to those inputs.

| Input | Upstream asset | SHA-256 | Repository pin |
| --- | --- | --- | --- |
| mpv | [shinchiro release `20261111`, `mpv-dev-x86_64-20261111-git-bcde6b93cc.7z`](https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261111) | `273c079b11ea5575822f972756f4c9a71149a5c10130353abeb8586738938452` | [AcquireMpvRuntime.ps1](../../../tools/AcquireMpvRuntime.ps1) |
| FFmpeg shared | [`ffmpeg-n9.1-12-g79619c55e3-win64-lgpl-shared-9.1.zip`](https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/expanded_assets/autobuild-2026-12-07-13-42) | `0a815b30835695c08bdcc280ae288378d636f3d42f1421521ce74df3ce9e0a4c` | [ffmpeg.lock.json](../../../tools/deps/ffmpeg.lock.json), [AcquireFfmpegRuntime.ps1](../../../tools/AcquireFfmpegRuntime.ps1) |
| FFmpeg static | [`ffmpeg-n9.1-12-g79619c55e3-win64-lgpl-9.1.zip`](https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/expanded_assets/autobuild-2026-12-07-13-42) | `4804a168093f1b10f9cd63317a2be51a4ea93cf38bea17b6ce5df3e2901b4522` | [ffmpeg.lock.json](../../../tools/deps/ffmpeg.lock.json), [BuildStorePackage.ps1](../../../tools/BuildStorePackage.ps1) |
| OBS runtime | [`OBS-Studio-32.2.2-Windows-x64.zip`](https://github.com/obsproject/obs-studio/releases/tag/32.2.2) | `4d6e40e3ab155f56b30de517380566a206d74b63cdf5ad49aa596924768f97e1` | [AcquireObsRuntime.ps1](../../../tools/AcquireObsRuntime.ps1) |
| OBS SDK headers | [`obs-studio/archive/refs/tags/32.2.2.zip`](https://github.com/obsproject/obs-studio/archive/refs/tags/32.2.2.zip), build input for ProcessAudio | `f15f001f1fa526405318835f44f9910046502f496ebc3a30d5296a5018b831aa` | [AcquireObsPluginSdk.ps1](../../../tools/AcquireObsPluginSdk.ps1) |
| Visual C++ CRT | Installed Visual Studio `VC\Redist\MSVC\<version>\x64\Microsoft.VC*.CRT` | Unpinned. The script selects the latest eligible Visual Studio installation and searches its CRT folders by descending version. | [AddVcRuntime.ps1](../../../tools/AddVcRuntime.ps1), [BuildRelease.ps1](../../../tools/BuildRelease.ps1) |

## Per-binary provenance

The [project file](../../../src/Shadowless/Shadowless.csproj) stages OBS's
`bin/64bit` binaries at the runtime root and preserves OBS's plugin and data
paths. The four OBS helpers at the runtime root are copied when present.
The [OBS mapping](../../../licenses/third-party/obs/BUILD_PROVENANCE.json)
records archive paths, binary hashes and source mappings for all 34 upstream
OBS binaries in the reviewed 0.3.0 Portable. Its OBS archive hash matches
the current pin. A supplied `-ObsRoot` takes the version-check path, so
compare those payload bytes against the official mapping for release use.

The FFmpeg shared DLL names are the expected 9.x ABI filenames. Acquisition
copies every DLL in the selected archive's `bin` directory, so the candidate
needs its own archive-member inventory. The packaging path excludes
`ffplay.exe`.

| Runtime binary | Input and originating component | Licence evidence |
| --- | --- | --- |
| `libmpv-2.dll` | mpv at `bcde6b93cca4d128d84e1a60d1a6db2cd81c889e`, embedded FFmpeg at `cd4e96eb314630788b7ff2f9820c395788c023e2` | GPLv3-enabled build. Component terms and complete DLL linkage review remain open. See [libmpv evidence](#libmpv). |
| `ffmpeg/ffmpeg.exe` | FFmpeg shared for Portable/Setup, FFmpeg static for Store | LGPL-3.0-or-later for the recorded shared build. Verify the static build separately. |
| `ffmpeg/ffprobe.exe` | FFmpeg shared for Portable/Setup, FFmpeg static for Store | Same as `ffmpeg.exe`. |
| `ffmpeg/avcodec-63.dll` | FFmpeg shared, libavcodec | LGPL-3.0-or-later plus linked-component terms |
| `ffmpeg/avdevice-63.dll` | FFmpeg shared, libavdevice | LGPL-3.0-or-later plus linked-component terms |
| `ffmpeg/avfilter-12.dll` | FFmpeg shared, libavfilter | LGPL-3.0-or-later plus linked-component terms |
| `ffmpeg/avformat-63.dll` | FFmpeg shared, libavformat | LGPL-3.0-or-later plus linked-component terms |
| `ffmpeg/avutil-61.dll` | FFmpeg shared, libavutil | LGPL-3.0-or-later plus linked-component terms |
| `ffmpeg/swresample-7.dll` | FFmpeg shared, libswresample | LGPL-3.0-or-later plus linked-component terms |
| `ffmpeg/swscale-10.dll` | FFmpeg shared, libswscale | LGPL-3.0-or-later plus linked-component terms |
| `vcruntime140.dll` | Visual C++ CRT, MSVC runtime | Microsoft Distributable Code terms for the selected VS installation |
| `vcruntime140_1.dll` | Visual C++ CRT, additional MSVC runtime routines | Microsoft Distributable Code terms for the selected VS installation |
| `msvcp140.dll` | Visual C++ CRT, C++ standard library | Microsoft Distributable Code terms for the selected VS installation |
| `obs.dll` | OBS runtime, `libobs` | OBS project GPL-2.0-or-later plus bundled-component terms |
| `libobs-d3d11.dll` | OBS runtime, `libobs-d3d11` | OBS project GPL-2.0-or-later |
| `libobs-winrt.dll` | OBS runtime, `libobs-winrt` | OBS project GPL-2.0-or-later |
| `avcodec-62.dll` | OBS runtime, obs-deps FFmpeg 8.1.2 libavcodec | GPL-3.0-or-later build plus linked-component terms |
| `avdevice-62.dll` | OBS runtime, obs-deps FFmpeg 8.1.2 libavdevice | GPL-3.0-or-later build plus linked-component terms |
| `avfilter-11.dll` | OBS runtime, obs-deps FFmpeg 8.1.2 libavfilter | GPL-3.0-or-later build plus linked-component terms |
| `avformat-62.dll` | OBS runtime, obs-deps FFmpeg 8.1.2 libavformat | GPL-3.0-or-later build plus linked-component terms |
| `avutil-60.dll` | OBS runtime, obs-deps FFmpeg 8.1.2 libavutil | GPL-3.0-or-later build plus linked-component terms |
| `swresample-6.dll` | OBS runtime, obs-deps FFmpeg 8.1.2 libswresample | GPL-3.0-or-later build plus linked-component terms |
| `swscale-9.dll` | OBS runtime, obs-deps FFmpeg 8.1.2 libswscale | GPL-3.0-or-later build plus linked-component terms |
| `libcurl.dll` | OBS runtime, obs-deps curl 8.12.1 | curl copyright and permission notice |
| `librist.dll` | OBS runtime, obs-deps librist 0.2.7 | BSD terms in librist `COPYING`, plus nested notices |
| `libx264-164.dll` | OBS runtime, obs-deps x264 r3106 | x264 GPL notice, GPLv2 text in the tracked set |
| `srt.dll` | OBS runtime, obs-deps SRT 1.5.2 | MPL-2.0 |
| `w32-pthreads.dll` | OBS runtime, OBS source `deps/w32-pthreads` | LGPL, with LGPL 2.1 text in the tracked set |
| `zlib.dll` | OBS runtime, obs-deps zlib 1.3.1 | zlib licence |
| `obs-amf-test.exe` | OBS runtime, AMF encoder probe | OBS project GPL-2.0-or-later plus SDK notice where applicable |
| `obs-ffmpeg-mux.exe` | OBS runtime, FFmpeg mux helper | OBS project GPL-2.0-or-later, linked obs-deps FFmpeg terms apply |
| `obs-nvenc-test.exe` | OBS runtime, NVENC encoder probe | OBS project GPL-2.0-or-later plus dependency terms |
| `obs-qsv-test.exe` | OBS runtime, QSV encoder probe | OBS project GPL-2.0-or-later plus dependency terms |
| `obs-plugins/64bit/image-source.dll` | OBS runtime, `plugins/image-source` | OBS project GPL-2.0-or-later |
| `obs-plugins/64bit/obs-filters.dll` | OBS runtime, `plugins/obs-filters` | OBS project GPL-2.0-or-later plus dependency terms |
| `obs-plugins/64bit/obs-ffmpeg.dll` | OBS runtime, `plugins/obs-ffmpeg` | OBS project GPL-2.0-or-later, linked obs-deps FFmpeg terms apply |
| `obs-plugins/64bit/obs-nvenc.dll` | OBS runtime, `plugins/obs-nvenc` | OBS project GPL-2.0-or-later plus dependency terms |
| `obs-plugins/64bit/obs-qsv11.dll` | OBS runtime, `plugins/obs-qsv11` | OBS project GPL-2.0-or-later plus dependency terms |
| `obs-plugins/64bit/obs-x264.dll` | OBS runtime, `plugins/obs-x264` | OBS project GPL-2.0-or-later, linked x264 terms apply |
| `obs-plugins/64bit/win-capture.dll` | OBS runtime, `plugins/win-capture` | OBS project GPL-2.0-or-later plus dependency terms |
| `obs-plugins/64bit/win-wasapi.dll` | OBS runtime, `plugins/win-wasapi` | OBS project GPL-2.0-or-later |
| `data/obs-plugins/win-capture/get-graphics-offsets32.exe` | OBS runtime, Win Capture x86 offsets helper | OBS project GPL-2.0-or-later |
| `data/obs-plugins/win-capture/get-graphics-offsets64.exe` | OBS runtime, Win Capture x64 offsets helper | OBS project GPL-2.0-or-later |
| `data/obs-plugins/win-capture/graphics-hook32.dll` | OBS runtime, Win Capture x86 hook | OBS project GPL-2.0-or-later plus dependency terms |
| `data/obs-plugins/win-capture/graphics-hook64.dll` | OBS runtime, Win Capture x64 hook | OBS project GPL-2.0-or-later plus dependency terms |
| `data/obs-plugins/win-capture/inject-helper32.exe` | OBS runtime, Win Capture x86 helper | OBS project GPL-2.0-or-later plus dependency terms |
| `data/obs-plugins/win-capture/inject-helper64.exe` | OBS runtime, Win Capture x64 helper | OBS project GPL-2.0-or-later plus dependency terms |
| `obs-plugins/64bit/shadowless-process-audio.dll` | Shadowless source build using the pinned OBS SDK, adapted from OBS 32.2.2 WASAPI | GPL-2.0-or-later in the [module source header](../../../native/ProcessAudio/ShadowlessProcessAudio.cpp) |

## Evidence and release checks

### libmpv

Builder commit `bda10a2816ce9908d419b3f4b564227330457e76` uses
`-Dlibmpv=true` and `--prefer-static` for mpv, and `--enable-gpl`,
`--enable-version3`, `--enable-libx264` and `--enable-libx265` for embedded
FFmpeg. The DLL identifies both source revisions. The recovered source
manifest lists 88 candidates and the same workflow's player PDB corroborates
compiled inputs. A matching DLL PDB was unavailable. Before shipping, match
the staged DLL to the pinned archive and review its linked-component terms
and corresponding source bundle. [mpv recipe](https://raw.githubusercontent.com/shinchiro/mpv-winbuild-cmake/bda10a2816ce9908d419b3f4b564227330457e76/packages/mpv.cmake),
[embedded FFmpeg recipe](https://raw.githubusercontent.com/shinchiro/mpv-winbuild-cmake/bda10a2816ce9908d419b3f4b564227330457e76/packages/ffmpeg.cmake),
[recovered source and notice evidence](../../../licenses/third-party/mpv/README.md).

### Standalone FFmpeg

Both archives pin source `79619c55e3882426a7e511c5e41186c4ba3b2e12` and
builder commit `451e14d68f79cb7aa7916ff7f50961fc306ffb1f`. The recorded
shared configuration enables `--enable-version3` and `--enable-shared`
and omits `--enable-gpl` and `--enable-nonfree`. The shared build embeds
third-party libraries, including fontconfig, HarfBuzz, libvmaf and rav1e.
The [9.1 component source references and open obligations](../../../licenses/third-party/ffmpeg/README.md#ffmpeg-91-windows-candidate)
accompany the [updated FFmpeg notice](../../../THIRD_PARTY_NOTICES.md#ffmpeg).
Verify the archive-member inventory and the exact 9.1 linked inputs,
including transitive sources, patches and build scripts. Collect their
notices and arrange delivery of matching corresponding source. For a Store
build, capture the static executables' configuration and review LGPL
compliance for that linkage and delivery.
[Recorded shared configuration](../../../tools/deps/ffmpeg-n9.1-12-g79619c55e3-shared.configuration.txt),
[9.0.2 provenance](../../../licenses/third-party/ffmpeg/BUILD_PROVENANCE.json),
[FFmpeg licensing guidance](https://ffmpeg.org/legal.html).

### OBS runtime and plugins

OBS Studio source is pinned at tag `32.2.2`. The dependency mapping ties
the archive to obs-deps `2026-07-15` (commit
`8683107a02300923abe4f293920f4b5edc8cb624`). Its FFmpeg 8.1.2 comes from
`38b88335f99e76ed89ff3c93f877fdefce736c13` and is built with
`--enable-gpl --enable-version3 --enable-libx264 --enable-shared`.
Retain the mapped dependency sources, patches and notices with the OBS
corresponding source. Verify the candidate payload against the mapping and
complete ADR 0008's per-file review of OBS-derived code before release.
[OBS source](https://github.com/obsproject/obs-studio/tree/32.2.2),
[obs-deps FFmpeg recipe](https://github.com/obsproject/obs-deps/blob/2026-07-15/deps.ffmpeg/99-ffmpeg.ps1#L641-L712),
[OBS evidence and notices](../../../licenses/third-party/obs/README.md).

### App-local CRT and package delivery

For the actual Portable/Setup build, record the Visual Studio edition and
version, chosen CRT directory, each DLL's file version and SHA-256, and the
applicable `redist.txt` or REDIST list and license terms. Confirm all three
files and the proposed app-local distribution under that grant.
[Microsoft app-local DLL guidance](https://learn.microsoft.com/en-us/cpp/windows/determining-which-dlls-to-redistribute),
[Microsoft redistribution terms guidance](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files).

Bind the final package manifest to the exact binary and source hashes.
Include the applicable licence texts and notices with the package, and arrange
delivery of matching corresponding source under each component's terms before
hosting the package or dependency archives. The open items above keep the
distribution gate pending.
