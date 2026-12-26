# UI framework decision record (provisional: Slint preferred, Qt Quick + MpvQt alternative) — 2026-12-07
Acceptance criteria (from the owner's brief) and current evidence. Decide when the open rows close or one candidate fails a row structurally.
| Criterion | Slint | Qt Quick + MpvQt | Status |
|---|---|---|---|
| Stable playback | pass (functional checks, 100-cycle soak, no crash after resolver fix) | pass | verified synthetic |
| Resource release on leaving player | pass after fix (closed PSS 149-157 MB flat, VRAM back to baseline) | pass (VRAM oscillates, no growth) | verified 100 cycles, n=1 |
| RAM playing / closed | ~275 MB / ~155 MB | ~311 MB / ~305 MB | measured |
| Multimedia integration maintainability | own GL-state isolation + resolver glue (~100 lines Rust, fragile: needs care on every Slint/mpv upgrade) | MpvQt = maintained KDE library, worked first try | **point for Qt** |
| Native overlay (layer-shell) | works via sctk + software renderer, 6 MB / 0% idle, 17 ms launch | needs LayerShellQt (KDE dep) — not built | **point for Slint**, Qt unmeasured |
| Windows + Linux | Linux verified; Windows not built (winit; Win32 overlay kit pending) | Linux verified; Windows not built | open |
| Visual quality | good in prototype; library cards had a caption overlap bug | good | subjective, screenshots in session only |
| Editor limits (timeline, waveform, many items) | not exercised beyond 120 rects | not exercised | open |
| Packaging | single static-ish binary 22 MB (release) | Qt runtime + QML plugins | not measured |
| Licence | GPL-3.0-only option (OK with ADR 0008) | LGPL | both OK |
| Accessibility | AT-SPI support exists but unverified | stronger, unverified here | open |
| Real-display fluidity / gaming-load cost | not measured | not measured | open, needs owner-authorised game runs |
## Rule to close
Choose Slint if: Windows build + Win32 overlay kit pass, a ~1000-clip library + timeline stays smooth, and the GL glue survives an upgrade test (Slint patch bump). Otherwise Qt Quick + MpvQt. Reversibility: the Core, IPC, overlay process and contracts are UI-independent by design, so the UI is the only thing at stake.
