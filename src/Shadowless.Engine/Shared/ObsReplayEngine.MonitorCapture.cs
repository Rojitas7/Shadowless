using Shadowless.Interop;

namespace Shadowless;

// Also used by EngineHost QA with a virtual clock and a fake source size.
internal sealed class MonitorSourceReadiness(Func<long> tick, Action<int> delay, int timeoutMs = 5000)
{
    internal const string LostReason =
        "capture-source-lost: stage=source-ready Display Capture stopped providing a video surface.";
    private long? _missingSince;

    internal bool Wait(Func<bool> hasSize, Func<bool>? abortEarly = null)
    {
        long deadline = tick() + timeoutMs;
        while (true)
        {
            long remaining = deadline - tick();
            if (remaining < 0) return false;
            if (hasSize()) return true;
            if (abortEarly?.Invoke() == true) return false;
            if (remaining == 0) return false;
            delay((int)Math.Min(20, remaining));
        }
    }

    internal bool IsLost(bool hasSize)
    {
        if (hasSize)
        {
            _missingSince = null;
            return false;
        }
        long now = tick();
        _missingSince ??= now;
        return now - _missingSince >= timeoutMs;
    }

    internal static long Select(string requested, IReadOnlyList<long> methods, Func<long, bool> trySource)
    {
        foreach (long method in methods)
            if (trySource(method)) return method;

        throw requested == "auto"
            ? new CaptureSelectionException("capture-source-not-ready",
                "Display Capture could not open the selected display with any available method.", "source-ready")
            : new CaptureSelectionException("capture-method-init-failed",
                $"Display Capture could not open the selected display using {requested.ToUpperInvariant()}.", "source-ready");
    }
}

public sealed partial class ObsReplayEngine
{
    private bool UsesMonitorReadiness => UseStableCaptureSelection && IsAutomaticCapture;
    private readonly MonitorSourceReadiness _monitorReadiness = new(() => Environment.TickCount64, Thread.Sleep);
    internal string? CaptureStage { get; private set; }
    internal long? CaptureReadyMs { get; private set; }
    internal bool MonitorSourceLost { get; private set; }

    private static bool HasVideoSize(nint source) => source != 0 &&
        ObsNative.obs_source_get_width(source) > 0 && ObsNative.obs_source_get_height(source) > 0;

    private bool HasMonitorVideoSize()
    {
        // The graphics tick can replace or free the session read by the size getters.
        ObsNative.obs_enter_graphics();
        try { return HasVideoSize(_desktopVideoSource); }
        finally { ObsNative.obs_leave_graphics(); }
    }

    private static void EnsureMonitorPresent(CaptureInterop.MonitorInfo monitor)
    {
        if (!CaptureInterop.EnumerateMonitors().Any(current => current.Handle == monitor.Handle &&
            string.Equals(current.DeviceId, monitor.DeviceId, StringComparison.OrdinalIgnoreCase)))
            throw new CaptureSelectionException("capture-display-unavailable",
                "The selected display changed during initialization. Start capture again.", "source-ready");
    }

    private void StartMonitorCapture()
    {
        CaptureInterop.MonitorInfo monitor = _captureMonitor!;
        long started = Environment.TickCount64;
        EnsureMonitorPresent(monitor);
        // In Auto mode: prefer DXGI when available on the same GPU (lowest overhead, no border);
        // on dual-GPU/Optimus cross-adapter setups CanDuplicate is false so Auto seamlessly selects WGC
        // (borderless when GraphicsCaptureAccessKind.Borderless was granted).
        IReadOnlyList<long> methods = MonitorCapturePolicy.Resolve(_config.DesktopCaptureMethod,
            AvailableMonitorMethods.Contains("dxgi") && ObsCaptureProbe.CanDuplicate(monitor.Handle),
            AvailableMonitorMethods.Contains("wgc") && monitor.Handle != 0,
            preferWgc: false);
        bool outputStarted = false;
        bool swappedSource = false;
        long selected = MonitorSourceReadiness.Select(_config.DesktopCaptureMethod, methods, method =>
        {
            string name = MonitorCapturePolicy.Name(method);
            long attemptStarted = Environment.TickCount64;
            ObsLogBridge.ResetCaptureAttemptErrors();
            _desktopVideoSource = CreateMonitorSourceWithMethod(monitor, method);
            Log.Write($"Display capture initialization: method={name}, " +
                $"requested={_config.DesktopCaptureMethod}, display={monitor.Index}, created={_desktopVideoSource != 0}.");
            if (_desktopVideoSource == 0)
            {
                EnsureMonitorPresent(monitor);
                return false;
            }
            CaptureStage = "configured";
            long createStarted = Environment.TickCount64;
            if (!outputStarted)
            {
                CreateSources();
                CreateEncoders();
                CreateOutput();
                outputStarted = true;
                Log.Write($"Display capture initialization: pipeline_create_ms={Environment.TickCount64 - createStarted}.");
            }
            else
            {
                _videoSource = _desktopVideoSource;
                ObsNative.obs_set_output_source(0, _videoSource);
                swappedSource = true;
            }

            long readyStarted = Environment.TickCount64;
            bool fastAbort = false;
            bool ready = _monitorReadiness.Wait(HasMonitorVideoSize, () =>
            {
                if (method == MonitorCapturePolicy.Dxgi && ObsLogBridge.SawFatalDxgiError)
                {
                    fastAbort = true;
                    return true;
                }
                return false;
            });
            EnsureMonitorPresent(monitor);
            if (ready)
            {
                Log.Write($"Display capture initialization: method={name}, stage=source-ready, source_ready_ms={Environment.TickCount64 - readyStarted}.");
                return true;
            }

            Log.Write($"Display capture initialization: method={name}, stage=source-ready, " +
                $"{(fastAbort ? "fast-failed" : "timed out")} after {Environment.TickCount64 - attemptStarted} ms; releasing source.");
            ObsNative.obs_set_output_source(0, 0);
            ObsNative.obs_source_remove(_desktopVideoSource);
            ObsNative.obs_source_release(_desktopVideoSource);
            _videoSource = _desktopVideoSource = 0;
            ObsNative.obs_wait_for_destroy_queue();
            return false;
        });
        ActiveMonitorMethod = MonitorCapturePolicy.Name(selected);
        CaptureReadyMs = Environment.TickCount64 - started;
        CaptureStage = "ready";
        Log.Write($"Display capture initialization: method={ActiveMonitorMethod}, stage=ready, capture_ready_ms={CaptureReadyMs}.");

        ApplyCaptureOverlays(_config.CaptureOverlaysEnabled, _config.CaptureOverlays);
        // Only restart the replay window if a fallback source was swapped in after the output started.
        if (swappedSource)
        {
            RestartReplayWindow();
        }
        _started = true;
        CaptureStage = "recording";
        Log.Write($"Display capture initialization: method={ActiveMonitorMethod}, stage=recording.");
    }
}
