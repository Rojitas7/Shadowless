using Shadowless.Interop;

namespace Shadowless.EngineHost;

internal sealed partial class ObsRuntimeEngine
{
    private sealed class ReplaySession(ObsReplayEngine engine, Config effectiveAudio, CaptureSessionMode mode)
    {
        internal readonly ObsReplayEngine Engine = engine;
        internal readonly CaptureSessionMode Mode = mode;
        internal Config EffectiveAudio = effectiveAudio;
        internal AudioDeviceNotifications? Devices;
        internal int DevicesChanged;
        internal long DefaultOutputChanges;
        internal string? Fault;
        internal PendingSave? Pending;
        internal long HealthCheckStarts;
        internal long NextCaptureCheck;
        internal long NextAudioCheck;
    }

    private sealed class PendingSave(ReplaySaveOperation operation)
    {
        internal readonly ReplaySaveOperation Operation = operation;
        internal bool WindowReset;
        internal bool TimedOut;
    }

    private ReplaySession? _session;
    private ReplaySaveStatus? _lastSave;
    private RecordingStopStatus? _lastRecording;
    private bool _captureStartFailed;

    public EngineError? ReplayStart(Config settings, CaptureSessionMode mode, ModeAudioLaunch? audio = null) =>
        Invoke(() => ReplayStartCore(settings, mode, audio), StartDeadline);
    public EngineError? ReplaySave(long id) => Invoke(() => ReplaySaveCore(id), StopDeadline);
    public EngineError? ReplayStop(long id) => Invoke(() => ReplayStopCore(id), StopDeadline);
    public EngineError? SetRecording(long id, bool on) => Invoke(() => SetRecordingCore(id, on), StopDeadline);
    public EngineError? SetPaused(bool paused) => Invoke(() => SetPausedCore(paused), StopDeadline);
    public EngineError? SetCaptureOverlays(bool enabled, List<CaptureOverlay> layers) => Invoke<EngineError?>(() =>
    {
        if (_session is not { } session) return new("replay-disabled");
        session.Engine.ApplyCaptureOverlays(enabled, layers);
        string warnings = session.Engine.OverlayWarnings;
        return warnings.Length == 0 ? null : new("overlay-load-failed", warnings);
    }, StopDeadline);
    public EngineError? UpdateAudio(System.Text.Json.JsonElement settings) => Invoke<EngineError?>(() =>
    {
        if (_session is not { } session) return new("replay-disabled");
        int? Int(string k) => settings.TryGetProperty(k, out var v) && v.TryGetInt32(out int i) ? i : null;
        bool? Bool(string k) => settings.TryGetProperty(k, out var v) && v.ValueKind is System.Text.Json.JsonValueKind.True or System.Text.Json.JsonValueKind.False ? v.GetBoolean() : null;
        bool? NoiseSuppression(string k)
        {
            if (!settings.TryGetProperty(k, out var v)) return null;
            if (v.ValueKind is System.Text.Json.JsonValueKind.True or System.Text.Json.JsonValueKind.False)
                return v.GetBoolean();
            if (v.ValueKind == System.Text.Json.JsonValueKind.String)
                return v.GetString()?.Trim().ToLowerInvariant() switch
                {
                    "on" or "true" or "1" or "standard" or "speex" or "rnnoise" => true,
                    "off" or "false" or "0" => false,
                    _ => null,
                };
            return null;
        }
        session.Engine.UpdateAudioControls(
            Int("systemAudioVolume"), Bool("systemAudioMuted"),
            Int("microphoneVolume"), Bool("microphoneMuted"), Int("microphoneBoostDb"),
            NoiseSuppression("microphoneNoiseSuppression"), Bool("microphoneAutoSensitivity"), Int("microphoneSensitivityDb"));
        return null;
    }, StopDeadline);
    public ReplayStatus Status() => Invoke(ReadReplayStatus, StopDeadline);

