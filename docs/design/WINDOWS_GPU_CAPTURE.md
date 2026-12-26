# Windows GPU and display capture selection

## EngineHost settings and initialization

- The `replay-start.settings` keys are `gpu` (`auto` or an advertised `identity`) and
  `desktopCaptureMethod` (`auto`, `dxgi`, `wgc`). Both default to `auto`. The older
  `gpuPreference` key accepts the stable ID and still honors the previous GPU-class hints.
  The classic WPF app retains its existing settings flow.
- DXGI enumerates physical adapters and attached outputs. Software and Microsoft Basic
  Render are excluded. A saved ID is `pci:<vendor>:<device>:<subsystem>:<name hash>`.
  Numeric components use lowercase hex and the name hash is SHA-256 of the trimmed,
  invariant-uppercase DXGI description encoded as UTF-8. Identical boards share an ID and
  are marked unselectable. `ownsDisplays` contains DXGI output device names such as
  `\\.\DISPLAY1`. The resolver matches the selected display by HMONITOR.
- `kind` is a hint. DXGI dedicated video memory of at least 512 MiB is classified as
  discrete. The threshold can misclassify UMA configurations and has no effect on selection.
- Automatic prefers the display owner, then the first physical adapter in DXGI order.
  OBS receives the current `EnumAdapters1` index in `obs_reset_video`. The engine checks
  the created D3D11 device's LUID against the fresh snapshot before creating sources.
  If enumeration is unavailable, Automatic lets OBS use its default adapter. A stale or
  ambiguous explicit ID returns `gpu-unavailable` or `gpu-ambiguous`. A mismatch at
  initialization returns `gpu-changed`. GPU changes apply on a fresh EngineHost launch.
- OBS 32.2.2 `monitor_capture` uses method values Auto 0, DXGI 1, WGC 2. The host checks
  the registered method property and WinRT support at start. DXGI also requires OBS's
  render adapter to expose the selected display. WGC readiness for borderless access is
  a preference hint for Automatic. Automatic otherwise prefers DXGI and can use the
  other eligible method if source creation fails or the source supplies no size within
  the readiness window. Explicit methods use one backend.
  Unsupported or incompatible methods return `capture-method-unavailable`. Changes
  apply on the next capture graph start. Core already stops the host on capture stop.
- The GPU setting selects the OBS render device. OBS and its plugins manage encoder
  devices. Shadowless queries registered encoders through `EncoderCapabilities` and
  preserves existing codec and encoder selection. `encoderDevice` reports that policy.
  Encoder availability is observed when OBS loads the plugins with a render device.
- GPU preferences remain local to Shadowless. Linux behavior follows the existing backend
  on Arch Linux and CachyOS. Windows 10 and 11 use the same resolver and probe path.

## Additive capabilities JSON

The EngineHost `caps` object adds the fields below. Before graph start `captureMethods`
reflects the pinned runtime files and OS support, `captureMethodsVerified` is false, and
`renderAdapter`, `activeCaptureMethod`, `activeEncoder` and `encoders` may be null.

```json
{
  "gpus": [{"id":"pci:8086:1234:abcd8086:c0512080d1b49846899bef6dcec6ce4a0d48ed5bf94de98b01a11da605bfd486","identity":"pci:8086:1234:abcd8086:c0512080d1b49846899bef6dcec6ce4a0d48ed5bf94de98b01a11da605bfd486","name":"Intel Graphics","vendorId":32902,"deviceId":4660,"subsystemId":2882371718,"luid":"0000000000001234","kind":"integrated","ownsDisplays":["\\\\.\\DISPLAY1"],"selectable":true}],
  "captureMethods":["auto","dxgi","wgc"], "captureMethodsVerified":true,
  "restartRequired":{"gpu":true,"captureMethod":true},
  "renderAdapter":{"id":"pci:8086:1234:abcd8086:c0512080d1b49846899bef6dcec6ce4a0d48ed5bf94de98b01a11da605bfd486","luid":"0000000000001234"},
  "activeCaptureMethod":"dxgi", "encoderDevice":"obs-managed", "activeEncoder":"obs_qsv11_v2",
  "encoders":[{"id":"obs_qsv11_v2","codec":"h264","family":"qsv"}]
}
```

Core maps these to `CaptureCapabilities.windows` with snake_case fields, plus existing
GPU and encoder catalog entries. Exposing `windows` through `capture-caps` still requires
`crates/core/src/ipc/capture.rs`. Persisting and applying client settings also requires
Core settings and IPC changes. Both are outside this implementation's file ownership.

## Evidence and limitations

