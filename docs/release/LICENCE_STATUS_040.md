# Licence status for 0.4.0 redistribution (Linux and Windows)

Date: 2026-12-12. Branch `duo/lic-claude`. Technical record, **not legal advice**. Generated or collected notice files
**alone do not satisfy** GPL, LGPL, MPL or attribution duties: they need the corresponding source (or a valid written
offer), complete per-file copyright headers (which live in the sources), a decision on the combined licence, and legal
sign-off. Nothing here clears a public release.

Inspected: Linux AppImage `Shadowless-0.4.0-linux-x86_64.AppImage` (preview ee8e6c6, sha256
`0f79789129b41c2d4138b5f51bfdebd2c8ebeece077bbf8b923b059b5c996940`, extracted with `--appimage-extract` only), the
Linux 0.4 notice tree in this branch, and (read-only) the Windows definition in the `rel040` worktree (`tools/release/windows/`
is not on this branch's base). No Windows package exists yet.

## LINUX

### VERIFIED

| Item | Evidence |
| --- | --- |
| Every non-licence file of the final AppImage is in `INVENTORY.tsv` | 616 files in the image, the only files not in the inventory are the shipped `usr/share/doc/shadowless/licenses/**` tree itself; 0 unmapped |
| Installed package versions equal the inventory versions | `pacman -Q` vs `INVENTORY.tsv`: no drift (host `gpu-screen-recorder` is a different, unshipped package) |
| The 51 fallback components now carry the upstream licence files of the shipped version | `licenses/linux/0.4/<pkg>/upstream/`; source URL, tag/commit or tarball sha256 in each `COMPONENT.txt`; 0 `NOTICE-FALLBACK.txt` left, 0 `spdx-fallback` rows in `INVENTORY.tsv` (69 rows now `upstream-source`) |
| Declared (pacman) vs actual upstream licence | table in the appendix: 42 match, 8 differ in version qualifier or option set, 1 differs in scope (lz4) |
| Crate licence files | 13 of the 15 crates now have the real upstream text under `licenses/linux/0.4/crates/<crate>-<ver>/` taken from the vcs commit recorded in each published crate (`.cargo_vcs_info.json`) |
| GSR engine source reproduces | upstream tag 6.2.1 (`663efa8d52ec9c4914d521be82f67769a456fdc7`) + the 29 shipped patches via the shipped `build.sh` gives tree `6addaec99ce32443c85fe3f4c58cecebb5d323aa`; extracted tree is byte-identical to the shipped `gsr-source.tar.gz` (sha256 `db111e53...e16a`, matches `SOURCE.txt`); the shipped patch set equals `engines/gsr/patches/` |
| Engine is a separate process, linked only to system libs | `readelf -d usr/engine/gpu-screen-recorder`: libav*, libpulse, libpipewire, X11, wayland, libc etc. (all from the inventoried bundle) |
| x264 / xvidcore grant "or later" in source headers | `LINUX_REDISTRIBUTION_040.md` finding 1; xvidcore LICENSE and x264 COPYING are the GPL-2 text |
| Host FFmpeg build flags (same package as shipped) | `--enable-gpl --enable-version3 --enable-libx264 --enable-libx265 --enable-libxvid ...` so the shipped FFmpeg is a GPL-3 combination |

Declared-vs-actual differences that must be reflected in the release notes (not in Arch metadata): ffmpeg (GPL v2+ upgraded to v3 by
`--enable-version3`, not "-only"), lame (LGPL-2.0-or-later headers), libbluray (LGPL-2.1-or-later headers), libraw1394
(LGPL-2.1-or-later headers), x264 and xvidcore (GPL-2.0-or-later headers), mbedtls3 (Apache-2.0 OR GPL-2.0-or-later), uchardet
(MPL-1.1 OR GPL-2.0-or-later OR LGPL-2.1-or-later), lz4 (liblz4 is BSD-2-Clause, not GPL).

### UNRESOLVED

| Open item | Next step |
| --- | --- |
| **Corresponding source does not exist as a deliverable.** Only the GSR tarball ships. 54 GPL/LGPL-bearing components (list in `tools/release/linux/SOURCE_BUNDLE.md`) have no source or written offer | Implement the script outlined in `SOURCE_BUNDLE.md`; produce the bundle and a written offer text; publish alongside the AppImage |
| **Shipped libraries are CachyOS x86-64-v3 rebuilds**, and for ffmpeg, mpv and x264 the `.BUILDINFO` `pkgbuild_sha256sum` differs from the Arch PKGBUILD at the matching tag | Locate the CachyOS recipe for every package, or rebuild the closure from Arch PKGBUILDs in a clean chroot ("Option B" in `SOURCE_BUNDLE.md`). Also check the AVX2-class CPU requirement of v3 binaries |
| Per-file copyright headers of the 51 packages are not in the notice tree (upstream top-level files only; many projects say "see each source file") | They travel with the corresponding source; do not describe `licenses/` as the full notice |
| Crates `libseat` 0.2.4 and `libseat-sys` 0.2.0: no licence file in the crate or in the repository (`PolyMeilex/libseat-rs`, HEAD 1d2a9cc4), only `license = "MIT"` in Cargo.toml | Ask upstream to add LICENSE/copyright holder; until then record "MIT per Cargo.toml, no text available" and let legal decide |
| Crate `drm-fourcc` 2.2.0: upstream HEAD (1ad1a97) has a LICENSE (MIT permission text) but without a copyright holder line, and it is absent at the published commit | Keep the text with a note; ask upstream for the holder; do not invent one |
| Crates `skia-bindings`/`skia-safe` 0.157.0 are in the metadata closure but no Skia C++ symbols are in `shadowless-app` | Confirm with `cargo tree -e normal` for the production features; if linked, Skia and its third_party licences are missing from the notices |
| `khronos_api` bundles Khronos registry XML under `api*/` with their own terms | Check the registry headers before shipping if it is linked at runtime (it is a build-time generator crate in normal use) |
| libasyncns: texts taken from the 0.8 release tarball because the Arch source (commit 68cd5af) host has a broken TLS certificate | Re-check against the commit when reachable (licence expected unchanged) |
| Notices are not regenerated: `gen_notices.py` would restore the fallbacks and drop `crates/`; the 0.3 `appimage-runtime` source tarballs are not verified against runtime hash `617aa773...` | Teach the generator the new layout (follow-up) or regenerate then re-apply this commit; verify runtime sources |
| libgomp (GCC), xz, zstd: Arch tag lookup failed; GPL parts of xz/zstd are not shipped but not proven | Fetch the recipes by commit/tag and record the choice (BSD for zstd, 0BSD/public domain for liblzma) |
| `docs/DEPENDENCY_AUDIT.md` is stale (FFmpeg 9.0.2, libmpv 0.41.0, "GSR external 6.1.5, not bundled") | Update to the 0.4.0 facts above |
| The shipped engine binary has not been shown to be built from the shipped source | Rebuild with `build.sh` in a clean environment, compare, and write the tree hash into `BUILD.txt` |

### NEEDS PROFESSIONAL LEGAL REVIEW

1. Is a single AppImage containing GPL-3.0-only (ffmpeg, libgomp runtime, GSR as a separate process), GPL-3.0-or-later (gnutls tools,
   libcdio), GPL-2.0-or-later (Shadowless itself, x264, x265, xvidcore, vid.stab, rubberband, fftw, mpv), Slint (GPL-3.0 option),
   LGPL and MPL parts distributable as a whole under GPL-3.0, and does the "or later" chain hold for every GPL-2.0-only item
   (Arch lists some as -only; the inventory asserts headers say or-later)?
2. FFmpeg: the shipped build is `--enable-gpl --enable-version3` with x264/x265/xvid and other GPL libraries. Is a GPL build the right
   choice versus an LGPL build without GPL encoders, given the product goals and the GSR engine's needs?
3. x264 and x265 (GPL) inside the AppImage: any additional obligation from linking through FFmpeg and libmpv, and from the x265's separate
   commercial-licence offer.
4. Is a written offer plus a source archive hosted by us sufficient, for how long, for which exact binaries, and is shipping v3 rebuilds
   from a third-party distribution acceptable when their recipe differs from the upstream distribution's?
5. LGPL replaceability: is "unpack the squashfs, replace the .so, repack" enough for libs inside an AppImage, including the type2 runtime's libfuse?
6. Patents and codecs: AAC/H.264/HEVC/MP3/AMR encoders and decoders (lame, opencore-amr, x264, x265, FFmpeg native encoders) and the
   opencore-amr and mpg123 patent notices. Not a copyright question, outside this inventory.
7. Captail/Shadowless GPL-2.0-or-later grant: confirm the owner can relicense the combined work as GPL-3.0 and that the copyright
   statements for Captail (FaulMit) are preserved.
8. Bundled GPU vendor headers in the engine source (`external/NvFBC.h`, `nvEncodeAPI.h`): their own licences are in `external_licenses/`; are they compatible with redistribution inside a GPL-3 tarball?
9. Choice records for OR-licensed components (mbedtls3, dbus, cairo, glycin, nettle, libidn2, uchardet): who decides and where is it documented.

## WINDOWS (definition only; no built package exists)

Source: `tools/release/windows/package-manifest.json`, `Build-Release04.ps1`, `THIRD_PARTY_NOTICES.md`,
`licenses/third-party/{ffmpeg,mpv,obs,windows}`, `docs/DEPENDENCY_AUDIT.md` (rel040 worktree, read-only).

### GPL/LGPL components planned for the Windows package

| Component | Version / pin | Licence | Source plan status |
| --- | --- | --- | --- |
| Shadowless (Rust app, core, overlay-win) | release commit | GPL-2.0-or-later, Slint GPL-3.0 route | source = this repo + `cargo vendor`; Windows-target crate notices not generated |
| OBS Studio runtime (obs.dll, libobs-d3d11/winrt, plugins) | 32.2.2, official OBS archive sha256 `4d6e40e3...f97e1` | GPL-2.0-or-later | `licenses/third-party/obs` records source pins, 27 dependency archives; 34 binaries matched byte-for-byte (0.3.0 candidate) |
| `shadowless-process-audio.dll` | our module adapting OBS `win-wasapi.cpp` 32.2.2 | GPL-2.0-or-later | source in this repo (`native/ProcessAudio`) |
| libx264-164.dll | x264 r3106 (`eaa68fad9e5d201d42fde51665f2d137ae96baf0`, obs-deps 2026-07-15) | GPL-2.0-or-later | pinned in obs `BUILD_PROVENANCE.json` |
| OBS-bundled FFmpeg (avcodec-62 etc.) | FFmpeg 8.1.2 `38b88335f99e...` + obs-deps recipes | LGPL (configuration not checked here) | pinned; configuration to confirm |
| libmpv-2.dll (shinchiro build) | mpv `bcde6b93cca4d128d84e1a60d1a6db2cd81c889e`, FFmpeg `cd4e96eb...`, builder `bda10a28...` (run 42927840447) | GPL (FFmpeg `--enable-gpl --enable-version3`, links x264, x265, libdvdnav/read/css, rubberband, davs2 and more LGPL libs: libbluray, libsoxr, lame, libplacebo, openal-soft, libssh, libiconv) | 88 source components with archive hashes in `SOURCE_MANIFEST.json`; no bit-for-bit rebuild claimed |
| Standalone FFmpeg (ffmpeg.exe, ffprobe.exe, av*.dll) | n9.1-12-g79619c55e3 (`79619c55e3882426a7e511c5e41186c4ba3b2e12`), FFmpeg-Builds `451e14d6...` | LGPL-3.0-or-later (`--enable-version3`, no `--enable-gpl` per the recorded configuration) plus linked libs | source pinned; linked-library revisions for fontconfig, HarfBuzz, libvmaf, rav1e pending; Store static build undefined |
| w32-pthreads, librist/srt/curl/zlib (OBS deps) | see obs provenance | LGPL-2.1 (pthreads), BSD/MPL/curl/zlib | notices preserved in `licenses/third-party/obs` |
| .NET 10.0.15, NAudio 2.3.0, H.NotifyIcon 2.4.1 | as named | MIT | notices in `licenses/third-party/windows` |

### VERIFIED

* The manifest requires `LICENSE`, `LICENSE.FFmpeg.txt`, the GPL-3.0/LGPL-3.0/LGPL-2.1 texts, the mpv/OBS/ffmpeg/windows notice dirs and
  `THIRD_PARTY_NOTICES.md`; `check_package.py` exists for this check (not run here: no package).
* The recorded FFmpeg 9.1 shared configuration has `--enable-version3` and no `--enable-gpl` (`tools/deps/ffmpeg.lock.json`
  `configure_has_enable_gpl: false`), consistent with the LGPL-3.0-or-later claim.
* The libmpv DLL is documented as a GPL-enabled build (not LGPL); `THIRD_PARTY_NOTICES.md` says so.

### UNRESOLVED

| Open item | Next step |
| --- | --- |
| FFmpeg 9.1 external-library revisions (fontconfig, HarfBuzz, libvmaf, rav1e Cargo inputs) and binary-to-archive match not done | Complete per `licenses/third-party/ffmpeg/README.md` open obligations |
| Store static FFmpeg: configuration, linkage and LGPL relinking not reviewed | Capture config; decide whether the Store ships it at all |
| No Windows-target Rust crate notice set (Slint and the rest of the closure); only the Linux `CRATES.md` exists and its closure differs | Generate a Windows-target equivalent and resolve missing crate licences the same way |
| libmpv: exact static closure sources recovered (88 components) but the source ZIP is local/ignored and not bound to a release; no rebuild claim | Host the source set with the release, hash it in `SHA256SUMS.txt`, add written offer |
| OBS-bundled FFmpeg 8.1.2 configuration and x264 r3106 source delivery are pinned but not shipped | Include them in the Windows source bundle (analogue of `SOURCE_BUNDLE.md`) |
| `docs/DEPENDENCY_AUDIT.md` and `THIRD_PARTY_NOTICES.md` still describe 0.3.0 candidates in places | Refresh for the 0.4.0 package after the first real build |
| Windows source bundle layout and offer text do not exist | Mirror the Linux plan; pin hashes of the exact Windows artifacts first |

### NEEDS PROFESSIONAL LEGAL REVIEW

1. Redistribution of a GPL-3 libmpv DLL (static GPL libraries, libdvdcss) next to an LGPL-3 FFmpeg and a GPL-2-or-later OBS runtime in one
   installer or portable zip: combination and "aggregate versus combined work" analysis, and the Store static build.
2. libdvdcss and DVD/Blu-ray libraries inside libmpv: legal status of circumvention code in the DLL (DMCA/EU), independent of copyright licence.
3. Codec patents (x264, x265, AAC, H.264/HEVC hardware encoders via NVENC/AMF/QSV, AV1) and vendor SDK headers (NVENC, AMF, oneVPL) terms.
4. Microsoft redistributables (VC++ runtime DLLs listed in the manifest) and .NET runtime redistribution terms.
5. Whether a source ZIP hosted on our release page plus a written offer satisfies GPL-3 section 6 for the Windows zip and the Setup
   installer, and for Microsoft Store distribution (Store terms versus GPL-3 section 10 / anti-DRM and "installation information").
6. LGPL-3 relinking for FFmpeg DLLs shipped in a signed package (installation information requirement).

## Appendix: declared vs actual upstream licence for the 51 former fallbacks

Match: yes = same licence set; partial = same family but Arch metadata omits an option or says -only where upstream headers
say "or later"; no = different scope. Evidence is the upstream licence files plus sampled source headers (not an exhaustive
per-file scan; mixed-header packages are noted in each `COMPONENT.txt`).

| Package | Version | Declared (pacman) | Actual upstream | Match |
| --- | --- | --- | --- | --- |
| acl | 2.4.0-1.1 | LGPL-2.1-or-later AND GPL-2.0-or-later | LGPL-2.1-or-later (libacl) AND GPL-2.0-or-later (tools); COPYING=GPL-2, COPYING.LGPL=LGPL-2.1 | yes |
| cairo | 1.18.6-1.1 | LGPL-2.1-only OR MPL-1.1 | LGPL-2.1-only OR MPL-1.1 (COPYING points to per-file headers; COPYING-LGPL-2.1, COPYING-MPL-1.1) | yes |
| ffmpeg | 2:9.1-2.1 | GPL-3.0-only | LGPL-2.1-or-later core; GPL parts (--enable-gpl) are GPL-2.0-or-later; --enable-version3 upgrades to LGPL-3 / GPL-3 (LICENSE.md lines 62-64, 105-115) | partial |
| fftw | 3.3.11-1.1 | GPL-2.0-or-later | GPL-2.0-or-later (COPYING GPL-2; COPYRIGHT file: Matteo Frigo, MIT) | yes |
| gdk-pixbuf2 | 2.44.8-1.1 | LGPL-2.0-or-later | LGPL-2.0-or-later (headers); COPYING is LGPL-2.1 text | yes |
| glib2 | 2.90.2-1.1 | LGPL-2.1-or-later | LGPL-2.1-or-later (COPYING LGPL-2.1; SPDX per-file in LICENSES/) | yes |
| glycin | 2.2.6-2.1 | MPL-2.0 OR LGPL-2.1-or-later | MPL-2.0 OR LGPL-2.1-or-later (LICENSE-MPL-2.0, LICENSE-LGPL-2.1); libglycin-rebind MIT | yes |
| gnutls | 3.8.14-1.1 | GPL-3.0-or-later AND LGPL-2.1-or-later | GPL-3.0-or-later (tools, some modules) AND LGPL-2.1-or-later (libgnutls); COPYING=GPL-3, COPYING.LESSERv2=LGPL-2.1 | yes |
| keyutils | 1.6.3-4.1 | GPL-2.0-or-later  LGPL-2.1-or-later | GPL-2.0-or-later (programs) AND LGPL-2.1-or-later (library): LICENCE.GPL, LICENCE.LGPL | yes |
| lame | 4.0-1.1 | LGPL-2.0-only | LGPL-2.0-or-later per source headers ("version 2 of the License, or any later version"), COPYING=LGPL-2.0 text; LICENSE adds LAME note | partial |
| libasyncns | 1:0.8+r3+g68cd5af-3.2 | LGPL | LGPL-2.1-or-later (LICENSE=LGPL-2.1; headers: or later) | yes |
| libavc1394 | 0.5.4-7.1 | GPL-2.0-or-later AND LGPL-2.1-or-later | GPL-2.0-or-later (tools, partly) AND LGPL-2.1-or-later (library); COPYING=LGPL-2.1 | yes |
| libbluray | 1.5.1-1.1 | LGPL-2.1-only | LGPL-2.1-or-later per headers (COPYING=LGPL-2.1 text) | partial |
| libcdio | 2.4.0-1.1 | GPL-3.0-or-later | GPL-3.0-or-later (COPYING GPL-3) | yes |
| libcdio-paranoia | 10.2+2.0.2-3.1 | GPL-3.0-or-later | GPL-3.0-or-later (COPYING GPL-3; includes code from Monty/xiph) | yes |
| libdatrie | 0.2.14-1.1 | LGPL-2.1-or-later | LGPL-2.1-or-later (COPYING LGPL-2.1) | yes |
| libdvdnav | 7.0.0-1.1 | GPL-2.0-or-later | GPL-2.0-or-later (COPYING GPL-2; some files LGPL-2.1-or-later headers) | yes |
| libdvdread | 7.1.1-1.1 | GPL-2.0-or-later | GPL-2.0-or-later (COPYING GPL-2) | yes |
| libidn2 | 2.3.8-1.1 | GPL2  LGPL3 | LGPL-3.0-or-later OR GPL-2.0-or-later (library), GPL-3.0-or-later (tools); COPYING.unicode adds Unicode licence for tables | yes |
| libiec61883 | 1.2.0-9.1 | LGPL | LGPL-2.1-or-later (COPYING LGPL-2.1; some tools GPL-2.0-or-later) | yes |
| libpgm | 5.3.128-4.1 | LGPL-2.1-or-later | LGPL-2.1-or-later (COPYING LGPL-2.1; LICENSE: Miru Limited) | yes |
| libplacebo | 7.387.0-1.1 | LGPL-2.1-or-later | LGPL-2.1-or-later (LICENSE=LGPL-2.1 text) | yes |
| libpulse | 17.0+r134+g77d25a1e6-2.1 | LGPL-2.1-or-later | LGPL-2.1-or-later (client library); server GPL; may need GPL if dbus GPL chosen (LICENSE) | yes |
| libraw1394 | 2.1.2-4.1 | LGPL-2.1-only | LGPL-2.1-or-later per source headers (COPYING.LIB = LGPL-2.1 text) | partial |
| librsvg | 2:2.63.4-1.1 | LGPL-2.1-or-later | LGPL-2.1-or-later (COPYING.LIB); librsvg-rebind MIT | yes |
| libseccomp | 2.6.2-1.1 | LGPL-2.1-only | LGPL-2.1-only (LICENSE) | yes |
| libsndfile | 1.2.2-4.1 | LGPL-2.1-or-later | LGPL-2.1-or-later (COPYING) | yes |
| libssh | 0.12.2-2.1 | LGPL-2.1-or-later | LGPL-2.1-or-later (COPYING) | yes |
| libthai | 0.1.30-1.1 | LGPL-2.1-or-later | LGPL-2.1-or-later (COPYING) | yes |
| libunistring | 1.5-1.1 | GPL-2.0-or-later  LGPL-3.0-or-later | LGPL-3.0-or-later OR GPL-2.0-or-later (library; COPYING=GPL-3, COPYING.LIB=LGPL-3) | yes |
| lz4 | 1:1.11.1-3 | GPL-2.0-or-later | BSD-2-Clause for lib/ (liblz4); GPL-2.0-or-later for programs/ (root LICENSE explains) | no |
| mbedtls3 | 3.6.8-1.1 | Apache-2.0 | Apache-2.0 OR GPL-2.0-or-later (LICENSE contains both) | partial |
| mpg123 | 1.34.1-1.1 | LGPL-2.1-only | LGPL-2.1-only (COPYING); doc/PATENTS notice; Copyright Michael Hipp and others | yes |
| mpv | 1:0.42.0-3.1 | GPL-2.0-or-later AND LGPL-2.1-or-later | GPL-2.0-or-later by default; LGPL-2.1-or-later if built with -Dgpl=false (Copyright file) | yes |
| nettle | 4.0-1.1 | LGPL-3.0-or-later OR GPL-2.0-or-later | LGPL-3.0-or-later OR GPL-2.0-or-later (COPYING.LESSERv3, COPYINGv2, COPYINGv3) | yes |
| openal | 1.25.2-2.1 | LGPL-2.0-or-later | LGPL-2.0-or-later (COPYING = LGPL-2.0 text); pffft BSD-like (LICENSE-pffft) | yes |
| opencore-amr | 0.1.6-2.1 | Apache | Apache-2.0 (LICENSE); opencore/NOTICE lists PacketVideo and third-party (MIT-like) notices | yes |
| pango | 1:1.59.0-1.1 | LGPL-2.0-or-later | LGPL-2.0-or-later (headers; COPYING=LGPL-2.0 text) | yes |
| rubberband | 4.0.0-2.1 | GPL-2.0-or-later | GPL-2.0-or-later (COPYING GPL-2) | yes |
| shaderc | 2026.4-1.1 | Apache-2.0 | Apache-2.0 (LICENSE); third_party/LICENSE.glslang and LICENSE.spirv-tools describe bundled glslang and SPIRV-Tools | yes |
| spirv-tools | 1:1.4.363.0-1.1 | Apache-2.0 | Apache-2.0 (LICENSE) | yes |
| srt | 1.5.7-3.1 | MPL-2.0 | MPL-2.0 (LICENSE) | yes |
| systemd-libs | 262.2-1 | LGPL-2.1-or-later  CC0-1.0  GPL-2.0-or-later WITH Linux-syscall-note | LGPL-2.1-or-later (libs) plus per-file SPDX texts in LICENSES/ (CC0, MIT, BSD, GPL-2.0 with Linux-syscall-note headers) | yes |
| uchardet | 0.0.8-4.1 | MPL-1.1 | MPL-1.1 OR GPL-2.0-or-later OR LGPL-2.1-or-later (source headers: triple licence); COPYING is the MPL-1.1 text | partial |
| v4l-utils | 1.32.0-2.1 | LGPL | GPL-2.0-or-later (utilities, COPYING), LGPL-2.1-or-later (libv4l: COPYING.libv4l, libdvbv5: COPYING.libdvbv5) | yes |
| vid.stab | 1.1.2-1.1 | GPL-2.0-or-later | GPL-2.0-or-later (LICENSE statement + headers) | yes |
| vulkan-icd-loader | 1.4.363.0-1.1 | Apache-2.0 | Apache-2.0 (LICENSE.txt) plus per-file MIT, MIT-Khronos-old, HPND-Kevlin-Henney (LICENSES/) | yes |
| x264 | 3:0.165.r3222.b35605a-2.1 | GPL-2.0-only | GPL-2.0-or-later per source headers, COPYING=GPL-2 | partial |
| x265 | 4.3-1.1 | GPL-2.0-or-later | GPL-2.0-or-later (COPYING = GPL-2 text plus note that a commercial licence is also available) | yes |
| xvidcore | 1.3.7-4.1 | GPL-2.0-only | GPL-2.0-or-later per headers; LICENSE = GPL-2 text | partial |
| zeromq | 4.3.5-3.1 | MPL-2.0 | MPL-2.0 (LICENSE); AUTHORS lists copyright holders (iMatix, 250bpm, ...) | yes |
