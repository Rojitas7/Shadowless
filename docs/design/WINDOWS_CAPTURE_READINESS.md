# Windows display capture readiness (W4)

The EngineHost and Core changes are implemented. W4 still needs physical validation on Windows 10 and 11, including a hybrid laptop. The managed fake-engine QA and the clip verifier fixtures can run on Linux.

## Failure path

EngineHost initializes libobs and resets video on the selected DXGI adapter. The 0.4 code then created `monitor_capture`, accepted the first nonzero source handle, started the video encoder and replay buffer, and acknowledged replay start. OBS opens DXGI or WGC on a later graphics tick. The compositor and encoder can advance while that source supplies no texture, and the replay muxer can write a valid file containing black frames. Automatic's source-creation fallback never covered that case.

The audit against `v0.3.3` found that the bridge passes OBS the raw `EnumAdapters1` index and verifies the actual D3D11 device LUID. The pinned source uses Auto 0, DXGI 1 and WGC 2, and the settings remain `method`, `monitor_id`, `capture_cursor` and `force_sdr`. The eligibility probe looks up the selected HMONITOR on OBS's actual render adapter. A confirmed cross-adapter display goes directly to WGC when available. A compatible DXGI output index can still fail to open duplication. [OBS D3D11 renderer](https://raw.githubusercontent.com/obsproject/obs-studio/32.2.2/libobs-d3d11/d3d11-subsystem.cpp), [DXGI output lookup](https://raw.githubusercontent.com/obsproject/obs-studio/32.2.2/libobs-d3d11/d3d11-duplicator.cpp), [Display Capture source](https://raw.githubusercontent.com/obsproject/obs-studio/32.2.2/plugins/win-capture/duplicator-monitor-capture.c)

## Readiness and health

- EngineHost begins at `initialised` after OBS startup and `configured` once the monitor source exists. With the source attached and the replay output started, it checks for positive width and height every 100 ms for up to 5 s per candidate. OBS 32.2.2 derives those dimensions from DXGI and WGC textures. The state becomes `ready` at the first positive size, and `recording` after the provisional replay window has been cleared and restarted. Codec and audio setup are reused across candidate attempts. [Display Capture source](https://raw.githubusercontent.com/obsproject/obs-studio/32.2.2/plugins/win-capture/duplicator-monitor-capture.c), [WinRT capture source](https://raw.githubusercontent.com/obsproject/obs-studio/32.2.2/libobs-winrt/winrt-capture.cpp)
- Automatic releases a timed-out source and tries the next eligible method. Exhaustion returns `capture-source-not-ready`. An eligible explicit method that fails returns `capture-method-init-failed` and `stage=source-ready`. An ineligible method returns `capture-method-unavailable`. A display that disappears during the readiness check returns `capture-display-unavailable`.
- Start and replay status carry optional `capture_stage` and `capture_ready_ms`. The time is elapsed from monitor selection through the first positive size, including any fallback. Start blocks until the state is `recording` or reports an error. Core continues to accept replies from older hosts that omit the stage. A readiness failure reaches the `capture-health` feed with its stage.
- The existing health loop detects a sustained 5 s loss of positive dimensions while the monitor source is active. OBS can suspend a hidden monitor source while a game hook is active, so that time does not count. A sustained loss reports `capture-source-lost` and a `failed` replay stage. Capture readiness and health never examine image content. Game-only capture, the legacy WPF startup path, and Linux have no monitor readiness gate.

## Windows owner validation

Use a 0.4 Windows candidate containing the updated EngineHost and Core. Use an interactive desktop, select Desktop for the capture source, and turn off capture overlays for the first pass. Have Python 3, `ffmpeg`, and `ffprobe` on `PATH`. Keep the Windows build, GPU models, driver versions, selected display, requested method, and the EngineHost `Display capture initialization` lines for each run. Record the time from the start request to the active UI state and the logged `capture_ready_ms`.

1. On a single-GPU Windows 10 or 11 machine, select the target display and set Capture GPU and Capture method to Automatic. Start Instant Clip and wait until the UI shows it is active. Move or scroll a large, brightly lit window continuously on that display for 10 seconds, then save a replay. Repeat with explicit DXGI and explicit WGC where advertised. Stop Instant Clip between runs so each test opens a fresh graph.
2. For each moving replay, run the verifier from the checkout and retain its JSON. Expect `PASS`, `duration_seconds` above 2, at least three distinct sampled frames, and a black ratio near zero. Play the saved clip and confirm it shows the intended display and has no black lead-in. To include the result in the kit report, pass the saved clip to the second command.

   ```powershell
   python .\tools\windows-kit\verify-clip.py 'C:\path\to\Replay.mp4'
   .\tools\windows-kit\run-kit.ps1 -SkipUi -ReplayClip 'C:\path\to\Replay.mp4'
   ```

3. On a hybrid laptop, select an internal display connected to its iGPU, and explicitly choose the dGPU as Capture GPU. Repeat the 10-second run with Automatic and with each explicit method. Automatic should open WGC when OBS's DXGI probe cannot see the display. If DXGI passes the eligibility check but never opens, expect a logged timeout and a ready WGC source. An explicit DXGI failure should report `capture-method-unavailable` or `capture-method-init-failed` at `source-ready`, according to where it failed. Check the render adapter and active method in host diagnostics.
4. On a setup where DXGI fails after the output lookup, start with explicit DXGI and confirm a visible failure at `source-ready` without an active recording or a WGC attempt. Try Automatic on the same setup and verify a saved WGC replay. RDP may reject DXGI at the earlier eligibility check.
5. Start on a selected secondary display and disable or unplug it during initialization. If the display has disappeared when readiness checks it, expect `capture-display-unavailable`. Repeat after a successful start and leave the display disconnected for at least 15 seconds. If OBS drops the source size for the sustained window, expect a capture health failure. Reconnect it, change the GPU or method in Settings, and start a fresh session.
6. On a truly black desktop, start capture and confirm that the UI still becomes active. A static black replay is expected to fail the offline motion check. Switch back to moving content and save a second clip to confirm the graph is still usable.

Real driver timing, restart cost, display loss behavior, preserved overlays, and saved frame quality remain to be verified. A surface can have valid dimensions while carrying protected content or a stale texture. The offline verifier is intended for the moving test scene and is separate from application health.
