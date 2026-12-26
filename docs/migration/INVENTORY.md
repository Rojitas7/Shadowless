# Shadowless 0.4.0 — Phase 0 inventory

Measured 2026-12-07 from Git in the shared object store (`windows-a270f9`). Every number below was produced by the command beside it; nothing is copied from earlier reports. Items marked **UNVERIFIED** could not be checked from here.

## 1. Reference points (verified against Git)

| Ref | SHA | Meaning | Check |
| --- | --- | --- | --- |
| `linux` | 13593dc | Linux 0.3.7 line + one docs commit | `git rev-parse linux` |
| tag `linux-v0.3.7` | 87c207f | Linux 0.3.7 stable (= `shadowless/linux`) | `git tag -l` |
| `windows` = `shadowless/windows` = tag `v0.3.3` | fda5ccc | Windows 0.3.3 stable | `git rev-parse` |
| `win-startup-diagnosis` = `shadowless/hotfix/windows-audio-routing-fallback` | 73e23de | Windows 0.3.4 RC (draft, no tag) | matches report |
| `dev/linux-0.3.8` | 023bb25 | Linux 0.3.8 dev; 1 commit not on any remote | `rev-list --not --remotes` |
| `shadowless/ci/linux-appimage/0.3.8` | cd3ffb6 | pushed AppImage CI branch | |
| `shadowless/research/windows-game-identity` = `duo/wingame-codex` | 63bc6df | unwired prototype | |
| `feature/windows-vcruntime-applocal` | ba0076f | app-local VC++ runtime, pushed, not in RC | |
| `main` | 5f633f5 | common ancestor of both lines | `git merge-base linux windows` |

**Correction to the earlier report.** `windows-ci-check` (ec8be07, checked out in `windows/`) is *not* ahead of `windows`: `git rev-list --left-right --count windows...windows-ci-check` = `13 0`. It is a stale ancestor with no exclusive work. The directory `windows/` therefore does not hold the current Windows line.

## 2. Divergence

- `main...linux` = 0/83, `main...windows` = 0/48: both lines fork from `main` and never merged.
- Both lines keep the same top-level layout (`src/`, `native/`, `installer/`, `.github/`, `docs/`). The Linux line adds a `linux/` subtree on top of an older copy of the Windows tree. Windows-only top-level paths: none.
- Dry-run merge, no ref or worktree touched: `git merge-tree --write-tree --name-only refs/heads/linux windows` exits 1 with **79 conflicted files**: docs (ROADMAP, CHANGELOG, FEATURES, RELEASING…), all `.github/workflows`, `installer/`, `packaging/msix`, `site/`, and the Windows C# sources (`src/Shadowless/*`, plus legacy `src/Captail/*` rename conflicts). Nothing under `linux/` conflicts.
- Consequence for strategy: the Linux line's copy of Windows code is stale and must lose to `windows`; `linux/` must be kept verbatim. See `MONOREPO_PLAN.md`.

## 3. Unpublished and parked work

Commits not reachable from any `shadowless/*` remote (`git rev-list <b> --not --remotes=shadowless`): `dev/linux-0.3.8` (1), `duo/linrisk-claude` (1), `duo/winfolders-codex` (1, fc4c845, **proposal not authorised**: ambiguous exes to output root). `linux` itself has 0 (13593dc is reachable from the pushed dev CI branch).
28 `duo/*` branches/worktrees exist under `~/.local/share/duo-worktrees/windows-a270f9/`. None is to be deleted (rule: preserve history).
Experimental, keep as reference: `experiment/linux-gsr` (0ee285a, first Qt+GSR IPC spike), `duo/r2-codex` (V4L2 camera catalog), `duo/wingame-codex` (game identity), `duo/winfolders-codex`.

## 4. Stack and dependency versions

| Item | Windows line | Linux line | Source |
| --- | --- | --- | --- |
| UI | WPF, `net10.0-windows10.0.22621.0`, min 10.0.19041 | Qt 6 widgets (qmake `.pro` tree, 17 test suites) | csproj, `linux/Shadowless.pro` |
| Capture engine | libobs 32.2.2 + `native/ObsBridge`, `native/ProcessAudio` | GSR 6.1.7 (commit 1d4946a), GPL-3.0, patched KMS client | `docs/COMPATIBILITY.md`, `GSR_PROVENANCE.md` |
| Audio | NAudio 2.3.0, WASAPI process loopback (build ≥ 20348 gate) | GSR PipeWire streams + `pactl` null-sink/loopback in `linux/capture/audio.cpp` | |
| Playback | libmpv (`MpvHost.cs`) | libmpv (`linux/player/mpv_player.cpp`) | |
| Media tools | FFmpeg (stream-copy trim, waveform) | same, via system | |
| Tray | H.NotifyIcon.Wpf 2.4.1 | Qt tray + layer-shell overlay plugin | |
| Size | ≈25.7k lines C# (47k incl. native/tools) | ≈17.5k lines (excl. `third_party`) | `wc -l` over tracked files |
| Version string | csproj still says `0.3.2` on `windows`, although tag is v0.3.3 | n/a | **flag: confirm how the version is injected** |

Local toolchain (this machine): qt6-base/declarative 6.12.1, mpv 0.42.0, ffmpeg 9.1, rustup stable = rustc/cargo 1.99.1 (no default toolchain configured: use `RUSTUP_TOOLCHAIN=stable`; global config untouched). `cxx-qt`, `slint`, `libobs-rs`: not installed, **UNVERIFIED** against our libobs version.

## 5. CI and release plumbing

Windows line: `ci.yml`, `release.yml` (draft + tag via `publish=false`), `store-release.yml`, `update-qa.yml`, `pages.yml`, `agent-context.yml`, `linux-release.yml`, `security.yml`. Linux line: `linux-release.yml`, `linux-appimage-ci.yml`, `security.yml` only. The two `ci.yml`/`release.yml` sets conflict in the dry-run merge and must be reconciled into per-platform jobs.
Last CI evidence recorded in the ledger: Windows RC 73e23de run 44198231971 green (Win10 19045 / Win11 22631 / six-track cases); Linux AppImage CI run 44204755719 green (6m24s). Only CI-verified, never physically verified on Windows 10/11.

## 6. Known pending items carried into 0.4.0 (not completed by migration)

Physical Win10/Win11 test of 0.3.4; gate 19041 vs 20348 decision; VC++ app-local in 0.3.4 or later; Linux real pkexec dialog, hotplug, AppImage capture; AppImage needs glibc 2.44 (bundled libs copied from the CachyOS host); game-identity integration decision; Beta update channel (documented only); Linux audio interference bug (**not reproduced**).
