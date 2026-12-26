# Shadowless 0.4.0: safe publication sequence (owner-executed)

2026-12-13. Nothing here has been executed. Every step that creates a tag, release or public asset needs the
owner's explicit approval at that moment.

The 0.3 behaviour below was re-read from the shipped sources:
- Linux: `linux-v0.3.7:linux/app/update_service.cpp:20-41,86,133-159`.
- Windows: `v0.3.3:src/Shadowless/Distribution/UpdateService.cs:132,205-216,224-235,320-342,633-680`.

## What existing 0.3 clients do

| | Linux 0.3.x | Windows 0.3.x (desktop Setup/Portable) |
|---|---|---|
| Release list | unauthenticated `api.github.com/repos/Zefth051/Shadowless/releases` | same |
| Drafts | invisible | invisible |
| Pre-releases | **offered**: a pre-release is skipped only when the running version is not `0.x`, so every 0.3 client takes it | ignored |
| Tag pattern | `^linux-v(X.Y.Z)$` | `^v?X.Y.Z$`, so `linux-v…` is never matched |
| Required assets | `Shadowless-X.Y.Z-linux-x86_64.AppImage`, which must have a GitHub `digest` (`sha256:`) | **both** `Shadowless-X.Y.Z-Setup-win-x64.exe` and `Shadowless-X.Y.Z-Portable-win-x64.zip`; optional `SHA256SUMS.txt` |
| Install | overwrites the running `$APPIMAGE` **in place**, keeping its old filename; the old 0.3 binary is gone | installed builds run Setup **interactively** (`UseShellExecute`, no silent flags), so the VC++ prerequisite page is shown; portable builds copy the zip payload over the folder (`Copy-Item -Recurse -Force`, no rollback) and need `Shadowless-X.Y.Z/Shadowless.exe` + `obs.dll` (the 0.4 zip carries a root `obs.dll`) |
| Integrity | SHA-256 from the same release (not an authenticated manifest, U1/U3) | same |

Consequences:
- **Publishing a non-draft release with these exact asset names is the upgrade for every 0.3 user of that platform.**
- On Linux, the pre-release flag does **not** stage a rollout.
- 0.4.0 itself has no public updater (`public-updates` is off), so 0.4.0 → 0.4.x is manual. This is decision 7.

## Gates before any step (all must be true)
1. The platform passed its physical acceptance sheet (`OWNER_ACCEPTANCE_040.md`) on the exact digest in `release-staging/`. This is decision 8.
2. The matching source archives for that digest are in staging and pass `sha256sum -c`. Licence scope is decided (decision 6) and the input-access source question is answered (`OWNER_DECISIONS_040_RESUMEN_ES.md`).
3. The release notes are reviewed, and the owner names the exact artifacts to publish (decision 9).
4. `python3 -I tools/ci/audit_publish.py` is clean for the source tree that will become public.

## Sequence

### Linux
1. **Draft.** Create the draft release `linux-v0.4.0`. Upload:
   - the AppImage;
   - `SHA256SUMS.txt`;
   - the common and Linux source archives with their checksums;
   - the release notes as the body.

   Drafts are invisible to every client. Download the assets back from the draft and compare SHA-256 with staging.
2. **Optional manual-only phase.** Publish the release with the AppImage uploaded under a **non-updater name**, for example `Shadowless-0.4.0-linux-x86_64-manual.AppImage`. 0.3 clients skip a release without the exact asset name, so only people who download it by hand get 0.4.0. Watch the issues for a few days.
3. **Rollout.** Rename the asset to `Shadowless-0.4.0-linux-x86_64.AppImage`, or upload it under that name, and confirm the API shows its `digest`. From this moment every 0.3 Linux client upgrades in place. Do **not** rely on the pre-release flag.

### Windows
1. **Draft.** Create the draft release `v0.4.0`. Upload:
   - Setup and Portable;
   - `SHA256SUMS.txt`;
   - the common and Windows source archives;
   - the release notes.

   Verify the downloads as for Linux.
2. **Manual-only phase.** Publish it as a **pre-release**. Windows 0.3 ignores pre-releases, and Linux 0.3 never matches a `v…` tag. Testers download it by hand.
3. **Rollout.** Clear the pre-release flag. Windows 0.3 clients then offer the update and run Setup interactively, with the VC++ page when the runtime is missing.
4. The Store build stays on 0.3 (D4). Do not upload Store packages.

### Ordering
- The two platforms are independent: a `linux-v` release is invisible to Windows and a `v` release to Linux.
- Publish only a platform that cleared its gates. The other stays draft or private.
- Never tag `main` or push `dev/*` or `rel/*` branches publicly. The public source is the reviewed source archive in the release. The private CI mirror stays private.

## Preservation of settings and clips (verified)
- **Linux.** Core migrates the 0.3 settings once and leaves the 0.3 files untouched. Clips stay in place. Evidence: `upgrade-from-0.3.sh`, 9/9 on RC14.
- **Windows.** Core migrates `config.json` and only reads it. A broken file migrates nothing. Evidence: `legacy_migration_windows_tests.rs`; CI Setup smoke covers 0.3 upgrade cleanup, migration, uninstall and clip preservation.
- The Windows portable-over-0.3 copy path is only checked physically (see the acceptance sheet).

## Rollback
- **Linux.** The 0.3 updater overwrote the AppImage, so download the 0.3.7 AppImage from `linux-v0.3.7` and put it back at the same path.
  - Quit 0.4 first (`Shadowless --quit`).
  - 0.3 reads its untouched settings. 0.4 settings stay in their own directory for a later retry.
  - The XDG autostart entry keeps pointing at the same path.
- **Windows Setup.** Quit 0.4, uninstall it from Settings → Apps, then reinstall the 0.3.3 Setup. 0.3.3 reads its preserved `config.json`.
- **Windows Portable.** Delete the folder and re-extract the 0.3.3 zip. App data and clips are outside the folder.
- **Release side.** To stop a bad rollout, rename the asset (Linux) or mark the release as pre-release (Windows) at once. Deleting the release also works. Clients that already updated need the manual rollback.
