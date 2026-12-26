# Windows 0.4.0: who needs the Microsoft Visual C++ runtime

This inventory describes the earlier app-local candidate. The 0.4.0 release
uses an external runtime with a 14.51 minimum, as measured from the PE linker
headers. See [Windows packaging](WINDOWS_PACKAGING_040.md#microsoft-visual-c-prerequisite).

Input: the run 13 Portable zip (`654670f`, sha256 3beb21ec…), 249 PE files. Imports were read statically with
`llvm-readobj --coff-imports` (normal and delay imports). Raw data and the script are in
`~/.local/share/dev-artifacts/shadowless/source-040/prefetch/windows-vcredist/pe-imports-portable-654670f.*`.
This is an import-table inventory only. Runtime `LoadLibrary` use is noted only where the layout shows it (OBS plugins, P/Invoke).

| Origin | Files | vcruntime140 | vcruntime140_1 | msvcp140 |
|---|---|---|---|---|
| Rust/MSVC (root) | Shadowless.exe, shadowless-app.exe, shadowless-core-proto.exe, overlay-win.exe | yes | no | no |
| OBS core (engine) | obs.dll, w32-pthreads.dll, obs-ffmpeg-mux.exe | yes | no | no |
| OBS core (engine) | libobs-d3d11.dll, libobs-winrt.dll | yes | yes | yes |
| OBS plugins (engine, loaded by libobs) | image-source, obs-filters, obs-nvenc, obs-x264, win-capture | yes | no | no |
| OBS plugins | obs-ffmpeg, obs-qsv11, win-wasapi | yes | yes | yes |
| OBS encoder probes | obs-amf-test.exe, obs-nvenc-test.exe, obs-qsv-test.exe | yes | yes | yes |
| OBS deps (engine) | libcurl, librist, zlib | yes | no | no |
| OBS deps (engine) | srt.dll (C++) | yes | yes | yes |
| FFmpeg 62, OBS build (engine) | avcodec, avdevice, avformat, avutil, swresample, swscale | yes | no | no |
| FFmpeg 62, OBS build (engine) | avfilter-11.dll | yes | yes | yes |
| Shadowless native (engine) | ShadowlessObsBridge.dll (P/Invoked by EngineHost) | yes | no | no |
| Shadowless native (engine) | shadowless-process-audio.dll (OBS plugin) | yes | yes | yes |
| FFmpeg 63 (root, MinGW/UCRT) | ffmpeg.exe, ffprobe.exe, av*-63, sw*-10/7 | no | no | no |
| libmpv (root, MinGW/UCRT) | libmpv-2.dll | no | no | no |
| EngineHost + .NET 10 runtime | EngineHost.exe, coreclr, clrjit, hostfxr, hostpolicy, msquic, System.IO.Compression.Native, managed assemblies | no (UCRT only) | no | no |
| OBS capture hooks | graphics-hook32/64, inject-helper32/64, get-graphics-offsets32/64 | no (static CRT) | no | no |

Notes:
- The root `obs.dll` is byte-identical to `engine/obs.dll` and is never loaded: its FFmpeg-62 imports exist only in `engine/`.
  It is kept only because the 0.3 Portable updater checks for it (Build-Release04.ps1:126).
- At the root, nothing imports `msvcp140.dll` or `vcruntime140_1.dll` (only `msvcp140.dll` itself imports `vcruntime140_1.dll`).
  The root needs only `vcruntime140.dll`, for the four Rust executables.
- UCRT (`api-ms-win-crt-*`, `ucrtbase.dll`) is an operating-system component on Windows 10 and later. It is not app-local here.
- No 32-bit file imports the VC runtime, so the x86 runtime is not needed.

## Can the dependency be removed?
- Rust: `-C target-feature=+crt-static` would remove the root `vcruntime140.dll` import. The app uses the femtovg and software
  renderers (no prebuilt Skia, which uses `/MD`). It is untested, and it changes all four executables.
- OBS, its FFmpeg build, srt and our two engine DLLs: prebuilt or built with the dynamic CRT (`/MD`) and share CRT state across
  DLLs. Upstream OBS does not support a static CRT. The engine therefore needs all three DLLs.
  A static CRT for the engine would mean rebuilding obs-deps, OBS and FFmpeg. That is not safe for 0.4.0.
- The 0.4.0 launcher uses the static CRT to display a prerequisite message.
  The remaining consumers use Microsoft's system-installed VC++ Redistributable.
