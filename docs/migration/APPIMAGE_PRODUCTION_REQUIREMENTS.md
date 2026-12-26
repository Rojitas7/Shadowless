# Production AppImage for the unified 0.4.0 app: requirements (LEGACY_PARITY U1)

## Production packaging plan (status 2026-12-11, branch `duo/b1pkg-*`)
One artifact: `Shadowless-X.Y.Z-linux-x86_64.AppImage`, the same name, identity and update tag as 0.3. No new
infrastructure: the existing pinned linuxdeploy/appimagetool/runtime packager is kept and only its payload changes.

| Gap | Decision / state | Evidence |
| --- | --- | --- |
| 1 Payload | Core (`production`, no `public-updates`), app (`layer,production`), overlay, game catalog, input helper, engine. Qt/OpenSSL staging dropped | `build_appimage.py` (b1pkg-codex) |
| 2 libmpv | **Recommended: bundle**, through linuxdeploy's dependency deployment, exactly as 0.3 did (0.3 AppImage shipped Qt/FFmpeg/libmpv). Zero extra code; a user upgrading from 0.3 never needed host mpv. Owner decision pending; host-required is a one-line exclude. Notice audit of the libmpv closure (DEPENDENCY_AUDIT row "Linux libmpv") before a public release | this file |
| 3 Engine / KMS | Engine = `engines/gsr/build.sh` (6.2.1 + 0001-0413), staged as `usr/engine/gpu-screen-recorder` with PROVENANCE, patches and the GPL source tarball. **No KMS helper shipped:** 0.4 Core is portal-only and never starts `gsr-kms-server` (`crates/gsr-adapter/src/capture.rs` l.109; staging patch deferred in `engines/gsr/deferred/0901`). No pkexec/setcap question for 0.4.0; no privileged binary in the bundle. Owner decision pending (accept portal-only, LEGACY_PARITY P2) | 29d50bf (AppRun) |
| 4 AppRun | Done: AppRun keeps 0.3 dependency checks and host isolation and execs `shadowless-core launch` (1340e56). Requires only the 0.4 engine binary (29d50bf). Launcher now also starts the overlay process (indicator, toasts, saved sound) and the overlay exits with Core (29d50bf) | `launcher_tests` |
| 5 Paths | Done and owner-approved 2026-12-10: `PRODUCTION_PATHS.md` | `paths_tests` |
| 6 Autostart | Done: shares 0.3's entry and Hyprland block (1340e56, L6 952d8f1) | `autostart` tests |
| 7 Updater | `public-updates` off for 0.4.0 (owner decision #9) | build flags |
| 8 Input helper | Staged at `usr/libexec/shadowless/`, hash-checked staging in Core (unchanged from 0.3) | `crates/input` |
| 9 Desktop | Desktop id, icon at `usr/share/icons/hicolor/256x256/apps/` (used by the launcher). Version: app label from `SHADOWLESS_VERSION_LABEL`, checked by the packager | b1pkg-codex |
| 10 Notices | Rust dependency licences: still open (release-notice task, not a runtime blocker) | — |
| 11 Dependencies | ffmpeg, ffprobe, pactl, hyprctl (Hyprland) checked by AppRun; libmpv bundled | AppRun |
| 12 Validation | Synthetic: build + extract + `--check-dependencies` + isolated start/stop. Physical: `tools/dev/physical-test` owner session | RC9_READINESS §3 |

Upgrade from 0.3: same file name and desktop id; the launcher refuses to take over a running 0.3, migrates
`Shadowless.conf` once (S3), keeps the recordings folder and the shared autostart entry.

## Original investigation (2026-12-10)

Status 2026-12-10: investigation only. Nothing was built or packaged. This is an **open release requirement**: RC bundles
built so far are developer bundles (`tools/dev/build-dev-linux.sh`, mock backend by default), not a release.

## What exists
- `linux/packaging/build_appimage.py` + `AppRun`: packages the **legacy Qt app** (`.qa/linux-build/app/shadowless`, Qt
  plugins, layer-shell plugin), the legacy-built GSR (`build/engine`: `gpu-screen-recorder`, `.bin`, `gsr-kms-server`,
  `helper-libs/libdrm.so.2`), the input-setup helper, host-tool shims, desktop file, icon, licences and GSR sources.
  Good parts to keep: pinned tool hashes (linuxdeploy, appimagetool, runtime), refusal to overwrite an existing release
  dir, version check against the binary, `patchelf` RUNPATH fix for the KMS server, host-tool PATH/LD isolation in AppRun.
- Updater (`crates/update`, Core `update …`): expects tag `linux-vX.Y.Z` and asset `Shadowless-X.Y.Z-linux-x86_64.AppImage`
  with a GitHub sha256 digest, and replaces the file named by `$APPIMAGE`. Matches the script's output name.

## Gaps to close (each needs a decision or work; none done)
1. **Payload.** Stage `shadowless-core` (release, `--features public-updates` only for public builds),
   `shadowless-app` (`--features layer`, which pulls `mpv`), `shadowless-overlay` (apps/overlay-layer),
   `game-catalog.json`, the input helper. Drop Qt plugin staging.
2. **libmpv.** The app links libmpv dynamically. Decide: bundle libmpv (+ its FFmpeg/libass/… closure via linuxdeploy) or
   require host libmpv (check in AppRun like ffmpeg/pactl). Bundling needs a licence review (mpv GPL vs LGPL build,
   FFmpeg config) and adds size. Recommendation: host libmpv dependency first, checked by `--check-dependencies`.
3. **Engine.** Build the patched GSR from `engines/gsr/build.sh` (6.2.1 + Shadowless patches), stage it under
   `usr/engine`, keep `PROVENANCE.md`/sources. Core must launch it with `--gsr-bin "$APPDIR/usr/engine/gpu-screen-recorder"`
   and keep the capability probe (`--info`; no silent stock fallback). The KMS helper permission model (pkexec prompt vs
   setcap) must match what 0.3 did; re-verify after H1/H5/H6 land.
4. **Launcher/AppRun.** Replace `exec usr/bin/shadowless` with the unified lifecycle of `tools/dev/shadowless-dev.sh`
   (resident Core + overlay, UI on demand, `up|ui|down|status`), **real backend by default**, keep the stable-instance
   conflict check, keep host PATH/LD isolation, and keep Escape / Alt+Z contracts.
5. **Paths (owner decision).** Release config/data dirs. Dev uses `~/.config/shadowless-dev`, `~/.local/share/shadowless-dev`.
   0.3 used `~/.config/Shadowless/Shadowless.conf` (Qt INI) and `~/Videos/Shadowless` (or `~/Videos/Captail`).
   Proposal: config `~/.config/shadowless/` (new file, never the Qt INI), clips default `~/Videos/Shadowless` so earlier
   clips stay visible. 0.3 preferences: the AppRun passes `--legacy-config "$XDG_CONFIG_HOME/Shadowless/Shadowless.conf"`
   to Core (automatic one-time migration, S3); dev/test launchers never pass it.
   **Status 2026-12-10:** Core side done and synthetic-tested; no 0.4 production launcher exists yet, so the migration
   never runs. Blocked on the path decision above. Release gate in LEGACY_PARITY (S3 launchers).
6. **Autostart.** `crates/core/src/autostart.rs` is dev-specific: entry `shadowless-dev.desktop`, command `<launcher> up --gsr`.
   Release needs its own entry name, `$APPIMAGE` as the launcher (stable path), and replacement of the 0.3 entry/block.
   Upgrade continuity: the 0.3 autostart entry/Hyprland block points at the same AppImage file, so the new AppRun
   must accept the 0.3 arguments (e.g. `--background`) and start the resident Core; the deferred `startup/launchAtLogin`
   value in the migration record decides whether the release entry is (re)written.
7. **Updater gate.** Enable `public-updates` only in the release build; confirm `$APPIMAGE` is exported by the runtime and
   that `update install` refuses outside an AppImage (already enforced).
8. **Input helper + polkit.** The policy names `/usr/libexec/shadowless/shadowless-input-setup`; the AppImage uses a staged
   copy (generic pkexec prompt), as in 0.3. Keep the hash-checked staging in Core.
9. **Desktop integration.** Desktop file id `io.github.zefth051.Shadowless`, icon, AppStream metainfo (optional), and the
   version string the script checks (`--version` → `shadowless X.Y.Z`); the unified app shows a build-time version
   (`v0.4.0-rc8 · <commit>`), so the script's check must be adapted.
10. **Notices.** Rust dependency licences (e.g. cargo-about output), GSR GPL-3 sources, any bundled libraries.
11. **Dependencies checked at start.** ffmpeg, ffprobe, pactl, hyprctl (Hyprland), libmpv (if not bundled); optional curl
    (updates), pkexec (input access).
12. **Validation.** Build in a clean environment, `--check-dependencies`, start/stop, real capture, replay save, updater
    dry path on a dev build (no public update), autostart on Hyprland, upgrade from 0.3 with real preferences (owner run,
    part of the RC9 physical plan). Disk: a release build is a heavy job; at 94% use, reclaim space first.
