using System.Text.Json.Serialization;

namespace Shadowless.EngineHost;

internal interface IEngine : IDisposable
{
    string Name { get; }
    object Capabilities();
    IReadOnlyList<AudioCatalogEntry> AudioCatalog();
    string? SetRunning(bool running);
    void ClientDisconnected();
    EngineError? ReplayStart(Config settings, CaptureSessionMode mode, ModeAudioLaunch? audio = null);
    EngineError? ReplaySave(long id);
    EngineError? ReplayStop(long id);
    EngineError? SetRecording(long id, bool on);
    EngineError? SetPaused(bool paused);
    EngineError? SetCaptureOverlays(bool enabled, List<CaptureOverlay> layers);
    EngineError? UpdateAudio(System.Text.Json.JsonElement settings);
    ReplayStatus Status();
}

internal enum CaptureSessionMode { Replay, Recording, Both }

internal sealed record EngineError(string Code, string? Detail = null, string? Stage = null);

internal sealed record AudioCatalogEntry(string Kind, string Id, string Label, bool Default = false);

internal sealed record ReplayStatus(
    string State = "stopped",
    bool SavePending = false,
    ReplaySaveStatus? Save = null,
    int AvailableSeconds = 0,
    string? Fault = null,
    string? GameExecutable = null,
    string? Codec = null,
    string? AudioFallback = null,
    ReplayAudioPlan? Audio = null,
    [property: JsonPropertyName("capture_stage")] string? CaptureStage = null,
    [property: JsonPropertyName("capture_ready_ms")] long? CaptureReadyMs = null,
    bool RecordingActive = false,
    RecordingStopStatus? Recording = null,
    bool? PreferredMicrophoneAvailable = null,
    long DefaultOutputChanges = 0);

internal sealed record RecordingStopStatus(long Id, string State, string? Path = null, EngineError? Error = null,
    IReadOnlyList<string>? AudioTitles = null);

internal sealed record ReplayAudioTrack(int Number, string Role, string? Executable = null, string? Title = null);

internal sealed record ReplayAudioPlan(string Mode, IReadOnlyList<ReplayAudioTrack>? Tracks = null,
    string? RecordingMode = null, IReadOnlyList<string>? Overflow = null, int OverflowCount = 0)
{
    internal static ReplayAudioPlan FromMode(ModeAudioLayout layout, IReadOnlyList<ModeAudioTrack> inventory,
        IndividualAudioSlots? slots = null) => new(
            layout.Mode == "single" ? "mixed" : "tracks",
            inventory.Select((track, index) => new ReplayAudioTrack(index + 1, track.Kind, track.Executable, track.Title)).ToArray(),
            layout.Mode, slots?.Overflow, slots?.OverflowCount ?? 0);

    internal static ReplayAudioPlan From(Config effective, string? gameExecutable)
    {
        var tracks = new List<ReplayAudioTrack>();
        if (effective.AudioRoutingMode == "advanced")
        {
            tracks.AddRange(effective.ProcessAudioRoutes.Where(route => route.Enabled)
                .Select(route => new ReplayAudioTrack(route.Track, "application", route.Executable)));
            if (effective.CaptureSystemAudio)
                tracks.Add(new(effective.AdvancedSystemAudioTrack, "system"));
            if (effective.CaptureMicrophone)
                tracks.Add(new(effective.AdvancedMicrophoneTrack, "microphone"));
        }
        else if (ObsReplayEngine.UsesSeparateGameAudio(effective))
        {
            tracks.Add(new(1, "system"));
            if (!string.IsNullOrWhiteSpace(gameExecutable))
                tracks.Add(new(2, "application", gameExecutable));
            if (effective.CaptureMicrophone)
                tracks.Add(new(3, "microphone"));
        }
        else
        {
            return new("mixed");
        }
        return new("tracks", tracks);
    }
}

internal sealed record ReplaySaveStatus(
    long Id,
    string State,
    string? GameExecutable = null,
    string? Path = null,
    EngineError? Error = null,
    IReadOnlyList<string>? AudioTitles = null);

internal sealed class FakeEngine(Version os, bool writeFixtureClips = false, FakeMonitorSource? monitor = null) : IEngine
{
    private string _state = "stopped";
    private ReplaySaveStatus? _save;
    private Config? _effective;
    private ModeAudioLayout? _modeAudio;
    private string? _audioFallback;
    private int _pendingReads;
    private string? _captureStage;
    private long? _captureReadyMs;
    private CaptureSessionMode _mode;
    private bool _recording;
    private bool _paused;
    private RecordingStopStatus? _recordingStop;

    private AdvancedProcessAudioAvailability ProcessAudioAvailability =>
        ObsReplayEngine.DetectProcessAudioAvailability(os, sourceRegistered: writeFixtureClips);

    public string Name => "fake";
    internal Config? EffectiveConfig => _effective;
    public EngineError? SetCaptureOverlays(bool enabled, List<CaptureOverlay> layers)
    {
        if (_state == "stopped" || _effective is null) return new("replay-disabled");
        _effective = _effective with { CaptureOverlaysEnabled = enabled, CaptureOverlays = layers };
        return null;
    }
    public EngineError? UpdateAudio(System.Text.Json.JsonElement settings)
    {
        if (_state == "stopped" || _effective is null) return new("replay-disabled");
        return null;
    }
    public object Capabilities()
    {
        var caps = OsCapabilities.For(os, processAudioSourcePresent: writeFixtureClips, recording: writeFixtureClips);
        if (writeFixtureClips)
            caps["audioRouting"] = new { endpoints = true, applications = caps["processAudio"] is true };
        return caps;
    }
    public IReadOnlyList<AudioCatalogEntry> AudioCatalog() => writeFixtureClips
        ? [new("input", "fixture-mic", "Fixture microphone", true), new("application", "fixture.exe", "fixture.exe")]
        : [];
    public string? SetRunning(bool running) => "bad-state";
    public void ClientDisconnected() { }