    private EngineError? ReplayStartCore(Config settings, CaptureSessionMode mode, ModeAudioLaunch? audio)
    {
        if (_session is not null) return new("already-running");
        if (mode == CaptureSessionMode.Replay && !settings.InstantClipEnabled) return new("replay-disabled");
        StopProbeAndUnload();
        _captureStartFailed = false;
        ObsReplayEngine? engine = null;
        try
        {
            LoadRuntime();
            EngineAppContext.BaseDirectory = _runtimeDirectory;
            AppDataPaths.ApplyCapturePaths(settings);
            Localization.CultureName = settings.ObsLocale;
            // Request WinRT Borderless WGC access before creating any OBS WGC source (Windows 10 >= 20348 / Win 11).
            // When granted, cross-adapter/dual-GPU laptops can capture via WGC without a yellow border;
            // when unsupported or denied, Auto still prefers DXGI to avoid the yellow border.
            bool wgcBorderlessReady = WgcBorderlessAccess.EnsureRequested(Log.Write);
            engine = new ObsReplayEngine(settings with { InstantClipEnabled = true }, windowsGraphicsCaptureReady: wgcBorderlessReady)
            {
                UseStableCaptureSelection = true,
                RecordingAudio = audio,
            };
            // Fault callbacks can arrive during start, before the session is published.
            var session = new ReplaySession(engine, settings, mode);
            engine.Faulted += reason => Interlocked.CompareExchange(ref session.Fault, reason, null);
            engine.Start(); // The linked engine cleans up a partially started graph.
            if (mode == CaptureSessionMode.Recording)
            {
                engine.StartRecording();
                engine.SetReplayBufferEnabled(false);
            }
            session.EffectiveAudio = engine.AudioRoutingFallback is null ? settings : settings.WithMixedAudio();
            if (engine.SystemAudioDropped)
                session.EffectiveAudio = session.EffectiveAudio.WithoutSystemAudio();
            session.HealthCheckStarts = Environment.TickCount64 + 8000;
            _session = session;
            _lastSave = null;
            _lastRecording = null;
        }
        catch (Exception ex)
        {
            // Failed starts can be retried with a new request. The owner keeps
            // the runtime fixed for the lifetime of its cached P/Invoke handles.
            try
            {
                engine?.Dispose();
                StopProbeAndUnload();
            }
            catch (Exception teardown)
            {
                throw new HostTerminationException("The OBS graph could not be torn down after a failed start.", teardown);
            }
            _captureStartFailed = settings.CaptureSource == "desktop";
            return ex is CaptureSelectionException selection
                ? new(selection.Code, selection.Message, selection.Stage)
                : new(mode == CaptureSessionMode.Recording ? "recording-start-failed" : "replay-start-failed", ex.Message);
        }

        bool followOutput = _session!.Engine.UsesDeviceAudioTracks && settings.CaptureSystemAudio
            && (string.IsNullOrWhiteSpace(settings.SystemAudioDeviceId) || settings.SystemAudioDeviceId == "default");
        if (settings.CaptureMicrophone || followOutput)
        {
            ReplaySession session = _session!;
            try
            {
                session.Devices = new AudioDeviceNotifications(
                    () => Interlocked.Exchange(ref session.DevicesChanged, 1),
                    followOutput ? () => Interlocked.Increment(ref session.DefaultOutputChanges) : null);
                Interlocked.Exchange(ref session.DevicesChanged, 1);
            }
            catch (Exception ex)
            {
                Log.Write($"Audio device notifications unavailable: {ex.Message}");
            }
        }
        return null;
    }

    private EngineError? ReplaySaveCore(long id)
    {
        if (_session is not { } session) return new("replay-disabled");
        if (session.Mode == CaptureSessionMode.Recording) return new("unsupported");
        if (session.Pending is not null) return new("save-pending");
        if (Volatile.Read(ref session.Fault) is { } fault) return new("replay-faulted", fault);
        if (session.Engine.IsRecordingPaused) return new("replay-paused");
        if (!session.Engine.IsActive)
            return new(session.Engine.IsGameCapture ? "waiting-for-hook" : "replay-disabled");
        try
        {
            ReplaySaveOperation operation = session.Engine.BeginSaveReplay();
            session.Pending = new PendingSave(operation);
            _lastSave = new ReplaySaveStatus(id, "pending", operation.GameExecutable,
                AudioTitles: CapturedTitles(session.Engine));
            return null;
        }
        catch (InvalidOperationException ex)
        {
            // Refresh and submission are part of BeginSaveReplay. A source
            // transition can change readiness after the checks above.
            string code = ex.Message switch
            {
                "L.Engine.SavePending" => "save-pending",
                "L.Engine.BufferStopped" => "replay-disabled",
                "L.Capture.PausedHint" => "replay-paused",
                _ => "save-rejected",
            };
            return new(code, ex.Message);
        }
    }

