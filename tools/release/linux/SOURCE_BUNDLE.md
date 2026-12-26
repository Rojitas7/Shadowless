# Linux 0.4.0 corresponding-source bundle: plan (draft, nothing uploaded)

Status: plan only. No source archive exists yet and nothing has been downloaded beyond licence files.
This is an engineering plan, not legal advice; whether it satisfies GPL/LGPL duties is a question for
the legal review listed in `docs/release/LICENCE_STATUS_040.md`.

## Facts that shape the plan (verified 2026-12-12 on the build host)

1. The libraries in the AppImage come from **CachyOS x86-64-v3 rebuilds** (`pacman -Qi`: Packager CachyOS,
   repos `cachyos-extra-v3`, `cachyos-core-v3`; package files `*-x86_64_v3.pkg.tar.zst` in `/var/cache/pacman/pkg`),
   not from Arch binaries. For ffmpeg, mpv and x264 the `pkgbuild_sha256sum` in the package's `.BUILDINFO` does
   **not** equal the sha256 of the Arch PKGBUILD at the matching Arch tag, so the Arch PKGBUILD is not the exact
   build recipe. The bundle must carry the CachyOS recipe (PKGBUILD + patches + `.BUILDINFO` + `.PKGINFO`) for every
   shipped package; where that cannot be fetched, rebuild the closure ourselves from the Arch PKGBUILD in a clean
   container and ship those binaries instead (preferred, see "Option B").
   Side effect worth a separate check: x86-64-v3 means the AppImage may need AVX2-class CPUs.
2. The engine (GSR fork) tarball inside the AppImage reproduces: running the shipped `build.sh --no-build
   --source-tarball` against upstream tag 6.2.1 (`663efa8d52ec9c4914d521be82f67769a456fdc7`) gives patched tree
   `6addaec99ce32443c85fe3f4c58cecebb5d323aa`, and the extracted tree is byte-identical to the shipped
   `gsr-source.tar.gz` (sha256 `db111e534546e0098fa29300e2539ccba85dc8e90ee09d8040ba5a46ad68e16a`). The 29 patches in the
   AppImage equal `engines/gsr/patches/` of `rel/0.4.0-preview` (8600c57). Not verified: that the shipped engine
   binary (sha256 `201fd0ae...4edda67`) was built from this tree.
3. Final AppImage inspected: `Shadowless-0.4.0-linux-x86_64.AppImage`, sha256
   `0f79789129b41c2d4138b5f51bfdebd2c8ebeece077bbf8b923b059b5c996940`, commit ee8e6c6 (preview). Every non-licence file in
   it is listed in `INVENTORY.tsv` (616 files in the image, 0 unmapped). Installed package versions on the host still
   equal the INVENTORY versions (only the host's own `gpu-screen-recorder` package moved to 6.2.2; the shipped engine is
   our fork, not that package).
4. `shadowless-app` contains no Skia C++ symbols (`SkCanvas`, `SkSurface`: 0 hits), so `skia-bindings`/`skia-safe`
   in the crate list are not evidenced as linked; only `tiny-skia` strings are present. Confirm with `cargo tree -e normal`
   for the production feature set before dropping them from the notice list.

## Shipped GPL/LGPL (and GPL-option) components, Linux

Source plan per row: (a) Arch packaging repo at the tag (PKGBUILD, patches), (b) upstream source at the pinned
tag/commit or tarball, (c) our changes: none for distro packages (the only modified component is GSR, below),
(d) build: PKGBUILD in a clean `devtools` chroot. Versions are the `INVENTORY.tsv` versions. The CachyOS recipe replaces (a)
for packages whose PKGBUILD hash differs (see fact 1).

