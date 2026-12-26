# Shadowless 0.4.0 release checklist (Linux + Windows)

Owner: Opus (integration). Created 2026-12-12 overnight. Classes: **SYN** = automated/isolated on Linux,
**WINC** = Windows compile only, **WINR** = native Windows runtime, **PHYS** = owner hardware. Nothing below is
checked without evidence; evidence paths are given per row. Sources of truth for detail: `docs/migration/RC9_READINESS.md`,
`HANDOFF.md` (top block).

## Linux

| # | Item | Class | State |
|---|---|---|---|
| L1 | Per-app audio parity branch `fix/040-app-audio-parity` (core 263/0, adapter 51/0, app 111/0, lab 1-9) | SYN | done (2bc2e20) |
| L2 | Owner physical audio test (bundle `physical-audio-ddfbf77`) | PHYS | **pending owner** |
| L3 | Merge fix branch into `dev/0.4.0-unified` (`--no-ff`) | – | after L2 |
| L4 | RC10 AppImage from the release commit + `rc-verify --capture` 13/13 | SYN | preview builds pass (ca2d1ef, 2914759: 13/13); final build after the merge |
| L5 | In-place upgrade from 0.3.x (the 0.3 updater writes the 0.4 AppImage over the 0.3 file, same path) | SYN | 9/9 PASS (`upgrade-from-0.3.sh`) |
| L6 | Licence notices regenerated for the 0.4 closure (gap 10) + redistribution inventory | SYN + owner/legal | generated + shipped (`licenses/linux/0.4`, `LINUX_REDISTRIBUTION_040.md`); GPL source offer + legal review open |
| L7 | Release notes + known issues (K1-K8, `node.virtual`, per-app "all outputs", leftover 0.2/0.3 Hyprland block, XDG autostart) | doc | draft `RELEASE_NOTES_040_DRAFT.md` |
| L8 | Intermittent tests re-run before tagging (legacy_migration explicit_new_settings_win; media boot_and_session_expiry; gsr-adapter ETXTBSY; core input revocation) | SYN | before tag |
| L9 | Sanitized public mirror review (`tools/ci/audit_publish.py`) | SYN | before any push |
| L10 | `public-updates` stays OFF (U1/U3 unresolved; decision #9) | – | enforced (default features) |

## Windows

| # | Item | Class | State |
|---|---|---|---|
| W1 | `cargo check --target x86_64-pc-windows-msvc` (workspace --tests, app mpv+production, overlay-win) | WINC | green on the preview (f41d535 fixed a gsr-adapter cfg break) |
| W4 | GPU capture black-frame defect: readiness stage model, Auto fallback, typed errors, clip verifier | WINC + WINR | implemented 604ccd3 (fake-engine QA, core 267/0); WINR open |
| W-PKG | Production package: portable zip + per-user installer + package validator + CI job | WINC (CI) | 7ca4f69: 0.3-updater names, legacy AppId + overwrite log, 16 tests; never built on Windows |
| W-LAUNCH | Production launcher `Shadowless.exe` + production overlay (indicator/toasts/sound) | WINC | a055f46, 104f657; Linux overlay frames pixel-identical |
| W-AUDIO | Core→EngineHost audio parity + migrated 0.3 routes | WINC | 020fb18 (`WINDOWS_AUDIO_PARITY_040.md`) |
| W2 | `config.json` migration on a copy of a real 0.3 Windows config; interrupted / repeated / corrupt / rollback | SYN + WINR | synthetic only |
| W3 | Dashboard fit on the software renderer (B4 O5(d)) | WINR | decided: femtovg via `--features mpv` (71770f6); pixel check on Windows |
| W5 | Phase F on Win10 19045 + Win11 (record/pause, HUD/toasts, discovery, gain, mic hotplug, Trash, tray, hotkeys, single instance, shutdown) | WINR | **no Windows host** |
| W6 | Store builds stay on 0.3 (D4) - release-note text | doc | to do |
| W7 | Player / Quick Editor playback with libmpv on Windows | WINR | unverified |
| W8 | Windows binaries can only be built on CI (no local Windows SDK sysroot): needs an authorised push of the sanitized mirror | owner | **decision** |

## Upgrade compatibility with the 0.3 updaters (found 2026-12-12)

0.3 clients pick up 0.4.0 automatically once a matching GitHub release exists:
- **Linux 0.3** (`linux/app/update_service.cpp`): tag `^linux-v X.Y.Z$`, not draft, asset
  `Shadowless-X.Y.Z-linux-x86_64.AppImage`, GitHub asset `digest` sha256; it overwrites the installed AppImage **in
  place** (same file name, e.g. `Shadowless-0.3.3-linux-x86_64.AppImage`). The 0.3 XDG autostart entry and the
  0.3 `BEGIN/END SHADOWLESS AUTOSTART` Hyprland block keep pointing at that path, so 0.4 is launched by both at
  login (single instance must hold) and the block is left in place (0.4 never edits compositor config).
- **Windows 0.3** (`src/Shadowless/UpdateService.cs` on `windows`): tag `^v?X.Y.Z$`, assets
  `Shadowless-X.Y.Z-Setup-win-x64.exe` **and** `Shadowless-X.Y.Z-Portable-win-x64.zip` (both required, else the
  release is ignored), optional `SHA256SUMS.txt`; installed builds run the Setup, portable builds extract the zip and
  require `Shadowless-X.Y.Z/Shadowless.exe` and `Shadowless-X.Y.Z/obs.dll` inside it.
- Consequence: **publishing assets with these names is the upgrade**. Until the Windows package is runtime-verified,
  do not attach Windows assets with these names (0.3 users would be moved to an unverified build). The checksum
  these updaters verify comes from the same release; it is not an authenticated manifest (U1/U3), same as 0.3.
- **Visibility rules (re-read from the shipped sources 2026-12-12: `linux-v0.3.7:linux/app/update_service.cpp:27-28`,
  `v0.3.3:src/Shadowless/Distribution/UpdateService.cs:60-62,131-132,320-331`).** Both list
  `api.github.com/repos/Zefth051/Shadowless/releases` (public, so drafts are never seen).
  - Linux 0.3 skips a **pre-release only when the running version is not 0.x**: every 0.3.x Linux client *is*
    offered a `linux-v0.4.0` pre-release. Marking it pre-release does not stage it.
  - Windows 0.3 skips drafts and pre-releases; tag `linux-v0.4.0` never matches its `^v?X.Y.Z$`, so a Linux-only
    release is invisible to Windows 0.3 clients.
  - Safe staging: a **draft** release is invisible to both. A Windows test build can only stay out of the updater
    as a draft, a CI artifact, or under different asset names.
  - In-app updates in 0.4.0 itself stay disabled (U1/U3), so 0.4 → 0.4.x needs a manual download.
