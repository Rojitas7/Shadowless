# libobs-rs evaluation (2026-12-07) — desk research only

**Validation level: NOT compiled, NOT run.** No Windows host here; no crate was downloaded or built. Nothing below is a measured result.

## Facts found (web, docs.rs / lib.rs / GitHub org `libobs-rs`)
- Low-level crate `libobs` = raw bindings; newest docs.rs build **5.0.1+32.0.4** (version suffix tracks the OBS release it was generated against). Safe wrapper = separate crate `libobs-wrapper`. 18 stable releases listed on lib.rs.
- Our engine is **libobs 32.2.2** (`THIRD_PARTY_NOTICES.md`). The crate targets 32.0.x: a **version gap of two minor releases** whose ABI/header impact is unverified.
- Licence of `libobs`/`libobs-wrapper` crates: **not established** (search returned no licence text). Must read the crates' `LICENSE`/`Cargo.toml` before any adoption; libobs itself is GPL-2.0-or-later, so a Rust crate linking it inherits GPL obligations at distribution (compatible with our GPL-3.0-or-later plan only if the crate and OBS "or later" grants allow; see licence ADR).

## Comparison with our wrapper `native/ObsBridge` (see Codex task `obsbridge-audit`)
| | libobs-rs | ObsBridge (ours) |
|---|---|---|
| Version control | tied to crate release cadence | we pin 32.2.2 and our process-loopback adaptations (`native/ProcessAudio`) |
| Win10 audio fallback / per-app audio | would have to be re-expressed on its API | already implemented and tested |
| Rust FFI | native | needs bindgen/cxx over our C API |

## Recommendation (provisional)
Keep ObsBridge as the Windows engine adapter behind the shared contract. Spike libobs-rs only as an *alternative* once (a) licence verified, (b) a Windows machine/CI job can compile it against 32.2.2. Do not block the core on it.

## Windows validation kit (for the friend) — to prepare
Build `prototypes/gsr-adapter`-style fake-engine tests on Windows (std-only Rust, cross-platform), then a spike crate linking `libobs` 5.x against our 32.2.2 SDK; report compile result, `obs_startup` success, one 10 s capture file played back.
