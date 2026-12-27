using System.IO.Pipes;
using System.Runtime.InteropServices;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Text;
using System.Text.Json;
using Microsoft.Win32.SafeHandles;

namespace Shadowless.EngineHost;

/// <summary>
/// OS-level capability reply, also used by fake-engine fixtures. The active
/// graph supplies process-audio source availability.
/// </summary>
public static class OsCapabilities
{
    public const int ProcessLoopbackMinimumBuild = 20348;
    public const int WindowsGraphicsCaptureMinimumBuild = 18362;

    public static Dictionary<string, object?> For(Version os, bool processAudioSourcePresent, object? obs = null,
        bool recording = false)
    {
        bool wgc = os.Major > 10 || (os.Major == 10 && os.Build >= WindowsGraphicsCaptureMinimumBuild);
        bool loopbackOs = os.Major > 10 || (os.Major == 10 && os.Build >= ProcessLoopbackMinimumBuild);
        string availability = !loopbackOs ? "UnsupportedWindowsVersion" : processAudioSourcePresent ? "Available" : "SourceUnavailable";
        Dictionary<string, object?> caps = new()
        {
            ["os"] = os.ToString(),
            ["windowsGraphicsCapture"] = wgc,
            ["monitorCaptureMethod"] = wgc ? "wgc" : "auto",
            ["processAudio"] = availability == "Available",
            ["processAudioAvailability"] = availability,
            // Legacy Advanced fallback. Recording modes negotiate their own effective layouts.
            ["audioFallback"] = availability == "Available" ? "none" : "mixed",
            ["tracks"] = 6,
            ["separateMic"] = true,
            ["gameCapture"] = true,
            ["replay"] = true,
            ["recording"] = recording,
            ["pause"] = recording,
        };
        if (recording) caps["recordingProtocol"] = 1;
        if (obs is not null) caps["obs"] = obs;
        return caps;
    }
}

public static partial class Program
{
    private const int ProtocolVersion = 1;
    private const int MaxLineBytes = 64 * 1024;
    private const long MaxDiscardBytes = 1024 * 1024;
    private static readonly JsonSerializerOptions WireJson = new(JsonSerializerDefaults.Web)
    {
        UnmappedMemberHandling = System.Text.Json.Serialization.JsonUnmappedMemberHandling.Disallow,
    };

