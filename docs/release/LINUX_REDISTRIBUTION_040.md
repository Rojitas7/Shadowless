# Linux 0.4 redistribution inventory

**Technical inventory, not legal advice. Owner/legal review required before any public
binary release.** Generated data: `licenses/linux/0.4/` (`INVENTORY.tsv`, `CRATES.md`,
one folder per component), produced by `tools/release/linux/gen_notices.py` from the
RC9 AppImage (`6fec74b`) extraction. Package versions are those installed on the
generating host (the build host may have moved since RC9: e.g. host libmpv/FFmpeg are
0.42.0 / 9.1 while `DEPENDENCY_AUDIT.md` still names 0.41.0 / 9.0.2). Regenerate on the
host that builds the release AppImage and compare with `BUNDLE_MANIFEST.txt`.

## Overall position

* Shadowless: GPL-2.0-or-later (Captail grant). The bundle also contains GPL-3.0-only
  FFmpeg libraries, GPL-3.0-or-later libs (gnutls, libcdio, libgomp runtime) and Slint
  (GPL-3.0-only option chosen among GPL / commercial / royalty-free). The combined work
  must therefore be distributed under **GPL-3.0** terms (allowed by "or later").
* 178 bundled libraries in 136 Arch packages, 414 third-party Rust crates (+10
  first-party), the GSR engine, the type2 runtime. All 178 libraries resolved to a package
  (libpulsecommon is found in `/usr/lib/pulseaudio/`).
* 51 packages ship no file under `/usr/share/licenses/<pkg>/` (Arch relies on the common
  `licenses` package). For them the generator copied the SPDX texts (`NOTICE-FALLBACK.txt`
  in the folder, column `notice` = `spdx-fallback`). These folders therefore **lack the
  component's own copyright statements**; 5 (libasyncns, libidn2, libiec61883, opencore-amr,
  v4l-utils) use approximated legacy Arch ids (`LGPL`, `GPL2 LGPL3`, `Apache`).
  Component copyright lines must come from the upstream sources (see "Missing").
* 15 crates have no licence file in their packaged source (SPDX expression only): drm-fourcc,
  gl_generator, khronos_api, libseat, libseat-sys, lyon_algorithms, lyon_extra, lyon_geom,
  lyon_path, profiling, rspolib, skia-bindings, skia-safe, spirv, taffy. Fetch their
  upstream licence files.

## Obligations per component class

| Component | Licence (declared) | Obligation | Status |
| --- | --- | --- | --- |
| Shadowless (Rust binaries, scripts, AppRun) | GPL-2.0-or-later | GPL: licence text + corresponding source offer, modifications notices; Captail attribution | Source of the exact commit must be offered; not yet packaged |
| FFmpeg libs (avcodec, avformat, avfilter, avdevice, avutil, swscale, swresample) | GPL-3.0-only (Arch build, GPL + version3) | GPL-3.0 text + corresponding source and build configuration (Arch PKGBUILD + patches), written offer | Missing |
| libmpv | GPL-2.0-or-later AND LGPL-2.1-or-later | GPL source offer (the Arch build is GPL) | Missing |
| x264 (GPL-2.0-or-later per upstream header; Arch field says -only), x265 (GPL-2.0-or-later), xvidcore (GPL-2.0-or-later per upstream header), vid.stab, rubberband, libdvdnav/libdvdread, libcdio(-paranoia) (GPL-3.0-or-later), fftw (GPL-2.0-or-later) | GPL | Source offer for each | Missing |
| gnutls (GPL-3.0-or-later AND LGPL-2.1-or-later), libunistring, libtasn1, libidn2, libgomp, util-linux-libs | GPL / LGPL mix | Notice + source offer; LGPL parts relinkable (shared objects, replaceable) | Missing source |
| LGPL libraries (for example libplacebo, libbluray, libpulse, libsndfile; filter INVENTORY.tsv by licence) | LGPL-2.1/3.0 | Notice, licence text, source offer, allow replacement/relink: they are dynamically loaded `.so` files in the AppImage, so replacement is possible by unpacking/repacking; state this in the offer | Missing source, offer text |
| GSR engine (`gpu-screen-recorder`) | GPL-3.0-only, separate process | GPL-3.0 corresponding source: `gsr-source.tar.gz` (pinned 6.2.1 + patches) is inside the AppImage with `build.sh`; upstream licences extracted to `gpu-screen-recorder/source-licenses/` | Source is shipped; verify tarball reproduces the binary; add source offer text |
| Permissive libs (MIT, BSD, ISC, Zlib, Apache-2.0, X11, MPL-2.0 ...) | permissive | Notice (copyright + licence text) in the bundle; MPL-2.0: source availability of the MPL files | Copyright lines missing for fallback packages |
| Rust crates (statically linked) | mostly MIT/Apache-2.0; Slint GPL-3.0; a few MPL-2.0 / Unicode / Zlib | Notices in `CRATES.md`; MPL-2.0 crates: offer source of those files (crates.io sources); Slint: GPL-3.0 source of the whole combined work | Notices generated; 15 crates need upstream texts |
| AppImage type2 runtime (+fuse, squashfuse, musl, zlib, zstd, mimalloc) | MIT, LGPL-2.1 (libfuse), BSD, Zlib | Notices + (libfuse LGPL) source and replaceability | Source tarballs are in the repo's 0.3 tree (`third-party/linux/appimage-runtime/upstream`); the shipped runtime hash is recorded in `appimage-type2-runtime/COMPONENT.txt` |
| game catalog (MIT) | MIT | Notice in `THIRD_PARTY_NOTICES.md` | Present |
| Host tools ffmpeg, ffprobe, hyprctl, pactl | not bundled (wrappers call host binaries) | none for the bundle | none |

