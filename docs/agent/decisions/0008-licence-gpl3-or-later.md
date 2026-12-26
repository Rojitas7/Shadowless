# ADR 0008 — Licence target GPL-3.0-or-later (ACCEPTED by the owner 2026-12-07)

Status: accepted by the owner on 2026-12-07 (conditions below); nothing relicensed, no historical licence text changed, no binaries published.

## Facts (sources: `docs/migration/research/LICENSE_AUDIT_REPO.md` at ca93b54; `cargo metadata` of the Slint prototypes; web: Slint licence pages)
- Project grant is **GPL-2.0-or-later** (`README.md:335`, `THIRD_PARTY_NOTICES.md:5-8`); `LICENSE` file is the GPLv2 text. "Or later" lets *recipients* (and us) use the code under GPLv3 — no migration from GPL-2.0-only is needed. Copyright holders in history: Zefth051 (168 commits), FaulMit (62, original Captail authors — keep attribution), plus small contributors (`halsatif`, dependabot, agent commits).
- GSR is **GPL-3.0-only** → the Linux engine as combined/distributed work must be GPLv3-compatible: GPL-2.0-or-later code is, GPL-2.0-only code would not be.
- libobs/OBS: GPL-2.0-or-later (OBS 32.2.2 notices in repo) → OK with GPLv3 when "or later" holds for the files we link; per-file confirmation still pending.
- Slint 1.19.1 crates: `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` → we can use the **GPL-3.0-only** option (no attribution badge required there; the royalty-free option does require disclosure). Compatible with GPL-3.0-or-later own code.
- MpvQt 1.2.1: LGPL-2.1-only OR LGPL-3.0-only OR KDE-Accepted-LGPL (sources), MIT (example parts) → linkable from GPLv3; keep its licence texts with the vendored copy.
- Rust dependency trees of the prototypes (418 / 352 crates): all permissive (MIT / Apache-2.0 / Unicode-3.0 / Zlib / BSD) except Slint itself and `libmpv2-sys` (LGPL-2.1 binding). No GPL-incompatible crate found. (Automated by licence field only; does not replace a notice-collection step.)
- libmpv: GPL-2.0-or-later by default, LGPL-2.1-or-later only for specific configure options. **The licence of a shipped libmpv is a property of the binary build** (`--enable-gpl`, bundled FFmpeg flags), not of upstream mpv: repo audit says the Windows `libmpv git-bcde6b93cc` aggregate expression is *unresolved*.

## Decision (recommended)
1. Own code: **GPL-3.0-or-later**, applied by adding SPDX headers to new files and updating README/NOTICES; keep the original GPL-2.0 text and Captail/FaulMit notices as historical attribution. Do this in one dedicated commit, announced in CHANGELOG.
2. Combined distributions are GPLv3 (because of GSR). Windows installer ships libobs/mpv/FFmpeg under their own terms with source offer.
3. UI: Slint under its GPL-3.0-only option; Qt/MpvQt LGPL dynamic linking, if Qt is chosen.

## Before ANY public 0.4.0 distribution (blocking list)
- [ ] Determine the exact licence of the shipped Windows `libmpv` DLL (build flags, bundled FFmpeg `--enable-gpl/version3`, build provenance) and of the BtbN FFmpeg archive used by libobs; ship matching source offers/notices.
- [ ] Visual C++ CRT redistribution: confirm `redist.txt` terms of the actual installed VS version and whether app-local deployment is permitted for the shipped DLL versions.
- [ ] Per-file "or later" confirmation for OBS-derived files in `native/ProcessAudio` and anything copied from OBS.
- [ ] GSR 6.1.7 corresponding source + our patches published with the Linux build (GPLv3 §6); keep `third_party/GSR_PROVENANCE.md` current.
- [ ] Collect third-party notices for the Rust tree (`cargo about`/`cargo deny` in CI) and for Qt if adopted.
- [ ] libobs-rs: licence unverified; do not adopt before reading its LICENSE and Cargo.toml.
- [ ] Contributor sign-off: FaulMit/Captail "or later" grant evidence kept in `THIRD_PARTY_NOTICES.md`; confirm no GPL-2.0-only-only files exist (audit found no per-file SPDX headers outside `licenses/`).
Not legal advice; a maintainer should have the final list reviewed.

## Owner decision (2026-12-07)
Approved: GPL-3.0-or-later as target, **subject to resolving the blocking list above before any public distribution**. No relicensing commit has been made yet.
