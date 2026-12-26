# Parity backlog (from FEATURE_MATRIX.md; nothing is dropped, order is by dependency)

Status key: **done** (in the 0.4.0 trunk, verified at the level stated) · **next** · **later**. Rows keep the FEATURE_MATRIX numbers.

| Group | Rows | State on trunk (2026-12-08) | Next step | Depends on |
| --- | --- | --- | --- | --- |
| Core flow | 1, 2 | replay: Linux real-verified (GSR/portal), Windows host adapter written, CI-only; recording + clip-during-recording: contract modelled, no UI/Core command | Core `record`/`pause` commands, GSR + host mapping | Windows host real run |
| Sources, encoders | 3, 4 | capabilities reported; no source/codec settings page | Settings page: source (monitor), codec; Core settings keys | backend capability reporting |
| Audio | 5, 6, 7 | mixed + mic track setting works (Linux GSR, mock); per-app + Windows 10 fallback live only in the C# host | Settings: per-app tracks (Linux needs PipeWire app discovery); port 0.3.4 fallback to trunk | Windows kit run, Linux app discovery |
| Library | 8, 9 | paged library, play, Trash delete | game folders/identity (`research/windows-game-identity`), rename, open-in-folder | game identity integration decision |
| Player | 10 | libmpv player (seek, pause) on Linux | fullscreen, audio track select, Windows libmpv | Windows import lib (CI has one) |
| Editor | 11 | none | `shadowless-media` crate (DUO `m5par/media-trim` running) → Core `trim` command → editor page | media-trim |
| Overlay | 12, 13, 14 | notification overlay (Linux, real-verified); capture overlays/composition only in the C# host; input overlay + access helper only in the old Linux line | wire media-layer overlays through host; port input overlay behind the portal-first permission design (ADR 0010) | host overlay IPC, ADR 0010 |
| System | 15, 16, 17, 19 | none on trunk | hotkeys (portal shortcuts / Win32) as a Core service; autostart; presence; updater | per-platform services |
| Polish | 18, 20, 21, 22 | i18n scaffold (Slint bundled gettext, `es` sample) — Rust-composed strings still English | translate remaining strings, import the 11 Windows languages; idle compression; camera research | media service |

Rules for each migration: port with the old behaviour as the acceptance test, keep WPF / the stable Linux app as reference until the row is verified on trunk, record evidence in STATUS.md.
