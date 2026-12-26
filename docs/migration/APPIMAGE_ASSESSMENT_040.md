# Production AppImage assessment (0.4.0, 2026-12-11)

Subject: `Shadowless-0.4.0-linux-x86_64.AppImage` built by `linux/packaging/build_appimage.py` from `duo/b1pkg-claude`
c377658 + 8702138 binaries (label `v0.4.0 · 8702138`), on the build host (Arch/CachyOS, glibc recorded in
`BUNDLE_MANIFEST.txt`). Synthetic evidence only: extraction, `readelf`/`ldd`/`file`, bubblewrap, agent-gui.
Not a release; not RC9.

## Sizes

| | bytes | MB |
|---|---:|---:|
| AppImage (squashfs, compressed) | 116,976,120 | 111.6 |
| Unpacked tree | ~327,400,000 | 312 |
| `usr/lib` (178 libraries) | | 226.5 |
| `usr/bin` (Core 6.9, app 34.7, overlay 9.4, stripped) | | 51.6 |
| `usr/share/doc` (licences 31.1, engine source+patches 1.0) | | 32.7 |
| `usr/engine/gpu-screen-recorder` | | 0.7 |

Largest components: shadowless-app 34.7, libicudata 31.6, libavcodec 21.8, libx265 20.1, overlay 9.4, libaom 8.3,
`ffmpeg/rust/CRATE_NOTICES.txt` 8.0, libSvtAv1Enc 7.3, libavfilter 7.2, Core 6.9, libcrypto 6.7, libjxl 5.5 MB.

## Where the library weight comes from

Almost all of `usr/lib` is the closure of **libmpv** (playback) and **the system FFmpeg** (shared by the engine and
libmpv), because linuxdeploy copies the Arch builds with every optional feature they were linked with:

| library | pulled by | needed for Shadowless? |
|---|---|---|
| libicudata/libicuuc (34 MB) | libxml2 ← libavformat/libbluray | transitively, by the Arch FFmpeg/mpv builds |
| libx265, libaom, libSvtAv1Enc, librav1e, libvpx, libjxl, librsvg | libavcodec | not by the 0.4 feature set (H.264/HEVC/AV1 go through NVENC/VAAPI; x264 for CPU), but they are hard `NEEDED` entries of the shipped libavcodec |
| libcrypto/libssl, libgnutls, libleancrypto, libssh, libsrt, libzmq | curl/libavformat network protocols | no |
| libglycin, gdk-pixbuf, glib | librsvg | no |
| libglslang, libshaderc, libSPIRV-Tools, libplacebo, libvulkan | libmpv's gpu-next renderer | yes (playback path) |
| libSDL2, libjack, openal, libcdio, libdvd*, libbluray, luajit, mujs | libmpv optional features | no, but hard `NEEDED` entries |

**Conclusion.** Nothing can be removed safely from this closure: every library is a hard `NEEDED` entry of a library we
do need. Shrinking it means shipping our own minimal FFmpeg + libmpv build (estimated 100–150 MB unpacked saved). That
is a build-system project with codec-coverage and playback regression risk: **0.4.1 or later, not 0.4.0.**
Do not delete libraries from the bundle to save space.

## Findings

| # | finding | severity | action |
|---|---|---|---|
| A1 | **libmpv linked `/usr/lib/libmujs.so` by absolute path** (Arch's mpv build); linuxdeploy kept it and did not bundle mujs. Any host without the `mpv` package could not start the app: `error while loading shared libraries: /usr/lib/libmujs.so` (reproduced with bwrap hiding the file). **0.3.3 ships the same defect** (checked its AppImage). | release blocker for "bundled libmpv" (users without mpv) | **Fixed** c377658 + follow-up: the packager bundles libraries referenced by absolute path and rewrites the entry to the bare name with the patchelf of the pinned linuxdeploy. Regression test `test_absolute_library_references_are_bundled_and_refer_by_name`; `rc-verify` package check rejects any absolute `NEEDED`; verified the app loads with the host file hidden; cold launch and quit pass. mujs is ISC: add its notice with gap 10. |
| A2 | **Licence tree is the 0.3 tree** (31 MB): still contains Qt 6, layer-shell-qt, OBS and Windows notices, an 8 MB Rust `CRATE_NOTICES.txt` under `ffmpeg/rust/`, and duplicated GPL/LGPL texts; it lacks notices for some 0.4 closure members (mujs, libplacebo …) and for the 0.4 Rust crates. | public-distribution blocker (gap 10, already open) | Regenerate from the actual 0.4 closure (the `BUNDLE_MANIFEST.txt` file list is the input) before any public build; owner/legal review. Not changed here. |
| A3 | `usr/engine/gpu-screen-recorder` and `shadowless-input-setup` are **not stripped** (symbol table only, no DWARF; 0.7 + 0.1 MB). Rust binaries are stripped with symbols in `<output>.symbols`. | cosmetic | Optional 0.4.1: strip both into the same `.symbols` directory. Keeping engine symbols also helps GPL source correspondence checks; no size reason to act now. |
| A4 | No duplicate libraries; duplicate files are only identical licence texts (GPL-3.0/LGPL-2.1 copies) and the icon at two paths (AppImage root + hicolor), both intended. | none | Deduplicate licence texts when regenerating (A2). |
| A5 | No Qt, no `gsr-kms-server`, no `.debug` files, no KMS capability files. | ok | Enforced by `rc-verify`. |

## Bundled versus host libraries (compatibility)

Host (excluded by linuxdeploy's excludelist, correct): glibc, libstdc++/libgcc_s, libGL/libEGL, libdrm, libwayland-client,
libX11, libfontconfig/libfreetype, libasound, libpipewire-0.3, libcap. Bundled and worth watching:

- **libva / libva-drm / libva-wayland** bundled, host VA drivers loaded from the host. A newer host driver against the
  bundled libva ABI is normally fine (libva keeps backward compatibility); an older host driver may refuse a newer
  libva. Same trade-off 0.3 shipped. Hardware encode uses NVENC on the reference GPU; VAAPI on AMD/Intel is not
  validated (COMPATIBILITY.md) — keep as is for parity.
- **libvulkan** (loader) bundled; ICDs come from the host. Standard and safe.
- **libpulse, libdbus, glib, libxkbcommon** bundled; their wire protocols are stable.
- **libpipewire is the host's** (correct: the client library must match the running daemon's modules).
- **libstdc++ is the host's** while the bundled C++ libraries (glslang, libplacebo, x265 …) were built with Arch's GCC:
  they need a host libstdc++ at least as new. Fine on the supported Arch/CachyOS; this is the main reason other
  distributions stay unsupported (COMPATIBILITY.md stages 1–3).
- **Engine**: no RUNPATH; it finds the bundled FFmpeg only through `LD_LIBRARY_PATH` set by `AppRun`. Core and the app
  use `$ORIGIN/../lib`. `AppRun` restores the host `LD_LIBRARY_PATH` for host tools (`SHADOWLESS_HOST_LD_LIBRARY_PATH`).
  Correct as long as the engine is always started by Core from `AppRun`'s environment (it is).

## Verification

`tools/dev/rc-verify/rc-verify.sh <AppImage> <new dir>` (package, lifecycle, migration; `--capture` adds e2e-capture
scenarios 1,2,3,6 on the AppImage's own binaries). Results for this build: see `docs/migration/RC9_READINESS.md` §7.