## Incompatibility and risk findings

1. **x264 / xvidcore licence field (resolved, 2026-12-12).** Arch declares both as GPL-2.0-only, but the
   installed upstream headers grant "version 2 of the License, or (at your option) any later version"
   (`/usr/include/x264.h`, `/usr/include/xvid.h`), so both are GPL-2.0-or-later and combine with the GPL-3.0-only
   FFmpeg build. Record the upstream grant, not the Arch field, in the notices. `zstd` is offered under BSD or
   GPL-2.0-only: use the BSD option.
2. **Slint**: only the GPL-3.0 route is usable for a GPL app; the royalty-free licence has
   its own attribution terms. Ship the GPL-3.0 text and source; do not claim a permissive
   status for the combined binary. Slint's bundled texts include `CC-BY-ND-4.0` for
   assets (slint-compiler); check no such asset is embedded.
3. **Unspecific legacy licence ids** (`LGPL`, `GPL`, `custom`, `Apache`) in 12 Arch
   packages: the exact version must be confirmed in upstream sources (xz is public
   domain / custom; lame is LGPL).
4. **mbedtls3** is `Apache-2.0 OR GPL-2.0-or-later`: choose Apache-2.0 or GPL-3 route;
   record the choice. **dbus** `AFL-2.1 OR GPL-2.0-or-later`: record the choice.
5. **Patent/codec notes** (x264, x265, AAC-class encoders, libopencore): non-copyright
   matter, outside this inventory.
6. **Version drift**: package versions in `INVENTORY.tsv` come from the generating host;
   bytes of bundled libraries differ from host files (linuxdeploy patches RPATH), so
   equality cannot be proven. Regenerate on the build host.

## Missing for a public release

* A **written source offer** (valid >= 3 years, or for as long as the binary is
  distributed) naming each GPL/LGPL component, or a source archive attached to the same
  release. Needed: Arch source packages (PKGBUILD, sources, patches, BUILDINFO) for every
  GPL/LGPL package in `INVENTORY.tsv`, notably ffmpeg, mpv, libplacebo, x264, x265,
  xvidcore, gnutls, libcdio, libdvdnav, libdvdread, rubberband, vid.stab, fftw,
  libunistring, libgomp/gcc, util-linux, libbluray.
* Exact **libmpv build**: Arch `mpv` 0.42 with its dependency closure (see
  `licenses/linux/0.4/mpv/COMPONENT.txt`) and FFmpeg 9.1-2.1 configure flags.
* Exact **corresponding source of Shadowless** at the release commit, `Cargo.lock`
  and vendored crate sources (`cargo vendor`) for the Rust closure.
* GSR: ship/offer `gsr-source.tar.gz` and verify it rebuilds the shipped binary
  (patched tree hash recorded in release notes).
* Upstream copyright texts for the 51 fallback packages and 15 crates listed above.
* Owner/legal sign-off of the combined GPL-3.0 position and of the findings above.
