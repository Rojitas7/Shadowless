# Capture modes, GPU selection and black-screen diagnostics (status 2026-12-09)

## Decided for 0.4.0
- Display capture of the whole selected monitor is the only capture mode in the normal UI. Settings -> Video -> Display lists `Automatic · primary display` plus the selectable monitors from Core's capture catalog; the value is stored as the existing `capture_source` (`monitor:<id>`). A stored monitor that is no longer present is shown as Automatic (Core's backend start falls back the same way; NOT yet covered by a hot-unplug test).
- `game`/`desktop`/`focused`/`portal` values and the backend code stay; only the misleading Game control was removed. Game-only capture, the Game Identity Resolver and platform game-capture research are 0.4.1. No scenes or source composition.

## Linux (verified statically against the installed GSR 6.2.1 `--help` and man page)
- GSR has NO option that selects the GPU. `-encoder gpu|cpu` only chooses hardware vs software encoding; the GPU used is the one that owns the capture target (monitor / DRM card). `--list-capture-options [card_path]` and `--info` only report per card.
- Therefore no GPU picker is shown on Linux. Settings shows a read-only "Recording GPU" line (name + encoders) when the capability catalog reports one. Hardware encoding stays the default; no silent CPU fallback was added.
- Not verified on real hardware: multi-GPU laptops (PRIME) with GSR; what `--list-capture-options <card>` returns per card.

## Windows (NOT implemented; scope for the next session)
Nothing Windows-specific changed besides the neutral autostart label. Open work, in order: (1) inspect `crates/core/src/engine_host/windows*` and the libobs host for adapter enumeration, `obs_reset_video` adapter index, display capture method (`monitor_capture` DXGI DD vs `wgc`), encoder `device`/GPU properties; (2) stable adapter identity = DXGI adapter LUID + vendor/device id (never the enumeration index), revalidated when the engine host starts; (3) expose only implemented choices: GPU `Automatic (Recommended)` + detected adapters, capture method `Automatic / Windows Graphics Capture / DXGI Desktop Duplication`; Automatic may fall back when init fails, explicit choices never silently overridden; (4) document whether a change needs a restarted engine host (libobs video adapter is fixed per process, so switching adapter means restarting the host); (5) never touch Windows graphics preferences/registry. References: obsproject.com/kb/gpu-selection-guide and /laptop-troubleshooting. The black-recording issue on hybrid laptops is NOT claimed fixed; it needs real Windows hybrid-GPU testing.

## Diagnostics (not implemented tonight)
Planned, bounded and advisory: report capture/encoder init failure with device + method + backend error, stalled/missing frames, device loss, monitor disconnect, permission failure, unexpected recorder exit, audio-only output when video was expected; no continuous frame analysis, no screenshots, never delete recordings from visual content; keep failed recordings recoverable. Existing recovery/store behaviour unchanged.