    private EngineError? SetRecordingCore(long id, bool on)
    {
        if (_session is not { } session) return new("replay-disabled");
        if (session.Mode != CaptureSessionMode.Both) return new("unsupported");
        ObsReplayEngine engine = session.Engine;
        if (engine.IsContinuousRecording == on) return null;
        if (!on)
        {
            EngineError? error = FinishRecording(session, id);
            // The request detached the output. The receipt separately reports
            // whether its file finalized, even if the muxer reported an error.
            return engine.IsContinuousRecording ? error : null;
        }
        if (Volatile.Read(ref session.Fault) is { } fault) return new("replay-faulted", fault);
        try
        {
            engine.StartRecording();
            _lastRecording = null;
            return null;
        }
        catch (Exception ex) when (ex is IOException or InvalidOperationException or UnauthorizedAccessException)
        {
            return new("recording-start-failed", ex.Message);
        }
    }

    private EngineError? SetPausedCore(bool paused)
    {
        if (_session is not { } session) return new("replay-disabled");
        if (session.Mode != CaptureSessionMode.Recording) return new("unsupported");
        if (Volatile.Read(ref session.Fault) is { } fault) return new("replay-faulted", fault);
        try
        {
            session.Engine.SetRecordingPaused(paused);
            return null;
        }
        catch (InvalidOperationException ex)
        {
            return new("recording-pause-failed", ex.Message);
        }
    }

    private EngineError? FinishRecording(ReplaySession session, long id)
    {
        ObsReplayEngine engine = session.Engine;
        try
        {
            engine.StopRecording();
            _lastRecording = new(id, "completed", Path: engine.RecordingPath,
                AudioTitles: CapturedTitles(engine));
            return null;
        }
        catch (Exception ex) when (ex is IOException or InvalidOperationException)
        {
            var error = new EngineError("recording-stop-failed", ex.Message);
            _lastRecording = new(id, "failed", Error: error);
            return error;
        }
    }

    private void MaintainReplay()
    {
        if (_session is not { } session) return;
        if (session.Pending is { TimedOut: false } pending)
        {
            SettleSave(session, pending, stopping: false);
            // A capture transition can stop a sleeping Game Capture output.
            // Hold it in place while the muxer owns a save.
            if (session.Pending is not null) return;
        }
        if (Volatile.Read(ref session.Fault) is not null || session.Pending is not null) return;

        long now = Environment.TickCount64;
        if (now < session.NextCaptureCheck) return;
        session.NextCaptureCheck = now + 500;
        var engine = session.Engine;
        try
        {
            engine.RefreshCaptureState();
            if (now >= session.HealthCheckStarts && !engine.IsHealthy)
            {
                string reason = engine.MonitorSourceLost
                    ? MonitorSourceReadiness.LostReason
                    : "OBS capture is unhealthy.";
                Log.Write(reason);
                Interlocked.CompareExchange(ref session.Fault, reason, null);
            }
        }
        catch (Exception ex)
        {
            Interlocked.CompareExchange(ref session.Fault, ex.Message, null);
        }

        try
        {
            if (Interlocked.Exchange(ref session.DevicesChanged, 0) != 0)
            {
                engine.RefreshSystemAudioDevice();
                engine.RefreshMicrophoneDevice();
            }
            if (engine.RequiresProcessAudioMonitoring && now >= session.NextAudioCheck)
            {
                session.NextAudioCheck = now + (engine.ModeAudioSlots is null ? 1000 : 500);
                engine.ReconcileProcessAudio(ProcessSnapshot.Capture());
            }
        }
        catch (Exception ex)
        {
            Log.Write($"Audio monitor update failed: {ex.Message}");
        }
    }

