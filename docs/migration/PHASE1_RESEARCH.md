# Phase 1 research notes (web, 2026-12-07) — candidates, not decisions

Standard web searches only; search snippets, not a read of the upstream repos. Each line needs confirmation from the primary source before an ADR relies on it.

| Candidate | What was found | Implication / what is still unknown |
| --- | --- | --- |
| `libobs` / `libobs-wrapper` (libobs-rs) | docs.rs lists `libobs 5.0.1+32.0.4` as latest; older releases carry `+32.0.2`. The suffix appears to track the OBS version (inference, not stated). `libobs-wrapper` 5.2.1 holds the safe API. Needs OBS binaries beside the target on Windows. | We ship libobs **32.2.2** with our own `native/ObsBridge` and `native/ProcessAudio`. A crate built for 32.0.x may not match the 32.2.2 ABI/headers. **HYPOTHESIS: mismatch.** Test: generate bindings against our headers or call our bridge DLL. The bridge is likely the cheaper path (as the brief allows). |
| CXX-Qt (KDAB) | Releases 0.6 and 0.7 seen; 0.6 notes say the planned 1.0 API is available; supports "all versions of Qt 6"; MIT/Apache-2.0. Qt Group also offers "Qt Bridge for Rust". | Not yet 1.0 in what was found (a later release may exist). API still moving = maintenance risk. Not installed locally; spike pending. |
| Slint | Triple license: GPL-3.0-only, Royalty-free (closed-source desktop/mobile/web, 1.17 requires disclosing Slint use, e.g. `AboutSlint`), or commercial. | Compatible with GPL-3 distribution. Check which license Shadowless uses (see `LICENSE`) and the attribution rule before adopting. |
| Not searched yet | Tauri, libmpv embedding in Qt Quick/Slint, SQLite, Qt Quick vs Slint RAM/startup | Need equivalent prototypes on the same hardware (brief §5). |

Sources: docs.rs/crate/libobs, github.com/libobs-rs, github.com/KDAB/cxx-qt, kdab.com/cxx-qt-0-6, kdab.com/cxx-qt-0-7, qt.io blog "rust bindings cxx qt vs qt bridge", raw.githubusercontent.com/slint-ui/slint (LICENSE.md, FAQ.md).

## Licence flag found while checking (needs the owner's decision, not legal advice)

The repository `LICENSE` is **GNU GPL version 2** (header: "Version 2, June 1991"). The bundled GSR engine is **GPL-3.0-only** (`linux/third_party/GSR_PROVENANCE.md`). GPL-2.0-only and GPL-3.0-only code cannot be combined into one work; shipping GSR as a separate executable the app launches is the current arrangement, but separate processes do not by themselves remove GPL obligations (brief §12), and the AppImage distributes both together. Also unreviewed: libobs (GPL-2.0-or-later), FFmpeg/libmpv build flags (LGPL vs GPL), Qt (LGPL/GPL), Slint terms above. Action for Phase 2: licence audit of every shipped component and a decision on the project's own licence before a unified 0.4.0 package.