- Static inspection used the pinned OBS [D3D11 renderer](https://github.com/obsproject/obs-studio/blob/32.2.2/libobs-d3d11/d3d11-subsystem.cpp), [Display Capture source](https://github.com/obsproject/obs-studio/blob/32.2.2/plugins/win-capture/duplicator-monitor-capture.c) and [video reset](https://github.com/obsproject/obs-studio/blob/32.2.2/libobs/obs.c).
- The managed EngineHost Release build, `--qa-protocol` including the mocked GPU resolver,
  and the Rust `x86_64-pc-windows-msvc` Core check passed. Linux ran 150 passing tests and
  one failure in the fake Discord test because the sandbox denied Unix socket bind.
- The bridge compiled to an object with Wine headers and MSVC compatibility macros.
  Windows DLL linking and actual Windows capture were outside local validation.
- OBS opens the capture session on its graphics tick after source creation. Support and
  creation checks leave frame delivery, device loss, encoding and protected content for
  Windows runtime verification. See [Windows display capture readiness](WINDOWS_CAPTURE_READINESS.md)
  for the startup gate, health diagnostics, and the pending hybrid hardware checks.

## Core and UI integration (Task D, 2026-12-09)
- **Settings keys** (Core, persisted in the settings file, applied at the next recorder start): `capture_gpu` = `auto` | stable identity, `capture_method` = `auto` | `dxgi` | `wgc`. `auto` removes the key. The identity must have the exact shape `pci:vvvv:dddd:ssssssss:<64 lower-case hex>`; indexes, vendor names or truncated values are rejected, never matched loosely. A stored value that is malformed (corrupt file) reads as Automatic; a well-formed but absent identity is kept and reported.
- **IPC:** `capture-caps` now carries `windows` (adapters with `selectable`, `capture_methods`, `capture_methods_verified`, `restart_required`, render adapter, active method, encoders) when the backend advertises it, `null` otherwise. `apply capture_gpu=... capture_method=...` validates against it: an identity that is not advertised or is not `selectable` (identical boards) and a method that is not advertised answer `unsupported`; on a backend without Windows capabilities (every Linux backend) any non-auto GPU/method is `unsupported`. `capture-effective` echoes `capture_gpu` and `capture_method`.
- **Host arguments:** `start_configured` writes `settings.gpu` and `settings.desktopCaptureMethod` untouched (no adjusting, no fallback); the host validates and answers with typed errors, which reach the UI as `Could not start ...: gpu-unavailable: ...` and are mapped to actions in Settings (gpu-unavailable, gpu-ambiguous, gpu-changed, gpu-video-init-failed, capture-method-unavailable, capture-method-init-failed, capture-display-unavailable).
- **UI:** Settings -> Video shows "Capture GPU" and "Capture method" only when the host advertised them (Windows). Automatic first and recommended, only detected adapters and advertised methods offered, identical boards listed nowhere (note explains), a saved but absent GPU displays as "Saved GPU not detected" with an explicit message, restart note when `restart_required`. Linux keeps the read-only "Recording GPU" line and shows no selector because GSR cannot honor one.
- **Identity and driver renames:** identity = `pci:<vendor>:<device>:<subsystem>:<sha256(name)>`. A driver update can rename the adapter and change only the hash. Strategy implemented: (1) exact identity match wins; (2) otherwise match the name-independent family `pci:vendor:device:subsystem:` and accept only when exactly one adapter has it; two or more stay `gpu-ambiguous`, none stays `gpu-unavailable`; a different subsystem or device is never accepted; (3) after a successful start Core compares the host's render adapter identity with the saved one and, only when the family is identical, stores the new identity. Not handled: replacing the board with a different model, or two identical boards (by design ambiguous). Residual risk: two different adapters sharing vendor, device and subsystem but not name would match only if one of them is absent; accepted because vendor+device+subsystem identify the hardware model.
- **Evidence:** Rust unit tests (settings strictness and persistence, identity migration helper, host-argument propagation), IPC round trips through a real Core socket with a Windows-advertising mock (validation, persistence, effective readback, Linux rejection), app unit tests for labels/hints, private-sway UI run with the mock advertising two adapters (menus, staging, Done, relaunch persistence, stale saved GPU message; captures in dev-artifacts/shadowless/captures-20261209-win-capture-ui), `cargo check --target x86_64-pc-windows-msvc` for workspace and app. The C# renamed-adapter fallback and its mocked QA cases were written without a local dotnet and are compiled and run only by CI (`--qa-protocol`). Not verified: any real Windows host, real adapters, real driver rename, restart behaviour on hardware.
