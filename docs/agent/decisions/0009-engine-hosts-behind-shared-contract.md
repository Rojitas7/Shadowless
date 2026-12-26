# ADR 0009 — Capture engines run as supervised host processes behind one contract (ACCEPTED by the owner 2026-12-07)

Evidence: `docs/migration/research/OBSBRIDGE_AUDIT.md`, `GSR_CONTROL.md`, `AUDIO_ADAPTER.md`, `crates/contracts`, `crates/gsr-adapter`.
- **Windows:** `native/ObsBridge` is only 5 C exports (log handler + GPU-adapter lookup). The real engine is `src/Shadowless/ObsReplayEngine.cs` (2978 lines) + `ObsNative.cs` (417, P/Invoke straight into `obs.dll`). There is no "thin wrapper" to FFI from Rust; rewriting the engine in Rust would be a second full implementation.
- **Linux:** the engine is GSR, a separate process controlled by a documented JSON-lines Unix socket (`crates/gsr-adapter` implements it against a fake GSR, 15 tests).
## Decision
The Rust Core never links libobs. Each OS has an *engine host* process the Core supervises: Linux = GSR child (+ `gsr-adapter`); Windows = the existing C# engine extracted into a headless `shadowless-engine-win.exe` that speaks the same contract over a local named pipe/Unix-style channel. Keeps libobs 32.2.2 and all validated Windows behaviour (Win10 audio fallback) unchanged and removes the FFI question. libobs-rs stays rejected until licence + 32.2.x compatibility are verified.
## Consequences / open
- Extraction of the C# engine from WPF (it is currently owned by the app process, `ObsReplayEngine.cs` is tied to app config/overlay classes) is the largest remaining Windows task; needs a Windows host to validate.
- The contract (`crates/contracts`) must grow what ObsBridge audit listed as excluded: GPU/monitor policy, process monitoring, pause/continuous recording.

## Owner decision (2026-12-07)
Approved: Rust Core + independently supervised engine hosts; keep the existing C# Windows engine and GSR on Linux.