    private void SettleSave(ReplaySession session, PendingSave pending, bool stopping)
    {
        Task<string> completion = pending.Operation.Completion;
        ReplaySaveStatus save = _lastSave!;
        if (!stopping && !pending.WindowReset)
        {
            try
            {
                if (completion.IsCompletedSuccessfully ||
                    (!completion.IsCompleted && session.Engine.HasSaveSnapshotStarted(pending.Operation)))
                {
                    pending.WindowReset = true;
                    session.Engine.ResetReplayWindow();
                }
            }
            catch (Exception ex)
            {
                // A finalized clip remains usable if resetting the next replay window fails.
                pending.WindowReset = true;
                Interlocked.CompareExchange(ref session.Fault, ex.Message, null);
            }
        }

        if (!completion.IsCompleted)
        {
            if (stopping)
                _lastSave = save with { State = "failed", Error = new("replay-stopped") };
            return;
        }

        try
        {
            string path = completion.GetAwaiter().GetResult();
            _lastSave = save with { State = "completed", Path = path };
        }
        catch (TimeoutException ex)
        {
            // OBS can finish after its managed wait times out. Preserve the
            // busy fence until teardown, so a retry never overlaps that muxer.
            pending.TimedOut = true;
            _lastSave = save with { State = "unknown-result", Error = new("save-timeout", ex.Message) };
            return;
        }
        catch (Exception ex)
        {
            _lastSave = save with { State = "failed", Error = new("save-failed", ex.Message) };
        }
        session.Pending = null;
    }

    private ReplayStatus ReadReplayStatus()
    {
        if (_session is not { } session)
            return new(Save: _lastSave, CaptureStage: _captureStartFailed ? "failed" : null, Recording: _lastRecording);
        ObsReplayEngine engine = session.Engine;
        string? fault = Volatile.Read(ref session.Fault);
        bool active = engine.IsActive;
        string state = fault is not null ? "faulted" :
            engine.IsRecordingPaused ? "paused" :
            active ? "active" :
            engine.IsGameCapture ? "waiting-for-hook" : "inactive";
        string? fallback = engine.SystemAudioDropped ? "NoFreeSystemTrack"
            : engine.ModeAudioFallback ?? engine.AudioRoutingFallback?.ToString();
        return new(state, session.Pending is not null, _lastSave, engine.AvailableReplaySeconds,
            fault, engine.ActiveGameExecutable, engine.ActiveCodec, fallback,
            engine.EffectiveModeAudio is { } audio
                ? ReplayAudioPlan.FromMode(audio, engine.ModeAudioInventory(), engine.ModeAudioSlots)
                : ReplayAudioPlan.From(session.EffectiveAudio, engine.ActiveGameExecutable),
            fault is not null && engine.CaptureStage is not null ? "failed" : engine.CaptureStage,
            engine.CaptureReadyMs, engine.IsContinuousRecording, _lastRecording,
            engine.UsesDeviceAudioTracks && session.EffectiveAudio.CaptureMicrophone
                ? engine.PreferredMicrophoneAvailable : null,
            Volatile.Read(ref session.DefaultOutputChanges));
    }

    private static string[]? CapturedTitles(ObsReplayEngine engine) => engine.EffectiveModeAudio is null
        ? null : engine.ModeAudioInventory().Select(track => track.Title).ToArray();

    private EngineError? ReplayStopCore(long id)
    {
        _captureStartFailed = false;
        if (_session is not { } session) return null;
        _session = null;
        try { session.Devices?.Dispose(); }
        catch (Exception ex) { Log.Write($"Microphone monitor teardown: {ex.Message}"); }

        try
        {
            EngineError? recordingError = session.Engine.IsContinuousRecording ? FinishRecording(session, id) : null;
            // The linked Dispose logs replay finalization errors. Releasing the
            // replay output explicitly exposes the same error to the caller.
            session.Engine.SetReplayBufferEnabled(false);
            return recordingError;
        }
        catch (Exception ex) when (ex is IOException or InvalidOperationException)
        {
            return new("replay-stop-failed", ex.Message);
        }
        finally
        {
            // Replay output teardown disconnects the saved callback. Observe
            // any completion that won that race before disposing the graph.
            if (session.Pending is { TimedOut: false } pending)
                SettleSave(session, pending, stopping: true);
            if (session.Pending is { } abandoned)
            {
                // Dispose settles the libobs-backed task after we stop tracking it.
                _ = abandoned.Operation.Completion.ContinueWith(task => { _ = task.Exception; },
                    CancellationToken.None, TaskContinuationOptions.OnlyOnFaulted | TaskContinuationOptions.ExecuteSynchronously,
                    TaskScheduler.Default);
            }
            try
            {
                session.Engine.Dispose();
                StopProbeAndUnload();
            }
            catch (Exception ex)
            {
                throw new HostTerminationException("The OBS graph could not be torn down.", ex);
            }
        }
    }
}
