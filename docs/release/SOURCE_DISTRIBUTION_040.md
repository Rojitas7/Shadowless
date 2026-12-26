# Shadowless 0.4.0 source distribution

2026-12-13. Release engineering record for Linux RC14 and Windows
Portable/Setup from private CI run 49093747705, with historical evidence.
**Publication gate remains open.**
[Source pins and payload mappings](source-pins-040.tsv) identify the evidence, its
scope and unresolved inputs. **CONFIRMED** applies to the evidence named in a
row. **UNRESOLVED** marks missing build inputs, archive delivery or binary
identity evidence. **LEGAL-QUESTION** marks matters requiring review of the
applicable licence route and distribution terms.

The ledger has **1,459 CONFIRMED**, **225 UNRESOLVED** and **1 LEGAL-QUESTION**
rows (1,685 total). The Windows Portable review for run 49093747705 confirmed
45 payload rows against the source archive manifest (35 existing hashes and
10 new hashes) and pinned the existing archive output. Windows has 197 open
payload rows (189 hashed files awaiting archive source and eight unshipped
paths), plus four source gaps. Of 830 shipped members, 585 have no Windows
pin. The checker lists those paths with
`python3 -I tools/release/source/check_windows_inventory.py <SHA256SUMS.txt>`.

## Release source archive pins

The platform supplements each carry the Git archive of the revision used
by their build, at the archive root. Windows used the sanitized CI mirror,
whose tree keeps a strict subset of the Linux release tree plus small
sanitized documentation files. `tools/release/source/repin_release.py`
updates these rows and the first-party payload digests from the shipped
files. It refuses unreviewed third-party changes.

| Platform build | Project archive | Commit | SHA-256 |
| --- | --- | --- | --- |
| Linux RC14, `rel/0.4.0-preview` | `shadowless-ef86337.tar` | `ef86337bbfd9a499dd46d9f9512c1f5e47811519` | `e5314209c560e877bfff375c30831bec2a34baedd656c7e682b71676a8fe7a23` |
| Windows run 49093747705 (mirror of `96c261a`) | `shadowless-7dabf52.tar` | `7dabf523ddc61eca665d80a4977ec83f4918ceb6` | `e0ebd3de139054ba85ccbda9b9548d9aefd2274f49493ed098b7df64174bcd11` |

Assembled offline on 2026-12-13 (staged in `release-staging/0.4.0/source/`):

| Archive | Bytes | SHA-256 |
| --- | --- | --- |
| `Shadowless-0.4.0-source-common.tar.gz` (licence texts, patched GSR source `82f13e14`) | 499054 | `9db0655285cb22a9ed536853bed7bb560d4f5abab6f4d7d236630190b75e2d07` |
| `Shadowless-0.4.0-source-linux.tar.gz` | 486728962 | `6bef845672a4dd2a901d112314652fff67c8bde8704b9e183faf94cbb9c410fe` |
| `Shadowless-0.4.0-source-windows.tar.gz` | 2444660831 | `ed7974111e8c52eaf7b6f7607cb89e1f14b6011859f3855dbf205bb46af805f4` |

The RC13-era archives carried the RC12 (`18e7636`) and run 13 (`654670f`)
project trees. That packaging defect is corrected above; those archives were
deleted.