    [DllImport("kernel32.dll", ExactSpelling = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetNamedPipeClientProcessId(SafePipeHandle pipe, out uint clientProcessId);

    [DllImport("user32.dll", ExactSpelling = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool SetProcessDpiAwarenessContext(nint value);

    // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = ((DPI_AWARENESS_CONTEXT)-4)
    private static readonly nint DpiAwarenessContextPerMonitorAwareV2 = -4;

    private static void EnablePerMonitorV2DpiAwareness()
    {
        if (!OperatingSystem.IsWindows())
            return;
        try
        {
            bool ok = SetProcessDpiAwarenessContext(DpiAwarenessContextPerMonitorAwareV2);
            if (!ok)
                Shadowless.Log.Write("SetProcessDpiAwarenessContext(PerMonitorV2) returned false.");
        }
        catch (EntryPointNotFoundException)
        {
            // Pre-Windows 10 1703 build; leave default DPI awareness.
        }
    }

    public static async Task<int> Main(string[] args)
    {
        EnablePerMonitorV2DpiAwareness();
        if (args is ["--qa-gpu"]) return RunGpuQa() ? 0 : 1;
        if (args is ["--qa-protocol"]) return await RunProtocolQaAsync();

        string pipeName = "shadowless-engine-" + WindowsIdentity.GetCurrent().User!.Value;
        Version os = Environment.OSVersion.Version;
        string? runtimeDirectory = null;
        bool fakeReplay = false;
        bool requireObs = false;
        uint? expectedClientPid = null;
        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--pipe" when i + 1 < args.Length:
                    pipeName = args[++i];
                    break;
                // QA uses this override to exercise capability rules for different Windows builds.
                case "--os-version" when i + 1 < args.Length:
                    os = Version.Parse(args[++i]);
                    break;
                case "--qa-fake-replay":
                    fakeReplay = true;
                    break;
                case "--require-obs":
                    requireObs = true;
                    break;
                case "--client-pid":
                    if (i + 1 == args.Length || !uint.TryParse(args[++i], out uint pid) || pid == 0)
                        return 2;
                    expectedClientPid = pid;
                    break;
                case "--obs-runtime":
                    if (i + 1 == args.Length || string.IsNullOrWhiteSpace(args[i + 1]) ||
                        args[i + 1].StartsWith("--", StringComparison.Ordinal))
                    {
                        Console.Error.WriteLine("engine host: --obs-runtime requires the directory containing obs.dll");
                        return 2;
                    }
                    runtimeDirectory = args[++i];
                    break;
            }
        }
        long connections = 0;
        bool shutdown = false;
        if (fakeReplay && (requireObs || runtimeDirectory is not null))
        {
            Console.Error.WriteLine("engine host: the fake replay fixture cannot load OBS");
            return 2;
        }
        bool startSmokeProbe = runtimeDirectory is not null;
        if (!fakeReplay && runtimeDirectory is null && File.Exists(Path.Combine(AppContext.BaseDirectory, "obs.dll")))
            runtimeDirectory = AppContext.BaseDirectory;
        if (requireObs && runtimeDirectory is null)
        {
            Console.Error.WriteLine("engine host: obs.dll was not found beside the host");
            return 5;
        }
        // One server instance for the whole process lifetime (maxNumberOfServerInstances: 1 => a second host on the same name fails to start).
        // DACL = current user only. The pipe name stays reserved across client disconnects.
        NamedPipeServerStream server;
        try
        {
            // Explicit DACL: exactly the current user's SID. (PipeOptions.CurrentUserOnly alone grants the token OWNER, which is the
            // Administrators group for an elevated user: CI showed S-1-5-32-544.) Keep one allow ACE for the current user.
            var security = new PipeSecurity();
            security.AddAccessRule(new PipeAccessRule(WindowsIdentity.GetCurrent().User!,
                PipeAccessRights.ReadWrite | PipeAccessRights.CreateNewInstance, AccessControlType.Allow));
            server = NamedPipeServerStreamAcl.Create(pipeName, PipeDirection.InOut, 1, PipeTransmissionMode.Byte,
                PipeOptions.Asynchronous, 0, 0, security);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            Console.Error.WriteLine($"engine host: pipe '{pipeName}' is already served ({ex.Message})");
            return 3;
        }
        await using (server)
        {
            IEngine engine = runtimeDirectory is null ? new FakeEngine(os, fakeReplay) : new ObsRuntimeEngine(os, runtimeDirectory);
            var protocol = new ProtocolSession(engine);
            using CancellationTokenSource stopping = new CancellationTokenSource();

            void CancelHost(object? sender, ConsoleCancelEventArgs e)
            {
                e.Cancel = true;
                try { stopping.Cancel(); }
                catch (ObjectDisposedException) { /* the host already finished exiting */ }
            }

            try
            {
                Console.CancelKeyPress += CancelHost;
                try
                {
                    if (startSmokeProbe)
                        engine.SetRunning(true);
                    while (!shutdown)
                    {
                        await server.WaitForConnectionAsync(stopping.Token);
                        if (expectedClientPid is uint expected &&
                            (!GetNamedPipeClientProcessId(server.SafePipeHandle, out uint peer) || peer != expected))
                        {
                            server.Disconnect();
                            continue;
                        }
                        connections++;
                        shutdown = await ServeClientAsync(server, protocol, connections, stopping.Token);
                        if (!shutdown)
                        {
                            engine.ClientDisconnected();
                            server.Disconnect();
                        }
                    }
                }
                catch (OperationCanceledException) when (stopping.IsCancellationRequested) { }
                finally { engine.Dispose(); }
            }
            catch (HostTerminationException ex)
            {
                System.Diagnostics.Trace.WriteLine(ex);
                return 4;
            }
            finally { Console.CancelKeyPress -= CancelHost; }
        }
        return 0;
    }

    private static async Task<bool> ServeClientAsync(NamedPipeServerStream pipe, ProtocolSession protocol, long connection, CancellationToken cancellationToken)
    {
        var buffer = new byte[4096];
        using var line = new MemoryStream();
        long discarded = 0;
        async Task Send(object o)
        {
            using var deadline = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
            deadline.CancelAfter(TimeSpan.FromSeconds(5));
            byte[] b = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(o, WireJson) + "\n");
            await pipe.WriteAsync(b, deadline.Token);
            await pipe.FlushAsync(deadline.Token);
        }
        try
        {
            while (pipe.IsConnected)
            {
                int n = await pipe.ReadAsync(buffer, cancellationToken);
                if (n == 0) return false;
                for (int i = 0; i < n; i++)
                {
                    if (buffer[i] != (byte)'\n')
                    {
                        if (discarded > 0 || line.Length >= MaxLineBytes)
                        {
                            // Swallow the rest of the oversized line first: the pipe is unbuffered, so replying while
                            // the client is still blocked in its write would stall both sides until a timeout.
                            if (++discarded > MaxDiscardBytes) return false;   // endless garbage: drop silently
                            continue;
                        }
                        line.WriteByte(buffer[i]);
                        continue;
                    }
                    if (discarded > 0)
                    {
                        await Send(new { ev = "error", code = "oversized" });
                        return false;   // drop this client only; the host keeps running
                    }
                    string text = Encoding.UTF8.GetString(line.GetBuffer(), 0, (int)line.Length);
                    line.SetLength(0);
                    cancellationToken.ThrowIfCancellationRequested();
                    if (await protocol.HandleAsync(text, connection, () => DescribeAcl(pipe), Send)) return true;
                }
            }
        }
        catch (IOException) { /* client vanished */ }
        catch (OperationCanceledException) when (!cancellationToken.IsCancellationRequested) { /* reply deadline */ }
        return false;
    }

    private sealed class ProtocolSession(IEngine engine)
    {
        private long _generation;
        private long _lastRequestId;

        internal async Task<bool> HandleAsync(string text, long connection, Func<object> acl, Func<object, Task> send)
        {
            JsonDocument doc;
            try { doc = JsonDocument.Parse(text); }
            catch (JsonException) { await send(new { ev = "error", code = "malformed" }); return false; }
            using (doc)
            {
                JsonElement request = doc.RootElement;
                if (request.ValueKind != JsonValueKind.Object ||
                    !request.TryGetProperty("cmd", out var command) || command.ValueKind != JsonValueKind.String)
                {
                    await send(new { ev = "error", code = "malformed" });
                    return false;
                }
                string? cmd = command.GetString();
                switch (cmd)
                {
                    case "hello":
                        if (!TryReadInt(request, "v", out long version) || version != ProtocolVersion)
                        {
                            await send(new { ev = "error", code = "version", supported = ProtocolVersion });
                            return false;
                        }
                        await send(new { ev = "hello", v = ProtocolVersion, engine = engine.Name, connection, generation = _generation, lastRequestId = _lastRequestId });
                        return false;
                    case "caps": await send(new { ev = "caps", caps = engine.Capabilities() }); return false;
                    case "acl": await send(new { ev = "acl", entries = acl() }); return false;
                    case "audio-catalog":
                        if (!TryReadInt(request, "id", out long audioId) || audioId <= 0)
                            await send(new { ev = "error", code = "invalid-request-id", generation = _generation });
                        else
                            await send(new { ev = cmd, id = audioId, generation = _generation, entries = engine.AudioCatalog() });
                        return false;
                    case "status":
                        long? statusId = TryReadInt(request, "id", out long number) && number > 0 ? number : null;
                        if (statusId is null && request.TryGetProperty("id", out _))
                            await send(new { ev = "error", code = "invalid-request-id", generation = _generation });
                        else
                            await send(new { ev = "status", id = statusId, connection, pid = Environment.ProcessId, generation = _generation, lastRequestId = _lastRequestId, replay = engine.Status() });
                        return false;
                    case "replay-start":
                    case "replay-save":
                    case "replay-stop":
                    case "recording-set":
                    case "recording-pause":
                    case "capture-overlays":
                    case "replay-audio-update":
                        await HandleReplayAsync(cmd, request, send);
                        return false;
                    case "engine-start":
                    case "engine-stop":
                        string? error = engine.SetRunning(cmd == "engine-start");
                        if (error is null) await send(new { ev = cmd });
                        else await send(new { ev = "error", code = error });
                        return false;
                    case "shutdown":
                        engine.Dispose();
                        try { await send(new { ev = "bye" }); }
                        catch (IOException) { /* shutdown was requested before the client vanished */ }
                        catch (OperationCanceledException) { /* shutdown still takes effect */ }
                        return true;
                    default: await send(new { ev = "error", code = "unknown-command" }); return false;
                }
            }
        }

        private async Task HandleReplayAsync(string cmd, JsonElement request, Func<object, Task> send)
        {
            Task Error(EngineError error, long? id = null) =>
                send(new { ev = "error", id, generation = _generation, code = error.Code,
                    detail = error.Detail is { Length: > 1024 } detail ? detail[..1024] : error.Detail,
                    stage = error.Stage });

            if (!TryReadInt(request, "id", out long id) || id <= 0)
            {
                await Error(new("invalid-request-id"));
                return;
            }
            if (request.TryGetProperty("generation", out _) &&
                (!TryReadInt(request, "generation", out long generation) || generation != _generation))
            {
                await Error(new("stale-generation"), id);
                return;
            }
            if (id <= _lastRequestId)
            {
                await Error(new("duplicate-or-old-request"), id);
                return;
            }
            // Host-wide fencing survives reconnect and cannot grow with traffic.
            // Record the ID before handling the mutation, including rejection.
            _lastRequestId = id;
            EngineError? error = cmd switch
            {
                "replay-start" => StartReplay(request),
                "replay-save" => engine.ReplaySave(id),
                "recording-set" => TryReadBool(request, "on", out bool on)
                    ? engine.SetRecording(id, on) : new("invalid-recording-state"),
                "recording-pause" => TryReadBool(request, "paused", out bool paused)
                    ? engine.SetPaused(paused) : new("invalid-pause-state"),
                "capture-overlays" => SetCaptureOverlays(request),
                "replay-audio-update" => request.TryGetProperty("settings", out var audioSettings) &&
                    audioSettings.ValueKind == JsonValueKind.Object
                    ? engine.UpdateAudio(audioSettings) : new("invalid-settings"),
                _ => engine.ReplayStop(id),
            };
            if (error is not null)
                await Error(error, id);
            else if (cmd == "replay-start")
            {
                ReplayStatus status = engine.Status();
                await send(new { ev = cmd, id, generation = _generation,
                    capture_stage = status.CaptureStage, capture_ready_ms = status.CaptureReadyMs });
            }
            else
                await send(new { ev = cmd, id, generation = _generation });
        }

        private EngineError? SetCaptureOverlays(JsonElement request)
        {
            if (!TryReadBool(request, "enabled", out bool enabled) ||
                !request.TryGetProperty("layers", out var layers) ||
                layers.ValueKind != JsonValueKind.Array || layers.GetArrayLength() > 16)
                return new("invalid-overlay-scene");
            try
            {
                return engine.SetCaptureOverlays(enabled, CaptureOverlay.Normalize(layers.Deserialize<List<CaptureOverlay>>(WireJson)));
            }
            catch (JsonException)
            {
                return new("invalid-overlay-scene");
            }
        }

        private EngineError? StartReplay(JsonElement request)
        {
            CaptureSessionMode mode = CaptureSessionMode.Replay;
            if (request.TryGetProperty("mode", out var modeValue))
            {
                if (modeValue.ValueKind != JsonValueKind.String) return new("invalid-capture-mode");
                switch (modeValue.GetString())
                {
                    case "replay": break;
                    case "recording": mode = CaptureSessionMode.Recording; break;
                    case "both": mode = CaptureSessionMode.Both; break;
                    default: return new("invalid-capture-mode");
                }
            }
            if (!request.TryGetProperty("settings", out var value) || value.ValueKind != JsonValueKind.Object)
                return new("invalid-settings", "Expected a capture settings object.");
            Config? settings;
            ModeAudioLaunch? audio = null;
            try
            {
                settings = value.Deserialize<Config>(WireJson)?.Normalize();
                if (request.TryGetProperty("recordingAudio", out JsonElement policy))
                {
                    audio = policy.Deserialize<ModeAudioLaunch>(WireJson) ??
                        throw new ArgumentException("Expected a recording audio policy object.");
                    audio.Validate();
                    settings = settings?.WithMixedAudio();
                }
            }
            catch (Exception ex) when (ex is JsonException or ArgumentException or IOException or NotSupportedException)
            {
                return new("invalid-settings", ex.Message);
            }
            if (settings is null) return new("invalid-settings");
            EngineError? error = engine.ReplayStart(settings, mode, audio);
            if (error is null) _generation++;
            return error;
        }

        private static bool TryReadBool(JsonElement request, string property, out bool value)
        {
            value = false;
            if (!request.TryGetProperty(property, out var item) ||
                item.ValueKind is not (JsonValueKind.True or JsonValueKind.False))
                return false;
            value = item.GetBoolean();
            return true;
        }

        private static bool TryReadInt(JsonElement request, string property, out long value)
        {
            value = 0;
            return request.TryGetProperty(property, out var item) && item.ValueKind == JsonValueKind.Number &&
                item.TryGetInt64(out value);
        }
    }

    /// <summary>DACL of the pipe as Windows applied it: one entry per ACE (sid, allow/deny, rights).</summary>
    private static object DescribeAcl(NamedPipeServerStream pipe)
    {
        PipeSecurity sec = pipe.GetAccessControl();
        return sec.GetAccessRules(true, false, typeof(SecurityIdentifier)).Cast<PipeAccessRule>()
            .Select(r => new { sid = r.IdentityReference.Value, type = r.AccessControlType.ToString(), rights = r.PipeAccessRights.ToString() }).ToArray();
    }
}