    public EngineError? ReplayStart(Config settings, CaptureSessionMode mode, ModeAudioLaunch? audio = null)
    {
        if (_state != "stopped") return new("already-running");
        if (mode != CaptureSessionMode.Replay && !writeFixtureClips) return new("unsupported");
        if (mode == CaptureSessionMode.Replay && !settings.InstantClipEnabled) return new("replay-disabled");
        if (monitor is not null && settings.CaptureSource == "desktop")
        {
            try
            {
                _captureReadyMs = monitor.Start(settings.DesktopCaptureMethod);
                _captureStage = "recording";
            }
            catch (CaptureSelectionException error)
            {
                _captureStage = "failed";
                return new(error.Code, error.Message, error.Stage);
            }
        }
        _effective = ObsReplayEngine.ResolveAudioRoutingConfig(settings, ProcessAudioAvailability, out bool mixed);
        _effective = ObsReplayEngine.ResolveSystemTrack(_effective, out bool systemDropped);
        _modeAudio = audio?.Resolve(ProcessAudioAvailability);
        bool modeFallback = audio is not null && !ReferenceEquals(_modeAudio, audio.Requested);
        _audioFallback = systemDropped ? "NoFreeSystemTrack" :
            mixed || modeFallback ? ProcessAudioAvailability.ToString() : null;
        _mode = mode;
        _recording = mode == CaptureSessionMode.Recording;
        _recordingStop = null;
        _state = settings.CaptureSource == "game" && !_recording ? "waiting-for-hook" : "active";
        _save = null;
        return null;
    }

    public EngineError? ReplaySave(long id)
    {
        if (_state == "stopped") return new("replay-disabled");
        if (_mode == CaptureSessionMode.Recording) return new("unsupported");
        if (_state == "waiting-for-hook") return new("waiting-for-hook");
        if (_save?.State == "pending") return new("save-pending");
        _save = new ReplaySaveStatus(id, "pending", "fixture.exe");
        // Give the pipe fixtures a deterministic pending observation.
        _pendingReads = 3;
        return null;
    }

    // Completion can be controlled by QA without adding a wire command.
    internal void CompleteSave(string path) => _save = _save! with { State = "completed", Path = path };

    public EngineError? SetRecording(long id, bool on)
    {
        if (_state == "stopped") return new("replay-disabled");
        if (_mode != CaptureSessionMode.Both) return new("unsupported");
        if (_recording == on) return null;
        if (on)
        {
            _recording = true;
            _recordingStop = null;
            _state = "active";
        }
        else
            FinishRecording(id);
        return null;
    }

    public EngineError? SetPaused(bool paused)
    {
        if (_state == "stopped") return new("replay-disabled");
        if (_mode != CaptureSessionMode.Recording) return new("unsupported");
        _paused = paused;
        return null;
    }

    private void FinishRecording(long id)
    {
        _recording = _paused = false;
        try
        {
            string directory = _effective!.OutputDirectory;
            string path = Path.Combine(directory, $"Recording_fixture-{Guid.NewGuid():N}.mp4");
            Directory.CreateDirectory(directory);
            File.WriteAllText(path, "Synthetic EngineHost recording fixture");
            _recordingStop = new(id, "completed", Path: path);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            _recordingStop = new(id, "failed", Error: new("recording-stop-failed", ex.Message));
        }
    }

    public EngineError? ReplayStop(long id)
    {
        if (_recording) FinishRecording(id);
        if (_save?.State == "pending")
            _save = _save with { State = "failed", Error = new("replay-stopped") };
        _state = "stopped";
        _effective = null;
        _modeAudio = null;
        _captureStage = null;
        _captureReadyMs = null;
        return null;
    }

    public ReplayStatus Status()
    {
        if (writeFixtureClips && _save is { State: "pending" } save && _pendingReads-- == 0)
        {
            try
            {
                string directory = _effective!.OutputDirectory;
                Directory.CreateDirectory(directory);
                string path = Path.Combine(directory, $"fixture-{Guid.NewGuid():N}.mp4");
                File.WriteAllText(path, "Synthetic EngineHost replay fixture");
                CompleteSave(path);
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                _save = save with { State = "failed", Error = new("save-failed", ex.Message) };
            }
        }
        bool lost = _state == "active" && monitor?.IsLost() == true;
        return new(lost ? "faulted" : _paused ? "paused" : _state, _save?.State == "pending", _save,
            Fault: lost ? MonitorSourceReadiness.LostReason : null,
            AudioFallback: _effective is null ? null : _audioFallback,
            Audio: _modeAudio is { } audio ? ReplayAudioPlan.FromMode(audio, audio.Tracks)
                : _effective is null ? null : ReplayAudioPlan.From(_effective, "fixture.exe"),
            CaptureStage: lost ? "failed" : _captureStage, CaptureReadyMs: _captureReadyMs,
            RecordingActive: _recording, Recording: _recordingStop);
    }
    public void Dispose() => ReplayStop(0);
}