The assembler accepts `project` inputs in either platform supplement.
Shared licence texts and patched GSR source stay in the common inputs.
Linux assembly and the updated common archive remain pending. Windows
offline assembly succeeded in temporary staging.
See [offline assembly](#source-assembly) and the
[Windows FFmpeg inputs](#windows-ffmpeg-source-inputs).

### Historical RC11 source assembly

The earlier common archive was assembled and verified in temporary staging.
The requested destination, `~/.local/share/dev-artifacts/shadowless/source-040/out/`,
and the extraction scratch directory were read-only in that assembly
environment. Direct upstream requests also failed DNS resolution.

| Historical archive | Bytes | SHA-256 | Status |
| --- | ---: | --- | --- |
| `Shadowless-0.4.0-source-common.tar.gz` | 39,233,235 | `c202066010d5360d08d4d0adbfffab77f4ffb0906cc0813acce2a5e3a3f0fa02` | CONFIRMED historical staged bytes. |

That historical archive contains `shadowless-d68d30e.tar`, a Git archive of
`d68d30e52b6baf18bca059abff4684f1d43c75a8`, four licence texts and the
patched GSR source. RC11 was built at
`b295381ac21b4f6db4a3b196775cc20d5349636f`. Only two release documents
differ between these commits. The historical archive carries the full tracked
tree, which includes historical executables under `dist/`. Review those
entries before public source delivery. The Rust vendor closure and build
rehydration are separate release gaps.

### Historical RC11 Linux correspondence

- RC11 AppImage SHA-256 is
  `aec31ad258bd2ee3350ca1016dad215a188b14807d901f50937d54c323a098a5`
  (114,407,928 bytes). 7-Zip streamed the SquashFS members to memory because
  the requested scratch directory could not be created. The embedded
  inventory is byte-identical to the tracked 237-row inventory. Across 681
  file/symlink entries there are 183 regular ELF files, all inventoried,
  and zero `NOTICE-FALLBACK.txt` files.
- **75 ELF libraries from 58 distro packages** matched their prior RC10
  member hashes and the installed package versions. This set covers the 54
  GPL/LGPL package candidates, three MPL packages and Berkeley DB. The
  **66 closure-simulation rows** also match the RC11 inventory and installed
  versions. Of those, 43 reuse the RC10 cache comparisons and 23 were
  checked against the cached package members by GNU build ID and `.text`
  SHA-256. The simulation still describes a proposed rebuild. All of these
  ELF files are present in RC11.
- The two sets cover **98 ELF paths and 77 packages**. Each mapping records
  the RC11 manifest hash, the package and version from `pacman -Qo`, and
  the pkgbase from the local pacman database and cached `.BUILDINFO`.
  `libpulsecommon-17.0.so` came from `/usr/lib/pulseaudio/` before packaging
  flattened it into `usr/lib/`. The ledger's source URLs point to pinned
  recipe revisions or to Arch source archives outside the set of URLs that
  returned HTTP 404 in the prefetch run.
  Existing recipe rows record any transforms needed to match CachyOS
  `.BUILDINFO`. For closure-only packages lacking recipe rows, the mappings
  carry the expected installed PKGBUILD hash for comparison.
- **CONFIRMED** on these mappings covers package ownership and RC11
  identity. The Linux source archive remains pending. The pins include
  11 detached signatures verified against their recipes' `validpgpkeys`
  and two install scripts pinned by trust on first use (TOFU) from the Arch
  packaging tags. Complete the recipe-tree and auxiliary-input audit before
  using the downloaded sources for delivery.
- The five additional in-scope ELF files map to the historical common archive. They
  are the three first-party Rust executables, the first-party input setup
  helper and GSR. The regenerated GSR tarball matches the RC11 embedded
  tarball and the build record SHA-256
  `acd859b70eededfecc97b2aec1972738af526ae523cdcbe4c839cc5736bfbcca`
  at patched tree `6addaec99ce32443c85fe3f4c58cecebb5d323aa`. RC13 adds patch 0414
  (excluded-app silence): tree `2555c9442cb140e9f69dcd191822ef4e4f4873d6`, tarball
  `20e35517719412efe73f259c979757b0b5ec7ae3f561cbb4e01f984594fdb1b7`, regenerated twice byte-identically. RC14 adds patches 0415 (excluded apps never enter the PC remainder past the stem cap) and 0416 (the remainder track stays audible; 0414 had silenced it): tree `33c24447ae04e3774ccf9a67f5d0763a3a2fc4dd`, tarball `82f13e14200d69786e7d9a7e3800066c703dc5412d84f641bf90b503e14098da`, engine binary `99f66d90e15de0d3dd2104e889096959d2855c80769c0ac72beebe9cd8b8fb07`, both regenerated byte-identically by two independent builds. Berkeley DB is no longer bundled
  (owner decision 5); its 16 pin rows were removed.
- The AppImage runtime is an additional LGPL-bearing ELF prefix. Its
  normalized bytes match the earlier pinned runtime after clearing the
  16-byte digest field. The runtime source archive, libfuse 3.15.0,
  squashfuse 0.5.2 and `mount.c.diff` are pinned by SHA-256. See the
  [recovered upstream build inputs](#appimage-runtime-build-evidence).

| RC11 ELF with a newly verified PKGBUILD | Cached package version | Recipe evidence |
| --- | --- | --- |
| `usr/lib/libgomp.so.1` | `16.2.1+r501+g4c5507b1d4e9-1` | CachyOS `toolchain/gcc` at `83d2ee9e45e6`. The recovered Arch patch and both previously verified patches match the recipe checksums. |
| `usr/lib/liblz4.so.1` | `1:1.11.1-3` | CachyOS `lz4` at `d08500f74306`. The XXH32 patch matches its recipe checksum. |
| `usr/lib/liblzma.so.5` | `5.8.5-2` | CachyOS `xz` at `8d002d34cf27`. The PGO patch matches its recipe checksum. |
| `usr/lib/libzstd.so.1` | `1.6.0-2` | CachyOS `zstd/zstd-pgo` at `38859400ebaa`. |
| `usr/lib/libdb-5.3.so` | `5.3.28-7.1` | Arch `ef842314637f` with `pkgrel=7.1`. Eight patches match the reconstructed recipe's BLAKE2b checksums. The packaging permission notice is pinned separately. Berkeley DB's Sleepycat obligations remain open. |

All five PKGBUILD SHA-256 values match the installed `.BUILDINFO` records.
The ledger pins recipe files individually and records byte provenance from
`source-040/recipes/FINDINGS.md` and `source-040/prefetch/FINDINGS.md`.
Licence scope for the shipped lz4, xz and zstd libraries remains open.

### Linux prefetch and open inputs

- `source-040/prefetch/FINDINGS.md` item 5 and `git-sources.tsv` pin six
  staged Git archives. The `gvdb`, glycin `test-images`, `libudfread` and
  `mbedtls-framework` commits come from their parent gitlinks. The x264
  commit comes from the PKGBUILD. The libasyncns commit comes from the bare
  repository inside Arch's official libasyncns source package. The staged
  Git archives have directory prefixes. The assembler uses their exact
  bytes via `--local-tree`.
- `source-040/prefetch/FINDINGS.md` item 6 and `fetched-linux.tsv` record
  six downloads that match their recipe digests. These cover the Berkeley
  DB, GCC, lz4 and zstd archives plus the GCC `c89` and `c99` inputs. The
  zstd detached signature was verified against the recipe's `validpgpkeys`.
- The same run recorded 68 Arch source archive URLs returning HTTP 404
  across 128 mapping rows. Where a recipe row exists, the mapping points
  to its pinned Arch packaging tree and uses the recipe's source-input
  rows. The 23 mappings without a recipe row have blank URLs.

#### Arch packaging trees

The [packaging-tree audit](packaging-tree-evidence-040.tsv) covers 53 valid
Arch Git archives. Each tar SHA-256 matched `trees.tsv`, and each embedded
Git archive commit matched the manifest. The archived PKGBUILDs match the
Linux recipe pins after the recorded rebuild transforms, where applicable.
No duplicate manifest lines were present.

The audit compared `.SRCINFO` with the PKGBUILD as text. All 53 trees agree
on `pkgver` and `pkgrel`. All 48 local entries in the source arrays matched
every declared SHA-256, SHA-512 or BLAKE2b checksum in both files. The audit
lists members relative to the tar's `<pkgbase>-<ref>/` directory, including
keys, 19 pacman hooks and two install scripts. The Git source references and
four submodule declarations come from the recipe text. Separate gitlink
pins are identified where applicable. No PKGBUILD or tree script was run.

The db5.3 tree was re-fetched at `ef842314637f28c5ae1a5e803ad3799965c0f27e`
(the first prefetch was empty after a failed tag lookup). Its `.SRCINFO`
agrees with the PKGBUILD (5.3.28-7), it has no install script or hook,
and all eight patches match its BLAKE2b sums. The separately staged PKGBUILD
matches the RC11 `pkgrel=7.1` pin, and its eight local patches match the
recipe's BLAKE2b checksums. Reversing the release change to `pkgrel=7`
reproduces the pinned Arch PKGBUILD digest.

#### Recovered xz and GCC inputs

- Opus recovered the exact `xz.tar` bytes with
  `git clone --mirror https://github.com/tukaani-project/xz` and, from
  the bare mirror,
  `git -c core.abbrev=no archive --worktree-attributes --format tar v5.8.5`.
  The bare mirror bypasses the in-tree `export-ignore` attributes. The
  resulting 7,905,280-byte tar matches the CachyOS xz 5.8.5-2 and Arch
  xz 5.8.5-1 recipe checksums. SHA-256 is
  `b7d5dc9f000430b5ec5efcfb87bea123edf5fb19bfbf7bcb6cf3f63ea6094cfc`
  and SHA-512 is
  `2b728f2b14ce5d023935b52fcf855bafbde639832a63a1f1eb9eafcbf27293bf6d8cc743618065a51054590bffb0c114399947e251c4f1cb24773264cb459f91`.
  The tag signature returned
  `GOODSIG` and `VALIDSIG` for Lasse Collin's fingerprint
  `3690C240CE51B4670D30AD1C38EE757D69184620`, matching the recipe's
  `validpgpkeys`.
- CachyOS GCC's `gcc-16-52cd02606b90.patch` matches the bytes of Arch's
  `tune_branch_prediction_cost.patch` at tag `16.2.1+r23+gd564253eb6c8-1`
  (commit `13b07516f792b0b11ef818300f9d7a9341f31b5b`). Its SHA-256,
  `838e14d4ef76079107a5373316598025915eaf747a10522ec9f8842125ca9a8e`,
  matches CachyOS PKGBUILD line 88. CachyOS renamed the input. Its Git
  copy, SHA-256 starting with `09c0fcfb`, is a different format-patch of
  upstream commit `52cd0260`. The staged Arch packaging tree is
  `prefetch/libgomp-arch/gcc-packaging-16.2.1+r23+gd564253eb6c8-1.tar`,
  SHA-256 `4124b9e876e72d4b364a8800fc999cbe7f456ce49c122d5a04b9ec5002b89b53`.
  [Arch patch at the pinned tag](https://gitlab.archlinux.org/archlinux/packaging/packages/gcc/-/raw/16.2.1+r23+gd564253eb6c8-1/tune_branch_prediction_cost.patch).

#### AppImage runtime build evidence

The shipped `runtime-x86_64` input, SHA-256
`617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46`,
matches the upstream `artifacts x86_64` artifact byte for byte. Push run
`39320578745` at `fedfad51` used the Docker path in `scripts/docker` in
job `118293253809`, `build (x86_64, ubuntu-24.04)`.
[Run](https://github.com/AppImage/type2-runtime/actions/runs/39320578745).
[Job](https://github.com/AppImage/type2-runtime/actions/runs/39320578745/job/118293253809).

The job used
`docker.io/library/alpine:3.21@sha256:ce64758a109eb420d874a118f87920e625e12d3634e03b4a5573fd9f6e5d3507`.
The pinned `apk-installed.tsv` records 135 exact package versions, including
static build inputs `musl-dev 1.2.5-r11`, `zlib-static 1.3.2-r1`,
`zstd-static 1.5.6-r2`, and `mimalloc2-dev 2.1.7-r0`, plus the
`clang19 19.1.4-r0` compiler. The build used the pinned libfuse 3.15.0
and squashfuse 0.5.2 tarballs and applied `mount.c.diff` to libfuse. The
inventory, job log and `SHA256SUMS` are pinned under
`appimage-runtime/upstream-ci-39320578745/` in the local prefetch tree.

Libfuse (LGPL-2.1) is the only copyleft library statically linked into the
runtime. Musl, zlib, zstd, mimalloc and squashfuse have permissive terms.
The recipient relink path uses runtime source `fedfad5` and
`build-with-docker.sh` with the pinned Alpine image digest. The path
remains untested locally because the build host lacks a container runtime.

### Windows correspondence

The Windows payload SHA-256 values are in `digest`. The Portable review
recorded one row per shipped EXE/DLL matched by the reviewed patterns.
Each row points to a Windows source archive member or records the remaining
source evidence needed. The OBS and shinchiro pins
include 27 and 88 source inputs, respectively. Twenty-four shinchiro inputs
require the exact preserved archives from the prior evidence collection.
The standalone FFmpeg build recipe is pinned. Its complete linked source
closure and applicable relink materials remain UNRESOLVED.

## Historical Linux RC10 evidence

- Inspected the clean `994374ed13b260768ca9238ac932178e6d22bb34` AppImage,
  SHA-256 `0a752386c4c9173dbeedea131eea3a94a6aa3ec009107873a71e48868a14d2a0`.
  Its 616 extracted files include all 235 non-prefix inventory paths. The
  remaining 381 files are notices and notice metadata. The in-image inventory
  differs from the current repository's inventory. **RC10 still has 51
  `NOTICE-FALLBACK.txt` files**. Repackage from the final audited notice tree and
  verify its contents against the candidate bytes.
- The audit covers **54 distro packages** (53 with a GPL/LGPL inventory
  field plus `mbedtls3` for its GPL alternative), and `srt`, `zeromq` and
  `uchardet` under their inventory MPL labels. `uchardet` also offers GPL/LGPL
  options. This is a package-level set. The shipped libraries from lz4, xz
  and zstd have narrower licence evidence than their package metadata.
- All 57 installed versions match the inventory. Their matching cache archives
  yielded `.PKGINFO` and `.BUILDINFO` and the TSV records their digests. For
  **74 shipped ELF libraries** the cached member and AppImage member have the
  same GNU build ID and SHA-256 of `.text`. The file digests differ, consistent
  with post-build ELF rewriting. The same comparison also matched the extra
  Sleepycat library, Berkeley DB. `pacman -Qi` and the local database establish
  installed version and architecture. Read the actual `.BUILDINFO` from each
  cached archive with `bsdtar -xOf "$archive" .BUILDINFO`.
- **50 of 54** have exact PKGBUILD bytes recoverable from an Arch tag (53 of
  57 with MPL-labelled packages). Across the 57, 50 match after substituting
  only the installed `pkgrel`, `libraw1394` matches with that substitution
  and removal of the final LF, and `graphite` and `systemd-libs` match the
  original bytes. This includes FFmpeg, mpv and x264. The mismatches reported
  in the earlier audit for those three are accounted for by the release
  suffix. The [CachyOS FFmpeg package entry](https://packages.cachyos.org/package/cachyos-extra-v3/x86_64_v3/ffmpeg)
  independently points to Arch tag `2-9.1-2` and lists the same package SHA-256.
  The recovered bytes establish recipe equivalence. Separate CachyOS commits
  and exact makepkg environment settings were not established for these rebuilds.
- The four CachyOS recipes for libgomp, lz4, xz and zstd were still open at
  the time of the RC10 audit. The RC11 evidence above records the exact
  revisions and remaining inputs.
- The RC10 audit recorded recipe checksums and called for full packaging
  trees to verify patches, hooks, install scripts and nested sources. The
  RC11 packaging-tree audit above records those checks on the available
  trees. The prior libasyncns 0.8 tarball supplied notice text. The Linux
  archive pins the commit named by the libasyncns recipe.
- The GSR source tarball inside RC10 is
  `58716ff4bc90f4d582db8334e97fdd97e9923b606876cba365c83b8bb7d8ccba`, also
  present beside the clean engine build. The shipped `SOURCE.txt` lists the
  earlier tar digest. The RC10 tar yields Git tree
  `6addaec99ce32443c85fe3f4c58cecebb5d323aa`, and all 29 bundled patches
  compare equal to `engines/gsr/patches/`. The bundled binary matches the
  clean build binary by SHA-256. Record that build's tree and regenerate the
  checksum notice for the final image. See [clean build evidence](BUILD_INTEGRITY_040.md).
- The 944,632-byte AppImage prefix reports runtime commit
  `fedfad51acc2860b2916a1eef32ba4a500ff31ef` (abbreviated `fedfad5`).
  Zeroing only its 16-byte `.digest_md5` at `0xe3900` reproduces
  `617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46`,
  the packaging input hash. Upstream pins libfuse 3.15.0 plus
  `mount.c.diff` and squashfuse 0.5.2. The
  [recovered CI evidence](#appimage-runtime-build-evidence) identifies
  the Alpine image digest and static dependencies for this runtime.
  [Runtime commit](https://github.com/AppImage/type2-runtime/commit/fedfad5),
  [dependency recipe](https://raw.githubusercontent.com/AppImage/type2-runtime/fedfad5/scripts/common/install-dependencies.sh),
  [Dockerfile](https://raw.githubusercontent.com/AppImage/type2-runtime/fedfad5/scripts/docker/Dockerfile).

## Smaller Linux library closure

`ldd` with the extracted `usr/lib` as `LD_LIBRARY_PATH` resolves 178 bundled
libraries for the app, 145 for GSR, five for overlay and zero each for Core
and the input setup helper, with zero missing entries on this build host.
`readelf -d` identifies the direct
edges. The app links `libmpv.so.2`, and the GSR binary links libavcodec,
libavformat, libavutil, libavfilter and libswresample directly.
Host intermediaries still load bundled libraries. For example, JACK loads
`libdb-5.3.so`, HarfBuzz loads Graphite, and libxcb loads Xau and Xdmcp.
This is loader resolution evidence. Feature-specific `dlopen` calls and
other host environments need runtime validation.

In RC12, no bundled ELF declares `DT_NEEDED` for `libdb-5.3.so`.
`libavdevice.so.63` and `libmpv.so.2` need `libjack.so.0`, which is
host-provided. The bundled Berkeley DB library serves only the host JACK
library in the observed dependency graph. Its Sleepycat distribution scope
remains an owner decision.

[The packager](../../linux/packaging/build_appimage.py) calls linuxdeploy
with `--deploy-deps-only` on AppDir's `usr`. It also copies and rewrites
absolute `DT_NEEDED` entries such as mpv's mujs dependency. An exclude
list for ELF requirements would shift resolution to the host or cause load
failure. Build local-file-focused shared FFmpeg and libmpv from pinned sources,
stage their binaries together, then let linuxdeploy compute the new closure.
Restrict automatic feature detection and compare the new direct and transitive
edges to the intended feature policy.

| Rebuild change | Observed cause and expected licence impact when the new payload omits the files |
| --- | --- |
| Disable optical disc support in both media builds. Disable FFmpeg libbluray/libdvdnav/libdvdread and mpv Blu-ray, DVD and CDDA. | Six DSOs. Removes libbluray LGPL and the GPL libdvdnav, libdvdread, libcdio and libcdio-paranoia obligations for the new payload. |
| Disable FFmpeg IEC 61883 input (and confirm 1394 inputs off). | libavdevice brings in four DSOs from libavc1394, libiec61883 and libraw1394. Removes their GPL/LGPL source and applicable relink obligations. |
| Disable FFmpeg libx265, libxvid and libvidstab. | Three GPL libraries. Keep native HEVC/MPEG-4 decode and the H.264 libx264 encoder used by GSR's CPU mode. The host FFmpeg's Quick Editor encoder selection is a separate path. |
| Disable FFmpeg network and libcurl, GnuTLS, libssh, SRT, RIST and ZeroMQ. Disable mpv curl and Sixel. | GnuTLS also comes through ZeroMQ and curl through Sixel. Removing all incoming paths drops LGPL/GPL GnuTLS, libssh, libidn2, libunistring, libtasn1, nettle and libpgm, MPL-2.0 SRT/ZeroMQ, and associated permissive notices where the graph confirms they disappear. |
| Disable JACK in FFmpeg and mpv. Keep PipeWire and the existing supported audio paths. | Host libjack's Berkeley DB edge disappears from the observed graph. Removes the bundled Sleepycat library if no other path reaches it. Until removal, include DB's exact source and identify accompanying software invoking it. [Sleepycat terms](https://spdx.org/licenses/Sleepycat.html). |
| Evaluate separately after local playback parity: disable mpv OpenAL, SDL and sndio, and disable Rubber Band in both builds and bs2b in FFmpeg. | Up to nine DSOs, including OpenAL LGPL and Rubber Band/FFTW GPL. Preserve pitch behaviour at non-default speeds and check the audio backend override before deciding. |
| Evaluate disabling FFmpeg librsvg if supported media does not need SVG decode. | Six DSOs in isolation, covering librsvg, Pango, libthai and libdatrie, plus shared dependencies when cuts combine. |

The first five groups model **44 of 178 DSOs removed** (48,223,916
uncompressed bytes). Adding the two evaluation groups models **66 removed**
(69,317,778 bytes). The TSV has a row per out-of-closure DSO with its inventory
licence. Counts simulate deleting incoming edges from the observed host-aware
`DT_NEEDED` graph. They are neither measured AppImage savings nor a licence
decision for remaining artefacts. In particular, retaining x264 keeps the
FFmpeg build on the GPL route, and LGPL objects that still ship retain their
source and relink obligations. Preserve playback and editor local formats,
native and hardware decode, libmpv OpenGL rendering, GSR PipeWire/portal
capture, CPU fallback, NVENC/VAAPI/Vulkan and host tool isolation.
Test on clean Arch and CachyOS with the supported GPU paths, including clips
with multiple audio tracks, speed changes, seeking, thumbnail/export,
record/replay, and the loader trace for each new image. Check whether x86-64-v3
is compatible with the stated CPU baseline before adopting those builds.

## Windows payload provenance

The TSV maps every required and allowed EXE/DLL pattern in
[the package manifest](../../tools/release/windows/package-manifest.json).
The complete 0.4.0 payload member inventory remains unverified. Expand each wildcard
and verify copied members with SHA-256 on first packaging. For a signed Setup
package, also check the installed payload and preserve pre-signing identity.
The two standalone FFmpeg archive digests independently match the published
[autobuild asset digests](https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/expanded_assets/autobuild-2026-12-07-13-42).
The shinchiro development archive hash also matches the
[upstream asset digest](https://github.com/shinchiro/mpv-winbuild-cmake/releases/expanded_assets/20261111).

| Payload family | Confirmed source pins and remaining checks |
| --- | --- |
| OBS 32.2.2 | Official source tag at `ba2f32bdf791005443988a4955e963663e16b1ed`. The OBS ledger maps 34 native files from the historical build and links 27 dependency source archives and 15 recipe patches. Root and EngineHost `obs.dll` should match each other. Include w32-pthreads from OBS `deps/w32-pthreads` and OBS's built-in sources/headers. [OBS release](https://github.com/obsproject/obs-studio/releases/tag/32.2.2), [source and binary provenance](../../licenses/third-party/obs/BUILD_PROVENANCE.json). |
| OBS FFmpeg and other dependency DLLs | obs-deps `2026-07-15` at `8683107a02300923abe4f293920f4b5edc8cb624`. FFmpeg 8.1.2 at `38b88335f99e76ed89ff3c93f877fdefce736c13`. The recorded recipe enables GPL, version3 and libx264. Use the GPL-3 build route pending actual config capture. x264 r3106 at `eaa68fad9e5d201d42fde51665f2d137ae96baf0`; libcurl, librist, SRT and zlib also have hashes and source pins in the TSV. Check nested TLS/cJSON, encoder SDK headers and MSVC build controls. [OBS deps FFmpeg recipe](https://github.com/obsproject/obs-deps/blob/2026-07-15/deps.ffmpeg/99-ffmpeg.ps1#L641-L712). |
| shinchiro `libmpv-2.dll` | Development archive release `20261111`, mpv `bcde6b93cca4d128d84e1a60d1a6db2cd81c889e`, embedded FFmpeg `cd4e96eb314630788b7ff2f9820c395788c023e2`, builder `bda10a2816ce9908d419b3f4b564227330457e76`. The 88-input source manifest covers this GPL build. The same-workflow `mpv.pdb` corroborates 5,853 references across 69 packages. The DLL's matching PDB is unavailable. Preserve the archived build controls, logs and sources, confirm the candidate DLL hash, and review the full static closure and DVD CSS. [Build run](https://github.com/shinchiro/mpv-winbuild-cmake/actions/runs/42927840447), [source manifest](../../licenses/third-party/mpv/SOURCE_MANIFEST.json). |
| Standalone FFmpeg | Shared `n9.1-12-g79619c55e3`, FFmpeg `79619c55e3882426a7e511c5e41186c4ba3b2e12`, builder `451e14d68f79cb7aa7916ff7f50961fc306ffb1f`. The shared configuration matches the build job's configure command and indicates LGPL-3.0-or-later for FFmpeg. The 0.4.0 package requires the provenance record alongside the standalone FFmpeg notices so recipients can trace this build's inputs. [Build provenance](../../licenses/third-party/ffmpeg/BUILD_PROVENANCE-0.4.0.json), [asset lock](../../tools/deps/ffmpeg.lock.json). |
| Self-contained .NET 10.0.15 | **CONFIRMED** for source availability and license text. The MIT-licensed runtime source is available at `dotnet/runtime` tag `v10.0.15`, commit `a3788b714954`. Both upstream notice files are preserved byte-for-byte. The exact native and managed runtime-pack digests, member hashes and independently resolved NuGets remain **UNRESOLVED**. [Runtime source](https://github.com/dotnet/runtime/tree/v10.0.15), [staged notice texts](../../licenses/third-party/windows/README.md). |
| MsQuic | The pinned .NET third-party notices identify Microsoft's MsQuic project and its MIT license. The exact version of `engine/msquic.dll` remains **UNRESOLVED** pending runtime-pack evidence. [MsQuic upstream](https://github.com/microsoft/msquic), [upstream runtime notices](../../licenses/third-party/windows/dotnet-runtime-10.0.15-THIRD-PARTY-NOTICES.TXT). |
| First-party and other vendor files | The project archive pins EngineHost, Engine, native ObsBridge and ProcessAudio to the Windows run 13 revision. Include the exact OBS SDK headers and Windows-target Rust crates. Capture the NAudio 2.3.0 package digests and the native DiaSymReader origin if shipped. See the [Visual C++ redistribution evidence](#visual-c-redistribution-evidence) for the app-local CRT. |

The [Windows notice map](../../tools/release/windows/notice-map.json) ties each
allowed or required manifest pattern to staged notices. The validator checks
presence for patterns used in a package. The Visual C++ and DiaSymReader
entries point to the packaged disclosures while the release-specific terms
and notices remain open.

### Visual C++ redistribution evidence

The staged Visual Studio 2022 Community licence at
`source-040/prefetch/windows-vcredist/vs2022-community-license.txt`
permits any number of an organization's users to develop and test
applications released under an OSI-approved licence. Section 4 permits
distribution of listed object code, and the Distributable List covers
`[VisualStudioFolder]\VC\redist`. The application must add significant
primary functionality, and distributors and external end users must agree
to terms at least as protective of the Distributable Code. The terms bar
Microsoft marks in app names or uses implying endorsement, redistribution
of pre-release components or runtimes, and making the source of Distributable
Code subject to an Excluded License. The applicable terms for the packages
remain an owner decision. [Visual Studio 2022 Distributable List](https://aka.ms/vs/17/redistribution).

The shipped x64 REDIST DLLs are version `14.44.35211.0`. The observed
SHA-256 prefixes are `0f885b50` for `msvcp140.dll`, `1f2d41c4` for
`vcruntime140_1.dll` and `d5e4d9a3` for `vcruntime140.dll`.
Authenticode blocks are present. Cryptographic verification on Windows
remains pending.

## Rust libseat evidence

Both published crates have `license = "MIT"` and an `authors` field naming
Poly in the original and normalized manifests. Both cached `.crate`
digests match the lockfiles. The original manifests correspond to
`00a7f14ae1cac8e475ec90bfdfb05884f53e1d0c` and
`cfc67eeb449b5a034a192a2fa8d23ca44d59832d`. No licence document or
copyright line was found in either published archive. The prior repository
audit records no licence file at those published revisions or at
`1d2a9cc4e665b23d4209ba336d3e041bc77521cd`. The public repository view
still lists no licence file and no open issue. Full licence history and a
separate public author statement were not recovered. The manifests are the
existing upstream MIT declarations. Preserve them verbatim and obtain the
actual notice or a rights-holder statement if distributing the crates.
The C library from seatd has its own notice.
[libseat manifest](https://raw.githubusercontent.com/PolyMeilex/libseat-rs/00a7f14ae1cac8e475ec90bfdfb05884f53e1d0c/Cargo.toml),
[libseat-sys manifest](https://raw.githubusercontent.com/PolyMeilex/libseat-rs/cfc67eeb449b5a034a192a2fa8d23ca44d59832d/libseat-sys/Cargo.toml),
[upstream repository](https://github.com/PolyMeilex/libseat-rs).

Production `cargo tree --offline --locked --target x86_64-unknown-linux-gnu
-e normal,build -i <crate>` returned no path for either crate in the app
(`layer,production`) or overlay-layer. No libseat dependency appeared in the
ELF loader trace. The app's normal tree also returned no paths for Skia or
`khronos_api`. Before narrowing the vendor archive, check build dependencies
and generated code as well. Resolve notices for any optional source included
in the source archive even when the corresponding code is absent from the
shipping binary.

## Windows FFmpeg source inputs

The pinned `windows/ffmpeg/FFmpeg-Builds-451e14d.tar` is a verified Git
archive of the recipe tree, including the AOM and ARIB STD-B24 patches
mounted in the image build. The file is stored under
`prefetch/windows-ffmpeg/FFmpeg-Builds-451e14d.tar`. The ledger uses each
recipe path and the corresponding cache mount log line. The upstream
cache filenames identify download commands by hash. [Upstream image build log](https://github.com/FFmpeg-Builds/FFmpeg-Builds/actions/runs/47817122517/job/146626237088).

The ledger records **95 acquired source archives** covering 90 stage
paths and five additional dependency paths. The 94 Git archives use
`git archive --format=tar --prefix=<archive stem>/ <pinned commit>` after
verifying each commit in its upstream clone. The two FreeType paths hold
identical tar bytes. The Vulkan loader reuses the Vulkan Headers stage
archive. LAME r7153 was exported over HTTPS WebDAV and archived
deterministically. The export does not preserve SVN properties such as
`svn:executable` and keywords. All 95 SHA-256 hashes and sizes are in the
ledger and the [build provenance](../../licenses/third-party/ffmpeg/BUILD_PROVENANCE-0.4.0.json).

The pinned rav1e and librsvg lockfiles account for **576 distinct
registry crate archives**, including 273 used by rav1e and 352 by
librsvg, with 49 shared. Each archive matched its lockfile SHA-256 in
`windows/ffmpeg/cargo-crates/crates.tsv` under the prefetch tree. The
ledger copies the licence expression from each crate's `Cargo.toml`.
The crate rows identify the standalone FFmpeg payload associated with
the pinned build inputs.

Ten nested requests still need exact resolution. Seven are submodule
requests from OpenSSL, nghttp3, libjxl, libplacebo, mbedTLS, GLib and
zimg. The other three are GLib's `proxy-libintl` wrap, shaderc's
`git-sync-deps` checkouts and Opus's `autogen.sh` inputs. The cached
crosstool-NG checkout, compiler and runtime sources and patches, and
Rust toolchain also remain open. The cached stage logs do not record the
`cc` version selected by `cargo update cc` for rav1e. `cc` is a
build-time helper. Final Windows package member hashes and the 9.1
component notices still require verification.

## Source assembly

The assembler consumes `archive_path` rows in the pins TSV. Each one has an
input checksum, origin, licence and binary mapping. The cache filename is
`<digest_algorithm>-<digest>`. `--local PLATFORM/ARCHIVE_PATH=FILE`
accepts already available bytes and verifies them against the same pin.
`--local-tree DIR` verifies files under `DIR` using their `archive_path`.
An explicit `--local` takes precedence. If a tree file is absent, the
assembler uses the cache or the configured acquisition method. With
`--offline`, acquisition is limited to local project inputs.
Arch Git tars use `packaging-trees/<pkgbase>-<ref>.tar` so that
`--local-tree "$evidence/prefetch"` resolves them directly. The audit TSV
uses a checksum-pinned `--local` override and is delivered as
`distro/packaging-tree-evidence.tsv`. The `project-file` acquisition method
requires a full commit that already contains the file.
The `git-source` method fetches the pinned ref and checks the uncompressed
`git archive` bytes using the makepkg archive convention. For transformed
PKGBUILDs the assembler verifies both the original and delivered checksums.
`cache-only` inputs name preserved or separately regenerated bytes that
the origin URL alone cannot reproduce. The archives have sorted members,
fixed tar ownership and timestamps, and a `MANIFEST.tsv` with SHA-256 for
each member. Any unpinned or unresolved input blocks its archive.

On a host with the evidence directory writable, regenerate the GSR tarball
from the committed engine build recipe using the cached upstream mirror,
then run the assembler from the repository root. The cache budget defaults
to 8 GB.

```bash
evidence="$HOME/.local/share/dev-artifacts/shadowless/source-040"
mkdir -p "$evidence"
GSR_UPSTREAM_URL="$(dirname "$evidence")/gsr-upstream.git" \
  bash engines/gsr/build.sh --work "$evidence/gsr-work" --no-build \
  --source-tarball "$evidence/gsr-source.tar.gz"
python3 -I tools/release/source/assemble-sources.py \
  --pins docs/release/source-pins-040.tsv --version 0.4.0 \
  --cache "$evidence/cache" --out "$evidence/out" \
  --local-tree "$evidence/prefetch" \
  --local "linux/distro/packaging-tree-evidence.tsv=docs/release/packaging-tree-evidence-040.tsv" \
  --local "common/engine/gsr-source.tar.gz=$evidence/gsr-source.tar.gz"
```

For offline use of the CachyOS exports, supply the confirmed individual
members with `--local` or place them under their pinned `archive_path` in
a local tree. Use the CachyOS GCC export for the PKGBUILD and the two
previously verified patches. Use the recovered Arch bytes for
`gcc-16-52cd02606b90.patch`.

Both platform runs passed pin preflight with the local prefetch tree and
cache. Linux stopped at `distro/acl/2.4.0-1.1/PKGBUILD`, which was absent
from both locations. Windows needed to stage a local project input and
stopped at the read-only cache. A Windows retry with a writable temporary
cache linked to the existing cached inputs produced
`Shadowless-0.4.0-source-windows.tar.gz` (2,444,589,722 bytes, SHA-256
`fc8e3dd324259c808a0f1c8c23d99dbf463382219720901e6022690f0812bda5`).
The temporary archive was removed after verification. Windows source
delivery still needs the open inputs and reviews listed above.

Use `--platform common` to build only the common archive while platform
assembly remains open. Run the offline tests with
`python3 -I -m unittest discover -s tools/release/source -p 'test_*.py'`.

### Publication requirements

1. Deliver the exact release tree, Captail attribution, licence texts,
   lockfiles and required offline vendored Rust sources with Cargo source
   replacement configuration. Include build and packaging scripts. If a
   platform uses a different source revision, include its distinct project
   archive and content hash in its supplement.
2. Complete the Linux package recipe trees, original sources, patches,
   metadata and config. Complete the AppImage runtime sources, patches,
   build and relink materials. Include all retained covered code, including MPL and DB.
   If an exact build input cannot be recovered, replace that binary with a
   validated build from archived source, and assign the resulting AppImage a
   fresh digest and inventory.
3. Deliver the Windows archive for Portable and Setup when both carry the
   same payload. Include the two separate Windows FFmpeg trees and the
   third one embedded in shinchiro's DLL. Include SDK headers, build
   controls, relink materials and package notices as applicable. A different
   Windows runtime or Store/static package needs its own manifest and source
   supplement plus a Store/legal decision before release.
4. Each supplement carries `README.txt`, `MANIFEST.tsv`, `SHA256SUMS.txt`,
   `licenses/` and an offline `build/` with commands and toolchain pins.
   List the common archive's exact filename and hash beside each supplement
   and next to each binary, and identify each platform's project archive and
   hash. The manifest maps binary and installed member
   hashes to editable source trees, patches, license routes, archive
   hashes and builders. Preserve third-party input bytes and signatures.
5. Build from a pinned devtools/Arch snapshot or Windows runner image, with
   exact compiler/SDK versions and dependency artefacts. Rehydrate the
   archived sources with no network, validate hashes and tag/commit trees,
   apply the ordered patches, build the dependencies, then invoke the
   project's Linux release script or `Build-Release04.ps1`. Record
   `SOURCE_DATE_EPOCH`, fixed work paths or path mapping, build config and
   output hashes. Record the archive tool versions. Test extracting and
   building it on a clean host. Record any binary difference from the
   candidate, including signing, build paths, build IDs and provenance
   timestamps. Deterministic source archives can be validated separately
   from byte-identical binary rebuilds.
6. Offer equivalent access to the matching source at every public binary
   download location with no additional charge. Keep binary and source
   available together, including for mirrored releases and updater assets.
   The download plan uses direct source delivery. A physical-media offer
   needs separate approval and the obligations of the exact licence and
   distribution channel. No written-offer text is needed for this plan.

## Licence obligations and release gates

| Licence | Status | Release action |
| --- | --- | --- |
| [GPL-2.0 §3](https://spdx.org/licenses/GPL-2.0-only.html) | CONFIRMED text, UNRESOLVED delivery | Supply complete matching machine-readable source, required notices and build/install scripts. For download from a designated place offer equivalent access there. A §3(b) offer, if selected, is valid at least three years and extends to any third party, at no more than the physical source distribution cost. |
| [GPL-3.0 §§1, 4–6, 10](https://spdx.org/licenses/GPL-3.0-only.html) | CONFIRMED text, LEGAL-QUESTION scope | Host corresponding source under §6(d) for downloads, including scripts controlling build/install/run where required. Review source boundaries, GPL-2-or-later elections and restrictions. Installation Information applies when the §6 User Product conditions are met. The §6(b) written offer is tied to physical product/media and its support/spares duration rule. |
| [LGPL-2.1 §§4–6](https://spdx.org/licenses/LGPL-2.1-only.html) and legacy LGPL-2.0 | CONFIRMED text for 2.1, UNRESOLVED mechanics | Ship exact library sources, changes and licence notices. For a combined executable use a compliant replaceable shared-library mechanism or provide relinkable application materials. Preserve the recipient's modification and reverse-engineering rights for debugging modifications. Confirm any legacy-version election and the static AppImage libfuse path. |
| [LGPL-3.0 §4](https://spdx.org/licenses/LGPL-3.0-only.html) | CONFIRMED text, UNRESOLVED mechanics | Give prominent library notices and both GNU texts. Prove a suitable shared-library mechanism or deliver Minimal Corresponding Source and Corresponding Application Code with relink instructions. Review signature/installer restrictions and Installation Information. Repeat for statically included LGPL libraries within FFmpeg or libmpv as applicable. |
| [MPL-1.1 §§3.2–3.6](https://www.mozilla.org/en-US/MPL/1.1/) and [MPL-2.0 §§3.1–3.4](https://www.mozilla.org/en-US/MPL/2.0/) | CONFIRMED text, UNRESOLVED elections | Preserve source-file notices, make covered source and modifications accessible, and tell executable recipients where to get them. Apply MPL-1.1's modification notices and availability period where relevant. Record OR-licence choices and compatibility before publishing. |
| [BSD-2-Clause](https://spdx.org/licenses/BSD-2-Clause.html), [BSD-3-Clause](https://spdx.org/licenses/BSD-3-Clause.html), [MIT](https://spdx.org/licenses/MIT.html) | CONFIRMED text, UNRESOLVED omissions | Reproduce the applicable copyright, permission, conditions and disclaimer in the source/binary material as required. Preserve each licence's actual wording and any non-endorsement clause. Resolve absent copyright material without inventing holder names. |
| [GCC Runtime Library Exception](https://spdx.org/licenses/GCC-exception-3.1.html), [Sleepycat](https://spdx.org/licenses/Sleepycat.html) | LEGAL-QUESTION scope, UNRESOLVED exact source | Record the exception for eligible combinations and deliver the retained runtime library's source. Include the DB source, notices and required source-access information for accompanying software using it if DB stays bundled. |

Check the release contents against the final licence choices and the inspected
binaries. Demonstrate a recipient replacing an ABI-compatible LGPL library
in the AppImage and Windows Portable/Setup, and rebuilding/relinking the
static runtime against a modified libfuse. Review the combined GPL scope,
MPL and vendor-header terms, CRT redistribution, DVD CSS, codec patents, and
any Store/signing restrictions. Keep those decisions tied to the candidate
digests. Source URLs, a notice-only bundle, and a generic written offer are
insufficient substitutes for this evidence and the selected delivery route.