| Component | Version | Declared licence | Arch packaging | Upstream source |
| --- | --- | --- | --- | --- |
| acl | 2.4.0-1.1 | LGPL-2.1-or-later AND GPL-2.0-or-later | [acl @ 2.4.0-1](https://gitlab.archlinux.org/archlinux/packaging/packages/acl/-/tree/2.4.0-1) | git https://git.savannah.nongnu.org/git/acl.git `v2.4.0` = c832445c8bc3 |
| cairo | 1.18.6-1.1 | LGPL-2.1-only OR MPL-1.1 | [cairo @ 1.18.6-1](https://gitlab.archlinux.org/archlinux/packaging/packages/cairo/-/tree/1.18.6-1) | git https://gitlab.freedesktop.org/cairo/cairo.git `1.18.6` = 95c620da6f1d |
| dbus | 1.16.6-1.1 | AFL-2.1 OR GPL-2.0-or-later | [dbus @ 1.16.6-1](https://gitlab.archlinux.org/archlinux/packaging/packages/dbus/-/tree/1.16.6-1) | git https://gitlab.freedesktop.org/dbus/dbus.git `dbus-1.16.6` |
| ffmpeg | 2:9.1-2.1 | GPL-3.0-only | [ffmpeg @ 2-9.1-2](https://gitlab.archlinux.org/archlinux/packaging/packages/ffmpeg/-/tree/2-9.1-2) | git https://git.ffmpeg.org/ffmpeg.git `n9.1` = 9d106a4c5a13 |
| fftw | 3.3.11-1.1 | GPL-2.0-or-later | [fftw @ 3.3.11-1](https://gitlab.archlinux.org/archlinux/packaging/packages/fftw/-/tree/3.3.11-1) | tarball http://www.fftw.org/fftw-3.3.11.tar.gz (sha256 5630c24cdeb33b13...) |
| flac | 1.5.0-1.2 | BSD-3-Clause  GPL-2.0-or-later | [flac @ 1.5.0-1](https://gitlab.archlinux.org/archlinux/packaging/packages/flac/-/tree/1.5.0-1) | git https://github.com/xiph/flac `1.5.0` |
| gdk-pixbuf2 | 2.44.8-1.1 | LGPL-2.0-or-later | [gdk-pixbuf2 @ 2.44.8-1](https://gitlab.archlinux.org/archlinux/packaging/packages/gdk-pixbuf2/-/tree/2.44.8-1) | git https://gitlab.gnome.org/GNOME/gdk-pixbuf.git `2.44.8` = 4c02ae28a892 |
| glib2 | 2.90.2-1.1 | LGPL-2.1-or-later | [glib2 @ 2.90.2-1](https://gitlab.archlinux.org/archlinux/packaging/packages/glib2/-/tree/2.90.2-1) | git https://gitlab.gnome.org/GNOME/glib.git `2.90.2` = cec80fa79318 |
| glycin | 2.2.6-2.1 | MPL-2.0 OR LGPL-2.1-or-later | [glycin @ 2.2.6-2](https://gitlab.archlinux.org/archlinux/packaging/packages/glycin/-/tree/2.2.6-2) | git https://gitlab.gnome.org/GNOME/glycin.git `2.2.6` = c4999fbbf3d1 |
| gnutls | 3.8.14-1.1 | GPL-3.0-or-later AND LGPL-2.1-or-later | [gnutls @ 3.8.14-1](https://gitlab.archlinux.org/archlinux/packaging/packages/gnutls/-/tree/3.8.14-1) | tarball https://www.gnupg.org/ftp/gcrypt/gnutls/v3.8/gnutls-3.8.14.tar.xz (sha256 7e2d258071f5db96...) |
| graphite | 1:1.3.15-1 | LGPL-2.1-or-later OR MPL-2.0 OR GPL-2.0-or-later | [graphite @ 1-1.3.15-1](https://gitlab.archlinux.org/archlinux/packaging/packages/graphite/-/tree/1-1.3.15-1) | tarball https://github.com/silnrsi/graphite/releases/download/1.3.15/graphite2-1.3.15.tgz |
| keyutils | 1.6.3-4.1 | GPL-2.0-or-later  LGPL-2.1-or-later | [keyutils @ 1.6.3-4](https://gitlab.archlinux.org/archlinux/packaging/packages/keyutils/-/tree/1.6.3-4) | git https://git.kernel.org/pub/scm/linux/kernel/git/dhowells/keyutils.git `v1.6.3` = 5678a1aae883 |
| lame | 4.0-1.1 | LGPL-2.0-only | [lame @ 4.0-1](https://gitlab.archlinux.org/archlinux/packaging/packages/lame/-/tree/4.0-1) | tarball https://sourceforge.net/projects/lame/files/lame/4.0/lame-4.0.tar.gz (sha256 3df5124d5ad3a983...) |
| leancrypto | 1.9.1-1.1 | GPL-2.0-or-later  LicenseRef-BSDvariant  LicenseRef-leancrypto | [leancrypto @ 1.9.1-1](https://gitlab.archlinux.org/archlinux/packaging/packages/leancrypto/-/tree/1.9.1-1) | tarball https://github.com/smuellerDD/leancrypto/archive/refs/tags/v1.9.1.tar.gz |
| libasyncns | 1:0.8+r3+g68cd5af-3.2 | LGPL | [libasyncns @ 1-0.8+r3+g68cd5af-3](https://gitlab.archlinux.org/archlinux/packaging/packages/libasyncns/-/tree/1-0.8+r3+g68cd5af-3) | tarball http://0pointer.de/lennart/projects/libasyncns/libasyncns-0.8.tar.gz (sha256 4f1a66e746cbe54f...) |
| libavc1394 | 0.5.4-7.1 | GPL-2.0-or-later AND LGPL-2.1-or-later | [libavc1394 @ 0.5.4-7](https://gitlab.archlinux.org/archlinux/packaging/packages/libavc1394/-/tree/0.5.4-7) | tarball https://downloads.sourceforge.net/libavc1394/libavc1394-0.5.4.tar.gz (sha256 7cb1ff09506ae911...) |
| libbluray | 1.5.1-1.1 | LGPL-2.1-only | [libbluray @ 1.5.1-1](https://gitlab.archlinux.org/archlinux/packaging/packages/libbluray/-/tree/1.5.1-1) | git https://code.videolan.org/videolan/libbluray.git `1.5.1` = d05ee4019b40 |
| libcdio | 2.4.0-1.1 | GPL-3.0-or-later | [libcdio @ 2.4.0-1](https://gitlab.archlinux.org/archlinux/packaging/packages/libcdio/-/tree/2.4.0-1) | git https://github.com/libcdio/libcdio `2.4.0` = ee2f9e380e34 |
| libcdio-paranoia | 10.2+2.0.2-3.1 | GPL-3.0-or-later | [libcdio-paranoia @ 10.2+2.0.2-3](https://gitlab.archlinux.org/archlinux/packaging/packages/libcdio-paranoia/-/tree/10.2+2.0.2-3) | git https://github.com/rocky/libcdio-paranoia.git `release-10.2+2.0.2` = 9086b36d2b43 |
| libdatrie | 0.2.14-1.1 | LGPL-2.1-or-later | [libdatrie @ 0.2.14-1](https://gitlab.archlinux.org/archlinux/packaging/packages/libdatrie/-/tree/0.2.14-1) | git https://github.com/tlwg/libdatrie.git `v0.2.14` = e1778070b63e |
| libdvdnav | 7.0.0-1.1 | GPL-2.0-or-later | [libdvdnav @ 7.0.0-1](https://gitlab.archlinux.org/archlinux/packaging/packages/libdvdnav/-/tree/7.0.0-1) | git https://code.videolan.org/videolan/libdvdnav.git `7.0.0` = 3cb07c94d8fa |
| libdvdread | 7.1.1-1.1 | GPL-2.0-or-later | [libdvdread @ 7.1.1-1](https://gitlab.archlinux.org/archlinux/packaging/packages/libdvdread/-/tree/7.1.1-1) | git https://code.videolan.org/videolan/libdvdread.git `7.1.1` = b8209dfe2a9d |
| libgomp | 16.2.1+r501+g4c5507b1d4e9-1 | GPL-3.0-or-later WITH GCC-exception-3.1  GFDL-1.3-or-later | [gcc @ 16.2.1+r501+g4c5507b1d4e9-1](https://gitlab.archlinux.org/archlinux/packaging/packages/gcc/-/tree/16.2.1+r501+g4c5507b1d4e9-1) | GCC snapshot commit `4c5507b1d4e9` (Arch gcc 16.2.1+r501; Arch tag lookup failed, read PKGBUILD) |
| libidn2 | 2.3.8-1.1 | GPL2  LGPL3 | [libidn2 @ 2.3.8-1](https://gitlab.archlinux.org/archlinux/packaging/packages/libidn2/-/tree/2.3.8-1) | tarball https://ftp.gnu.org/gnu/libidn/libidn2-2.3.8.tar.gz (sha256 f557911bf6171621...) |
| libiec61883 | 1.2.0-9.1 | LGPL | [libiec61883 @ 1.2.0-9](https://gitlab.archlinux.org/archlinux/packaging/packages/libiec61883/-/tree/1.2.0-9) | tarball https://www.kernel.org/pub/linux/libs/ieee1394/libiec61883-1.2.0.tar.xz (sha256 d1e02c7e276fac37...) |
| libpgm | 5.3.128-4.1 | LGPL-2.1-or-later | [libpgm @ 5.3.128-4](https://gitlab.archlinux.org/archlinux/packaging/packages/libpgm/-/tree/5.3.128-4) | git https://github.com/steve-o/openpgm.git `release-5-3-128` = cd3456a5c437 |
| libplacebo | 7.387.0-1.1 | LGPL-2.1-or-later | [libplacebo @ 7.387.0-1](https://gitlab.archlinux.org/archlinux/packaging/packages/libplacebo/-/tree/7.387.0-1) | tarball https://code.videolan.org/videolan/libplacebo/-/archive/v7.387.0/libplacebo-v7.387.0.tar.gz (sha256 3bf5d72786682c19...) |
| libpulse | 17.0+r134+g77d25a1e6-2.1 | LGPL-2.1-or-later | [pulseaudio @ 17.0+r134+g77d25a1e6-2](https://gitlab.archlinux.org/archlinux/packaging/packages/pulseaudio/-/tree/17.0+r134+g77d25a1e6-2) | git https://gitlab.freedesktop.org/pulseaudio/pulseaudio.git `77d25a1e6130` |
| libraw1394 | 2.1.2-4.1 | LGPL-2.1-only | [libraw1394 @ 2.1.2-4](https://gitlab.archlinux.org/archlinux/packaging/packages/libraw1394/-/tree/2.1.2-4) | tarball https://www.kernel.org/pub/linux/libs/ieee1394/libraw1394-2.1.2.tar.xz (sha256 03ccc69761d22c7d...) |
| librsvg | 2:2.63.4-1.1 | LGPL-2.1-or-later | [librsvg @ 2-2.63.4-1](https://gitlab.archlinux.org/archlinux/packaging/packages/librsvg/-/tree/2-2.63.4-1) | git https://gitlab.gnome.org/GNOME/librsvg.git `2.63.4` = 0b7385b8cbfe |
| libseccomp | 2.6.2-1.1 | LGPL-2.1-only | [libseccomp @ 2.6.2-1](https://gitlab.archlinux.org/archlinux/packaging/packages/libseccomp/-/tree/2.6.2-1) | git https://github.com/seccomp/libseccomp.git `v2.6.2` = 3a988efc60b8 |
| libsndfile | 1.2.2-4.1 | LGPL-2.1-or-later | [libsndfile @ 1.2.2-4](https://gitlab.archlinux.org/archlinux/packaging/packages/libsndfile/-/tree/1.2.2-4) | tarball https://github.com/libsndfile/libsndfile/releases/download/1.2.2/libsndfile-1.2.2.tar.xz (sha256 3799ca9924d31250...) |
| libsoxr | 0.1.3-5.1 | LGPL-2.1-only  LicenseRef-soxr | [libsoxr @ 0.1.3-5](https://gitlab.archlinux.org/archlinux/packaging/packages/libsoxr/-/tree/0.1.3-5) | git https://github.com/chirlu/soxr.git `0.1.3` |
| libssh | 0.12.2-2.1 | LGPL-2.1-or-later | [libssh @ 0.12.2-2](https://gitlab.archlinux.org/archlinux/packaging/packages/libssh/-/tree/0.12.2-2) | tarball https://www.libssh.org/files/0.12/libssh-0.12.2.tar.xz (sha256 49560f677d96e370...) |
| libtasn1 | 4.21.0-1.1 | GPL-3.0-or-later  LGPL-2.1-or-later  GFDL-1.3-or-later | [libtasn1 @ 4.21.0-1](https://gitlab.archlinux.org/archlinux/packaging/packages/libtasn1/-/tree/4.21.0-1) | tarball https://ftp.gnu.org/gnu/libtasn1/libtasn1-4.21.0.tar.gz |
| libthai | 0.1.30-1.1 | LGPL-2.1-or-later | [libthai @ 0.1.30-1](https://gitlab.archlinux.org/archlinux/packaging/packages/libthai/-/tree/0.1.30-1) | git https://github.com/tlwg/libthai.git `v0.1.30` = 722f08019c5d |
| libunistring | 1.5-1.1 | GPL-2.0-or-later  LGPL-3.0-or-later | [libunistring @ 1.5-1](https://gitlab.archlinux.org/archlinux/packaging/packages/libunistring/-/tree/1.5-1) | tarball https://ftp.gnu.org/gnu/libunistring/libunistring-1.5.tar.xz (sha256 fe89007a8a414ae4...) |
| lz4 | 1:1.11.1-3 | GPL-2.0-or-later | [lz4 @ 1-1.11.1-3](https://gitlab.archlinux.org/archlinux/packaging/packages/lz4/-/tree/1-1.11.1-3) | git https://github.com/lz4/lz4.git `v1.11.1` = aa4647fad575 |
| mpg123 | 1.34.1-1.1 | LGPL-2.1-only | [mpg123 @ 1.34.1-1](https://gitlab.archlinux.org/archlinux/packaging/packages/mpg123/-/tree/1.34.1-1) | tarball https://downloads.sourceforge.net/sourceforge/mpg123/mpg123-1.34.1.tar.bz2 (sha256 e96ff1978a60511f...) |
| mpv | 1:0.42.0-3.1 | GPL-2.0-or-later AND LGPL-2.1-or-later | [mpv @ 1-0.42.0-3](https://gitlab.archlinux.org/archlinux/packaging/packages/mpv/-/tree/1-0.42.0-3) | git https://github.com/mpv-player/mpv.git `v0.42.0` = b985c3634ef0 |
| nettle | 4.0-1.1 | LGPL-3.0-or-later OR GPL-2.0-or-later | [nettle @ 4.0-1](https://gitlab.archlinux.org/archlinux/packaging/packages/nettle/-/tree/4.0-1) | tarball https://ftp.gnu.org/gnu/nettle/nettle-4.0.tar.gz (sha256 3addbc00da01846b...) |
| openal | 1.25.2-2.1 | LGPL-2.0-or-later | [openal @ 1.25.2-2](https://gitlab.archlinux.org/archlinux/packaging/packages/openal/-/tree/1.25.2-2) | git https://github.com/kcat/openal-soft `1.25.2` = b2c48f7718ef |
| pango | 1:1.59.0-1.1 | LGPL-2.0-or-later | [pango @ 1-1.59.0-1](https://gitlab.archlinux.org/archlinux/packaging/packages/pango/-/tree/1-1.59.0-1) | git https://gitlab.gnome.org/GNOME/pango.git `1.59.0` = 17fa4b68d664 |
| rubberband | 4.0.0-2.1 | GPL-2.0-or-later | [rubberband @ 4.0.0-2](https://gitlab.archlinux.org/archlinux/packaging/packages/rubberband/-/tree/4.0.0-2) | tarball https://github.com/breakfastquay/rubberband/archive/v4.0.0/rubberband-4.0.0.tar.gz (sha256 24300f48a8014b7c...) |
| shadowless (first-party Rust binary) | 0.4.0 | GPL-2.0-or-later (statically linked crates: see CRATES.md) | [shadowless (first-party Rust binary) @ 0.4.0](https://gitlab.archlinux.org/archlinux/packaging/packages/shadowless (first-party Rust binary)/-/tree/0.4.0) | see PKGBUILD |
| systemd-libs | 262.2-1 | LGPL-2.1-or-later  CC0-1.0  GPL-2.0-or-later WITH Linux-syscall-note | [systemd @ 262.2-1](https://gitlab.archlinux.org/archlinux/packaging/packages/systemd/-/tree/262.2-1) | git https://github.com/systemd/systemd `v262.2` = 205d6abd8bed |
| util-linux-libs | 2.42.4-1.1 | BSD-2-Clause  BSD-3-Clause  BSD-4-Clause-UC  GPL-2.0-only  GPL-2.0-or-later  GPL-3.0-or-later  ISC  LGPL-2.1-or-later  LicenseRef-PublicDomain | [util-linux @ 2.42.4-1](https://gitlab.archlinux.org/archlinux/packaging/packages/util-linux/-/tree/2.42.4-1) | git https://github.com/util-linux/util-linux `v2.42.4` |
| v4l-utils | 1.32.0-2.1 | LGPL | [v4l-utils @ 1.32.0-2](https://gitlab.archlinux.org/archlinux/packaging/packages/v4l-utils/-/tree/1.32.0-2) | tarball https://linuxtv.org/downloads/v4l-utils/v4l-utils-1.32.0.tar.xz (sha256 6828828a17775526...) |
| vid.stab | 1.1.2-1.1 | GPL-2.0-or-later | [vid.stab @ 1.1.2-1](https://gitlab.archlinux.org/archlinux/packaging/packages/vid.stab/-/tree/1.1.2-1) | git https://github.com/georgmartius/vid.stab.git `v1.1.2` = 92bc0b0f369f |
| x264 | 3:0.165.r3222.b35605a-2.1 | GPL-2.0-only | [x264 @ 3-0.165.r3222.b35605a-2](https://gitlab.archlinux.org/archlinux/packaging/packages/x264/-/tree/3-0.165.r3222.b35605a-2) | git https://code.videolan.org/videolan/x264.git `b35605ace3dd` |
| x265 | 4.3-1.1 | GPL-2.0-or-later | [x265 @ 4.3-1](https://gitlab.archlinux.org/archlinux/packaging/packages/x265/-/tree/4.3-1) | git https://github.com/Multicorewareinc/x265.git `4.3` = 73cb90a370b1 |
| xvidcore | 1.3.7-4.1 | GPL-2.0-only | [xvidcore @ 1.3.7-4](https://gitlab.archlinux.org/archlinux/packaging/packages/xvidcore/-/tree/1.3.7-4) | tarball https://downloads.xvid.com/downloads/xvidcore-1.3.7.tar.gz (sha256 abbdcbd39555691d...) |
| xz | 5.8.5-2 | GPL  LGPL  custom | [xz @ 5.8.5-2](https://gitlab.archlinux.org/archlinux/packaging/packages/xz/-/tree/5.8.5-2) | Arch xz 5.8.5-2 PKGBUILD (tag lookup failed); liblzma is 0BSD/public domain, GPL parts are tools not shipped |
| zstd | 1.6.0-2 | BSD-3-Clause  GPL-2.0-only | [zstd @ 1.6.0-2](https://gitlab.archlinux.org/archlinux/packaging/packages/zstd/-/tree/1.6.0-2) | Arch zstd 1.6.0-2 (tag lookup failed); BSD route chosen, no GPL source duty |

Not in the table because not GPL/LGPL-derived duties: permissive libraries (see INVENTORY.tsv). Components listed with an
`OR` choice (cairo, glycin, nettle, libidn2, libunistring, dbus, mbedtls3) still need the choice recorded in the release
notes; the table lists them because a GPL/LGPL option exists.

Additional first-party and bundled items:

| Item | Version / pin | Source plan |
| --- | --- | --- |
| Shadowless (Rust: shadowless-app, -core, -overlay; AppRun; scripts) | release commit (preview ee8e6c6) | `git archive` of the release tag + `Cargo.lock` + `cargo vendor` closure (414 third-party crates; Slint 1.19.1 under GPL-3.0) + toolchain pin (rustc 1.99.1 per BUILD.txt) + `tools/release/linux/build-release.sh` |
| GPU Screen Recorder fork (GPL-3.0-only) | upstream 6.2.1 `663efa8d52ec9c4914d521be82f67769a456fdc7` + 29 patches | `engines/gsr/{UPSTREAM,build.sh,patches/}` + shipped `gsr-source.tar.gz` (patched tree `6addaec99ce32443c85fe3f4c58cecebb5d323aa`); build with `build.sh` (meson, `-Dcapabilities=false -Dsystemd=false -Dnvidia_suspend_fix=false`); vendored headers `external/` carry their own licences (NvFBC, nvEncodeAPI, sj, stb) |
| AppImage type2 runtime (MIT, LGPL-2.1 libfuse, others) | runtime sha256 `617aa77314d57c8b...` | tarballs preserved in the 0.3 tree `third-party/linux/appimage-runtime/upstream` (fuse 3.15.0, squashfuse 0.5.2, musl 1.2.5, zlib 1.3.2, zstd 1.5.6, mimalloc 2.1.7, type2-runtime fedfad51); verify they correspond to the runtime hash |
| linuxdeploy / appimagetool | hashes in `BUNDLE_MANIFEST.txt` | packaging tools, not shipped inside the image; cite for reproducibility only |

## Proposed bundle layout (`shadowless-0.4.0-linux-corresponding-source/`)

```
README.txt                      what this is, how to rebuild, how long the offer is valid
WRITTEN-OFFER.txt               text of the written offer (legal to review); contact + URL
MANIFEST.tsv                    component, version, licence, source file, sha256, URL, origin(arch|cachyos|upstream)
SHA256SUMS.txt                  covers every file below; signed (detached) with the release key
appimage/Shadowless-0.4.0-linux-x86_64.AppImage.sha256   hash of the binary this source corresponds to
shadowless/                     git-archive of the release tag, Cargo.lock, vendor/ (cargo vendor), build scripts
engine/gsr/                     gsr-source.tar.gz, UPSTREAM, build.sh, patches/, PATCHED-TREE.txt (6addaec9...)
distro/<pkgbase>-<ver>/         PKGBUILD, .SRCINFO, local patches, .PKGINFO, .BUILDINFO, source tarball or git-archive at the
                                pinned commit, upstream signature files; one dir per pkgbase (about 100 for the closure)
appimage-runtime/               fuse, squashfuse, musl, zlib, zstd, mimalloc, type2-runtime sources
licenses/                       copy of licenses/linux/0.4 (notices) and the GNU texts
build/                          Dockerfile or devtools chroot recipe, exact commands, toolchain versions
```

Size note: do not clone full histories. Use `git archive` at the pinned commit or the release tarball; the FFmpeg,
mpv, glib, systemd, gcc and util-linux trees dominate (hundreds of MB each unpacked). Estimate only after the first run.

## Script outline: `tools/release/linux/assemble-source-bundle.sh` (not written yet)

```
inputs: INVENTORY.tsv, extracted AppDir (or the AppImage), release tag, output dir
1. parse INVENTORY.tsv -> unique (component, version, licence); keep rows whose licence matches GPL|LGPL|MPL|CDDL|EPL
   (MPL source availability applies to the MPL files too); also keep everything statically linked or copied (Rust crates).
2. for each Arch package: read /var/lib/pacman/local/<pkg>-<ver>/desc (%BASE%), find the cached package file
   (/var/cache/pacman/pkg/<pkg>-<ver>-<arch>.pkg.tar.zst), extract .PKGINFO and .BUILDINFO into distro/<base>-<ver>/,
   record sha256 of the package file (binary identity) in MANIFEST.tsv.
3. fetch the packaging recipe: first the CachyOS recipe for repo cachyos-*-v3 (source location still to be confirmed with the
   distro), else the Arch repo tag <pkgver>-<pkgrel without the .N rebuild suffix> at
   https://gitlab.archlinux.org/archlinux/packaging/packages/<base>.git ; compare sha256(PKGBUILD) with
   .BUILDINFO pkgbuild_sha256sum; if they differ and the CachyOS recipe is missing -> FAIL the run (do not ship a guess).
4. resolve sources from `makepkg --printsrcinfo`: for git+URL#tag/commit use `git archive` of the pinned commit (verify the
   commit hash); for tarballs download, verify the sha256 given in the PKGBUILD, and the .sig where present; copy local patches.
5. engine: run engines/gsr/build.sh --no-build --source-tarball and compare the tree hash with the one recorded in the release
   notes (6addaec9...); copy UPSTREAM, patches, build.sh.
6. shadowless: git archive <release tag>; cargo vendor --locked for apps/shadowless-app, apps/overlay-layer and the workspace;
   copy Cargo.lock files and rust-toolchain pin.
7. appimage-runtime: copy the upstream tarballs; verify their hashes against the 0.3 tree manifest.
8. write MANIFEST.tsv, SHA256SUMS.txt, README.txt, WRITTEN-OFFER.txt (text supplied by legal), then
   pack: tar --sort=name --mtime=@<release epoch> --owner=0 --group=0 | zstd -19 (reproducible), sha256, sign.
9. self-check: every INVENTORY component is present in MANIFEST.tsv or explicitly waived in waivers.tsv with a reason; no network
   access to private paths; no absolute home paths in the archive.
Exit non-zero on any missing source or hash mismatch. Never uploads.
```

## Option B (preferred for a public release)

Build the library closure ourselves from Arch source packages inside a pinned clean chroot (or Arch Linux Archive snapshot date),
bundle those binaries, and archive exactly the sources of that build with `makepkg --allsource` output. Advantage: the
source bundle then matches the shipped bytes by construction and BUILDINFO is ours. Cost: a rebuild of about 100 packages and
a new compatibility test; decide with the owner.

## LGPL replaceability

LGPL libraries ship as separate `.so` files inside the squashfs. A recipient can unpack the image with
`--appimage-extract`, replace a library, and repack with appimagetool; state this in README.txt. The static-Rust parts
(Slint, crates) are GPL/MPL/permissive, no LGPL relink duty was identified; legal to confirm.

## Open items that block building the bundle

* CachyOS recipe location for the `-v3` packages (or adopt Option B).
* Exact FFmpeg 9.1 external-library closure (host `ffmpeg -version` configuration: `--enable-gpl --enable-version3 --enable-libx264 --enable-libx265
  --enable-libxvid --enable-libvidstab --enable-librubberband --enable-libdvdnav --enable-libdvdread ...`, about 70 external libraries):
  take the list from the package `.BUILDINFO` / `ffmpeg -version`, and make sure every linked library is in MANIFEST.tsv.
* libgomp: the GCC snapshot recipe (Arch `gcc` PKGBUILD for 16.2.1+r501+g4c5507b1d4e9-1) must be fetched by commit; the
  tag lookup in the Arch repo failed during this audit. Same for xz 5.8.5-2 and zstd 1.6.0-2 (their GPL parts are tools not shipped).
* Binary-to-source proof for the engine (rebuild and compare, or record the tree hash in BUILD.txt at build time).
