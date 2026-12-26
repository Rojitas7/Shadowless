# Shadowless 0.4.0 migration — status

Updated 2026-12-07. Nothing merged, pushed, tagged or published. User session and audio graph untouched.

| Phase | State |
| --- | --- |
| 0 Audit and inventory | done (matrix is doc-sourced; per-row dependency pass pending) |
| 1 Prototypes | headless-core prototype done; permissions + GSR control research done; libobs-rs / UI framework spikes pending |
| 1 Prototypes (Rust+libobs, Rust+GSR, Qt Quick vs Slint) | not started; needs network for crates (Codex sandbox has none) |
| 2-9 | not started |

DUO slug `u040a`: worktrees `duo/u040a-claude`, `duo/u040a-codex`, base 023bb25 (`dev/linux-0.3.8`).
Codex research delivered and committed (LINUX_PERMISSIONS.md reviewed and key claims spot-checked; GSR_CONTROL.md not yet reviewed).

## Update 2026-12-07 (Phase 1, validation vocabulary: compiled / synthetic test passed / integration verified / real capture verified / pending other OS)
| Component | State |
|---|---|
| `crates/core`, `crates/contracts` | synthetic tests passed (10 tests); no real engine attached |
| `crates/gsr-adapter` | synthetic tests passed against a FAKE GSR (15); **no real GSR run**; real capture verified: no |
| Windows engine host (C# extraction) | not started; Windows validation pending (no Windows host here) |
| `apps/overlay-layer` | integration verified on headless sway only (layer-shell, IPC, click, click-through); Hyprland/KDE/X11/Windows pending |
| Slint UI prototype | compiled + functional checks on real GPU (nvdec) in headless sway; 100-cycle soak; Windows pending |
| Qt Quick + MpvQt prototype | same as Slint |
| Linux permissions (ADR 0010) | design + review + fixtures (22 tests); nothing installed/changed on the system; portal restore tokens validated in an isolated private-bus lab (real portal+GSR, sway not Hyprland, 18/18, `PORTAL_RESTORE_RESULTS.md`); real Hyprland session untested |
| Core IPC + backend contracts + token store (m2core) | implemented, 36 tests pass, live Unix-socket checks (0600, reconnect, single instance); fake backends only, never run against real GSR |
| Slint Windows prep, Win32 overlay, Windows kit | cfg-gated/Linux-built, specified/skeleton/draft; NOT compiled or run on Windows; Slint library scroll bench 100-10000 clips measured on Linux only |
| Licence (ADR 0008) | audit + draft; no relicensing performed |
| Parity matrix (`FEATURE_MATRIX.md`) | unchanged since Phase 0 (doc-sourced); no feature removed. New rows needed once engine hosts exist |

## Owner decisions applied (2026-12-07)
ADR 0008/0009/0010 ACCEPTED (0007 still "proposed"); Slint preferred; resident overlay approved. Restore-token persistence analysed from source + web only (`research/PORTAL_RESTORE_TOKENS.md`): mechanism confirmed in GSR, per-compositor behaviour (esp. Hyprland monitors) **unverified**, Shadowless currently passes no restore flags. Gates still closed: real capture, privileged changes, live-session interruption, game benchmarks, Windows host.

## CI and publication ledger (GitHub Actions, public repo `Zefth051/Shadowless`)
Rule set by the owner 2026-12-07: dev/0.4.0-unified is NOT published; only the sanitized mirror `ci/0.4.0-unified` is, non-forced, after `tools/ci/make-ci-branch.sh` + `tools/ci/audit_publish.py` (0 blockers). See `DISCLOSURE_REGISTER.md`.
| Date | Mirror commit | Run | Result (levels: ran / compile / probe) |
|---|---|---|---|
| 2026-12-07 | 1bb7cd0 | Unified CI 47942290399 | Linux shared: ran OK (cargo test, token model, Windows type-check). Windows 2025: host `cargo test` ran OK; overlay-win release build OK; `--selftest` OK. Windows 2022: failed at PSScriptAnalyzer invocation (our bug) |
| 2026-12-07 | 1bb7cd0 | Build 47942290458 | FAILED: pinned FFmpeg autobuild (BtbN, tag 2026-11-11) no longer exists upstream (404) — the pre-existing pin rots; affects `windows` branch builds too |
| 2026-12-07 | c36ebff | Unified CI 47942813952 | 2022: syntax OK for all kit/CI scripts; mpv import lib built from pinned archive (206 exports, SHA verified); **ui-slint compiled and linked for Windows**; libobs probe failed (our script path bug) |
| 2026-12-07 | 5c60275 | Unified CI 47944157043 | **all green**: libobs 32.2.2 L1 deps present, L2 obs.dll loads, L3 version string 32.2.2, L4 (experimental) `obs_startup` returned True; overlay `--selftest` JSON pass; kit `-Ci` partial run; runner facts: Windows Server 2022 build 20348, Hyper-V Video adapter, one 1024x768 display, interactive session 2, stock opengl32 (no GL 3.3), no NVENC |
| 2026-12-07 | 5c60275 | Build 47944157223 | **green**: full existing C#/WPF suite on the mirror (restore, Release build, analyzers, VC++ runtime check, capability/policy/overlay/routing QA, localization, store/portable/update-policy checks, PR package skipped on push) using the CI-only FFmpeg substitute |
| 2026-12-08 | 8e883e8 | Unified CI 47954… (all jobs green) | **C# EngineHost on windows-2022 (real dotnet)**: protocol QA PASS (hello, caps, malformed, unknown cmd, version mismatch, oversized line, reconnect keeps host state, single instance exit 3, clean shutdown) + DACL readback = exactly the current user (found+fixed: `PipeOptions.CurrentUserOnly` grants *Administrators* for an elevated user) + capability rules per simulated OS (Win10 17763/19045 -> mixed-audio fallback, 20348/22631) . **Real Rust Core supervisor <-> real C# host**: hello/caps/graceful stop, host killed -> restarted with new pid, second host refused, **abrupt Core exit leaves no host process (Job Object)**. Windows 2022+2025: `cargo test --workspace` incl. named-pipe IPC + ACL + restart-budget tests. |
| 2026-12-08 | 054a9a0 | Unified CI 47958752484 (all green) | EngineHost **real libobs 32.2.2** (runtime staged on the runner): loaded+started at host start, 3x `engine-stop`/`engine-start` cycles (unloaded -> loaded, idempotent start), unloaded when the client vanishes, `shutdown` exits 0 in <15 s, no leftover host. Also this series: `shadowless-app` (Slint, no libmpv) built and `--selftest` run on windows-2022 and 2025 (real `shadowless-client` over a Windows named pipe to an in-process Core: Connected -> Replaying -> ClipSaved -> Stopped) and on Linux; Core/client/supervisor tests on both Windows images. **Not run**: video/audio graph, replay save, encoders (no GPU), tracks, overlay during games. |
Not proven by any of this: visual overlay behaviour, GL playback, GPU encoders, game capture, per-app audio, hotkeys, Windows 10/11 consumer behaviour, performance. Green CI is not Windows compatibility.
Known fragility: pinned third-party URLs on ephemeral tags (BtbN FFmpeg autobuilds, shinchiro mpv dev). CI substitutes FFmpeg 9.1 inside the runner only when the pin 404s (`tools/ci/Use-CiFfmpegPin.ps1`); the product pin and its licence notices are unchanged — owner decision pending (host pinned archives after licence review, or move the pin).

## FFmpeg pin (owner decision 2026-12-07)
- 0.4.0 candidate: FFmpeg **n9.1-12-g79619c55e3** (upstream commit 79619c55e3882426a7e511c5e41186c4ba3b2e12), builder FFmpeg-Builds tag `autobuild-2026-12-07-13-42` (commit 451e14d), LGPL build (`--enable-version3`, no gpl/nonfree). Single source of truth: `tools/deps/ffmpeg.lock.json` (+ recorded configure line). Acquire script reads it, honours a cache (`SHADOWLESS_DEP_CACHE`) and `SHADOWLESS_FFMPEG_URL`, fails with an actionable message when the builder has pruned the tag. CI caches the archive keyed by the lock hash.
- Verified: SHA-256 = release digest; `tools/deps/ffmpeg_regression.py` under wine (isolated prefix): trim stream-copy (all/selected audio tracks), amix->opus/aac, libopenh264 compress, svtav1, vp9, thumbnail, required encoders compiled in = all PASS. **Not run**: nvenc/amf/qsv and h264_mf/hevc_mf (need GPU / real Windows), libmpv/libobs interplay beyond the CI load probe, soak. The Windows kit must repeat export/compress with real hardware encoders before the pin is called final.
- Not done on purpose: no public hosting of the archives (redistribution unresolved; LICENSE_DIST). `docs/platform-linux`, `THIRD_PARTY_NOTICES.md`, `licenses/third-party/ffmpeg/components/FFmpeg-c179411bbb.txt` still describe 9.0.2: update together with the licence checklist.
- **Existing problem on the stable Windows line (not modified):** `tools/AcquireFfmpegRuntime.ps1` on `windows`/`feature/windows-vcruntime-applocal` pins `autobuild-2026-11-11-12-39`, which the builder has deleted, so every clean Windows build/CI of 0.3.x fails with HTTP 404 (seen 2026-12-07, Build run 47942290458). Fix when the owner allows touching the stable line: backport the lock-file approach, or pin n9.1.

Negative tests for pipe access: DACL readback, `PIPE_REJECT_REMOTE_CLIENTS`, first-instance enforcement and foreign-host rejection are run. A connection from a *different local user* is NOT tested: the hosted runner has a single admin user and creating accounts is a privileged change we do not make; use the Windows kit on a real machine (two accounts) for that case.

## DUO ledger — m2core (2026-12-07/08)
18 manifest tasks: Codex jobs core-ipc, core-backend, core-gsr-real-fixtures, winhost-extract-plan, core-winpipe, core-enginehost-supervisor, core-host-e2e, core-client-crate, app-slint-core, core-serve-gsr, winhost-obs-lifecycle, licence-dist-checklist (all verified by Claude before merge; 0 cancelled, first-try accepted; Linux `cargo test --offline` + Windows MSVC type-check each time, runtime behaviour only via Actions). Claude: portal lab, slint-win-prep, overlay-win32 skeleton, CI/mirror tooling, EngineHost skeleton/QA, FFmpeg lock + regression harness. Bugs found by running (not by review): CurrentUserOnly pipe DACL = Administrators; second host on a pipe raises UnauthorizedAccess; Clips ListView single row. Public mirror: last push 054a9a0 (CI green); 17 pushes total, all non-force.
| 2026-12-08 | 7ac429f | Unified CI 47966817408 | **all green**: Windows 2022/2025 (shadowless-app now incl. Core-served library + settings compile), C# `Shadowless.Engine` library + EngineHost compile, replay protocol QA against the FAKE engine ran, EngineHostQa (incl. oversized-line) passed. First run 5a63d9f failed on two real regressions (Cargo.toml table placement; oversized-line reply deadlock) — both fixed. NOT run: real OBS replay, GL playback on Windows, libmpv on Windows |

## Update 2026-12-08 (m4win)
Linux: **real capture verified** on Hyprland with the dev bundle (GSR + portal, token persisted, 2 real clips decoded, overlay seen, clean exit) — `research/REAL_TEST_RESULTS.md`. Dev launcher `tools/dev/shadowless-dev.sh` (Core + overlay outlive the UI; dev-only runtime/config names so the stable app is never touched). Windows: Core<->host replay commands in progress (DUO `m4win`/`core-host-replay`), CI is the only compiler; WPF stays reference/fallback, Slint the final UI.
| 2026-12-08 | f163c00 | Unified CI 47972930000 + Build 47972929846 | **all green**: Core Windows adapter for EngineHost replay (host_real e2e with the fake engine), EngineHostQa 21 checks, Linux shared crates, Windows 2022/2025. NOT run: real OBS replay, GL/libmpv on Windows, real hardware |
Update 2026-12-08 (m5par): `shadowless-media` crate merged (stream-copy trim/export, probe, track select; 8 tests with real ffmpeg, NOT yet wired to Core/UI); Slint i18n scaffold (`es` sample, verified visually); `PARITY_BACKLOG.md`. Cross-review caveat: duo's collect failed for the media review job, so media was reviewed by Claude on the security-relevant lines only (path canonicalisation, no shell, arg construction) plus tests.
