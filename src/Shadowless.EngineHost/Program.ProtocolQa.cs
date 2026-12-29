using System.Text.Json;

namespace Shadowless.EngineHost;

public static partial class Program
{
    private static bool RunAudioModeQa()
    {
        bool passed = true;
        void Check(string name, bool success)
        {
            Console.WriteLine($"{(success ? "PASS" : "FAIL")} {name}");
            passed &= success;
        }

        Check("Runtime complement loss reports the device mix, with exclusion taking priority",
            ObsReplayEngine.ModeComplementFallback(false, false) == "PcDeviceMix" &&
            ObsReplayEngine.ModeComplementFallback(false, true) == "PcMutedForExclusion");
        Check("Runtime complement recovery clears the fallback",
            ObsReplayEngine.ModeComplementFallback(true, true) is null &&
            ObsReplayEngine.ModeComplementFallback(null, false) is null);

        var groups = new ModeAudioLayout("groups",
            [new("system", "PC"), new("game", "Game"), new("music", "Music"), new("microphone", "Microphone")]);
        var fallback = groups with { Tracks = [groups.Tracks[0], groups.Tracks[3]] };
        var policy = new ModeAudioLaunch(groups, fallback, true,
            [new("custom.exe", true, "music")], [new("tidal.exe", false, false)], [], null);
        string[] processes = ["DISCORD.EXE", "Spotify.EXE", "vlc.exe", "unknown.exe", "custom.exe", "tidal.exe"];
        ProcessAudioTarget[] targets = ModeAudioLaunch.GroupTargets(policy, groups, processes, "Spotify.exe").ToArray();
        Check("Groups routing prioritizes game, merges Chat, recognizes Music and rules, and only subtracts excluded apps",
            targets.SequenceEqual([
                new("spotify.exe", 2), new("vlc.exe", 3), new("custom.exe", 3), new("tidal.exe", ModeAudioLaunch.ExcludedTrack)
            ]));
        Check("Exclusion is distinct from separation: an excluded game or the own player is recorded nowhere",
            ModeAudioLaunch.GroupTargets(policy with { Disabled = ["Spotify"] }, groups,
                ["spotify.exe", "shadowless-app.exe", "unknown.exe"], "spotify.exe")
                .SequenceEqual([new("spotify.exe", ModeAudioLaunch.ExcludedTrack), new("shadowless-app.exe", ModeAudioLaunch.ExcludedTrack)]));
        Check("The own player is recorded again once the user includes it",
            !ModeAudioLaunch.GroupTargets(policy with { Choices = [new("Shadowless player", true, false)] }, groups,
                ["shadowless-app.exe"], "").Any());
        var single = new ModeAudioLayout("single", [new("mixed", "Mixed audio")]);
        Check("Single and Dual keep every included app on PC and only subtract excluded ones",
            ModeAudioLaunch.GroupTargets(policy, single, processes, "Spotify.exe")
                .SequenceEqual([new("tidal.exe", ModeAudioLaunch.ExcludedTrack)]));
        Check("Groups acquires new Chat targets and moves a former game back to its category",
            ModeAudioLaunch.GroupTargets(policy, groups with {
                Tracks = [new("system", "PC"), new("game", "Game"), new("chat", "Chat"), new("music", "Music")]
            }, ["discord.exe", "TEAMS.EXE", "Vesktop", "spotify.exe", "newgame.exe", "unknown.exe"], "NEWGAME")
                .SequenceEqual([new("discord.exe", 3), new("teams.exe", 3), new("vesktop.exe", 3),
                    new("spotify.exe", 4), new("newgame.exe", 2)]));
        Check("Groups fallback retains PC and the separately enabled microphone",
            policy.Resolve(AdvancedProcessAudioAvailability.UnsupportedWindowsVersion) == fallback &&
            policy.Resolve(AdvancedProcessAudioAvailability.SourceUnavailable) == fallback &&
            policy.Resolve(AdvancedProcessAudioAvailability.Available) == groups);

        var dual = new ModeAudioLayout("dual", fallback.Tracks);
        Check("Dual device mixers are available on Windows 10",
            OsCapabilities.For(new Version(10, 0, 19045), false)["separateMic"] is true &&
            (policy with { Requested = dual, NeedsProcessAudio = false })
                .Resolve(AdvancedProcessAudioAvailability.UnsupportedWindowsVersion) == dual);

        foreach (int fixedCount in new[] { 1, 2 })
        {
            var slots = new IndividualAudioSlots(fixedCount);
            slots.Observe([("first.exe", "First"), ("second.exe", "Second")]);
            slots.Observe([("third.exe", "Third"), ("fourth.exe", "Fourth"),
                ("fifth.exe", "Fifth"), ("sixth.exe", "Sixth")]);
            slots.Observe([("FIRST.EXE", "Renamed"), ("seventh.exe", "Seventh")]);
            Check($"Individual retains first-audio slots and reports overflow with {fixedCount} fixed tracks",
                slots.Tracks.Count == 6 - fixedCount &&
                slots.Tracks[0] == new ModeAudioTrack("application", "First", "first.exe") &&
                slots.Targets().Select(target => target.Track).SequenceEqual(Enumerable.Range(fixedCount + 1, 6 - fixedCount)) &&
                slots.Overflow.SequenceEqual(fixedCount == 1 ? ["Sixth", "Seventh"] : ["Fifth", "Sixth", "Seventh"]));
        }
        return passed;
    }

    private static async Task<int> RunProtocolQaAsync()
    {
        using var engine = new FakeEngine(new Version(10, 0, 19045));
        var protocol = new ProtocolSession(engine);
        long connection = 1;
        string directory = Path.GetTempPath();
        var settings = new
        {
            outputDirectory = directory,
            audioRoutingMode = "advanced",
            processAudioRoutes = new[] { new { executable = "fixture.exe", track = 2 } },
        };

        bool failures = !RunGpuQa() | !RunAudioModeQa();
        void Check(string name, bool passed)
        {
            Console.WriteLine($"{(passed ? "PASS" : "FAIL")} {name}");
            failures |= !passed;
        }

        async Task<JsonElement> Ask(object request)
        {
            JsonElement reply = default;
            int replies = 0;
            await protocol.HandleAsync(JsonSerializer.Serialize(request, WireJson), connection, () => Array.Empty<object>(), message =>
            {
                reply = JsonSerializer.SerializeToElement(message, WireJson);
                replies++;
                return Task.CompletedTask;
            });
            if (replies != 1)
                throw new InvalidOperationException($"Expected one reply, got {replies}.");
            return reply;
        }

        static bool Event(JsonElement reply, string expected, long id) =>
            reply.GetProperty("ev").GetString() == expected &&
            reply.GetProperty("id").GetInt64() == id;

        static bool Error(JsonElement reply, string expected, long id) =>
            Event(reply, "error", id) && reply.GetProperty("code").GetString() == expected;

        Check("save while stopped", Error(await Ask(new { cmd = "replay-save", id = 1 }), "replay-disabled", 1));
        Check("reject missing settings", Error(await Ask(new { cmd = "replay-start", id = 2 }), "invalid-settings", 2));
        Check("reject relative output path", Error(await Ask(new { cmd = "replay-start", id = 3,
            settings = new { outputDirectory = "relative" } }), "invalid-settings", 3));
        Check("reject nonnumeric request ID",
            (await Ask(new { cmd = "replay-stop", id = "bad" })).GetProperty("code").GetString() == "invalid-request-id");

        JsonElement started = await Ask(new { cmd = "replay-start", id = 4, generation = 0, settings });
        long generation = started.GetProperty("generation").GetInt64();
        Check("start reply and session generation", Event(started, "replay-start", 4) && generation == 1);
        Check("start cannot replace an active session",
            Error(await Ask(new { cmd = "replay-start", id = 5, generation, settings }), "already-running", 5));
        Check("save acceptance", Event(await Ask(new { cmd = "replay-save", id = 6, generation }), "replay-save", 6));
        Check("second save rejected while pending",
            Error(await Ask(new { cmd = "replay-save", id = 7, generation }), "save-pending", 7));

        JsonElement status = await Ask(new { cmd = "status", id = 42 });
        JsonElement replay = status.GetProperty("replay");
        JsonElement save = replay.GetProperty("save");
        Check("Windows 10 effective audio falls back to mixed",
            replay.GetProperty("audioFallback").GetString() == "UnsupportedWindowsVersion" &&
            replay.GetProperty("audio").GetProperty("mode").GetString() == "mixed");
        Check("status correlates the request and the pending save",
            Event(status, "status", 42) && status.GetProperty("lastRequestId").GetInt64() == 7 &&
            replay.GetProperty("state").GetString() == "active" && replay.GetProperty("savePending").GetBoolean() &&
            save.GetProperty("id").GetInt64() == 6 && save.GetProperty("gameExecutable").GetString() == "fixture.exe" &&
            save.GetProperty("path").ValueKind == JsonValueKind.Null);

        string clip = Path.Combine(directory, "fixture.mp4");
        engine.CompleteSave(clip);
        engine.ClientDisconnected();
        connection++;
        status = await Ask(new { cmd = "status", id = 43 });
        replay = status.GetProperty("replay");
        save = replay.GetProperty("save");
        Check("completed result survives reconnect",
            status.GetProperty("connection").GetInt64() == 2 && status.GetProperty("generation").GetInt64() == generation &&
            !replay.GetProperty("savePending").GetBoolean() && save.GetProperty("id").GetInt64() == 6 &&
            save.GetProperty("state").GetString() == "completed" && save.GetProperty("path").GetString() == clip);
        Check("duplicate save rejected across reconnect",
            Error(await Ask(new { cmd = "replay-save", id = 6, generation }), "duplicate-or-old-request", 6));

        bool lostReply = false;
        try
        {
            await protocol.HandleAsync("""{"cmd":"replay-save","id":8,"generation":1}""", connection,
                () => Array.Empty<object>(), _ => throw new IOException("fixture disconnected before reply"));
        }
        catch (IOException) { lostReply = true; }
        engine.ClientDisconnected();
        connection++;
        Check("lost acceptance cannot submit the same save again",
            lostReply && Error(await Ask(new { cmd = "replay-save", id = 8, generation }), "duplicate-or-old-request", 8));
        Check("stop reply", Event(await Ask(new { cmd = "replay-stop", id = 9, generation }), "replay-stop", 9));
        replay = (await Ask(new { cmd = "status" })).GetProperty("replay");
        save = replay.GetProperty("save");
        Check("stop settles the pending save",
            replay.GetProperty("state").GetString() == "stopped" && !replay.GetProperty("savePending").GetBoolean() &&
            save.GetProperty("id").GetInt64() == 8 && save.GetProperty("state").GetString() == "failed" &&
            save.GetProperty("error").GetProperty("code").GetString() == "replay-stopped");
        Check("stop is idempotent", Event(await Ask(new { cmd = "replay-stop", id = 10, generation }), "replay-stop", 10));

        started = await Ask(new { cmd = "replay-start", id = 11, generation,
            settings = new { outputDirectory = directory, captureSource = "game" } });
        long nextGeneration = started.GetProperty("generation").GetInt64();
        Check("restart advances generation", Event(started, "replay-start", 11) && nextGeneration == generation + 1);
        Check("old generation cannot stop the replacement",
            Error(await Ask(new { cmd = "replay-stop", id = 12, generation }), "stale-generation", 12));
        JsonElement waiting = (await Ask(new { cmd = "status" })).GetProperty("replay");
        Check("game detector reports waiting and clears the previous save",
            waiting.GetProperty("state").GetString() == "waiting-for-hook" &&
            waiting.GetProperty("save").ValueKind == JsonValueKind.Null &&
            Error(await Ask(new { cmd = "replay-save", id = 13, generation = nextGeneration }), "waiting-for-hook", 13));
        var layers = new[] { new CaptureOverlay { Id = "gif", FilePath = Path.Combine(directory, "team logo.gif"), Width = .4 } };
        Check("capture overlays update the current generation",
            Event(await Ask(new { cmd = "capture-overlays", id = 14, generation = nextGeneration, enabled = true, layers }),
                "capture-overlays", 14) && engine.EffectiveConfig is { CaptureOverlaysEnabled: true } overlayConfig &&
                overlayConfig.CaptureOverlays is [{ Id: "gif", Width: .4 }]);
        Check("stale overlay mutation cannot disable the current scene",
            Error(await Ask(new { cmd = "capture-overlays", id = 15, generation, enabled = false, layers }),
                "stale-generation", 15) && engine.EffectiveConfig is { CaptureOverlaysEnabled: true });
        Check("clean final stop", Event(await Ask(new { cmd = "replay-stop", id = 16, generation = nextGeneration }), "replay-stop", 16));

        DirectoryInfo output = Directory.CreateTempSubdirectory("shadowless-recording-qa-");
        try
        {
            using var recordingEngine = new FakeEngine(new Version(10, 0, 19045), writeFixtureClips: true);
            protocol = new ProtocolSession(recordingEngine);
            var recordingSettings = new { outputDirectory = output.FullName,
                captureOverlaysEnabled = true, captureOverlays = layers };
            JsonElement caps = (await Ask(new { cmd = "caps" })).GetProperty("caps");
            Check("recording protocol is advertised", caps.GetProperty("recordingProtocol").GetInt32() == 1 &&
                caps.GetProperty("recording").GetBoolean() && caps.GetProperty("pause").GetBoolean());
            Check("start standalone recording", Event(await Ask(new { cmd = "replay-start", id = 1,
                generation = 0, mode = "recording", settings = recordingSettings }), "replay-start", 1));
            Check("overlay launch settings reach standalone recording",
                recordingEngine.EffectiveConfig is { CaptureOverlaysEnabled: true } recordingConfig &&
                recordingConfig.CaptureOverlays is [{ Id: "gif", Width: .4 }]);
            Check("standalone recording has no replay", Error(await Ask(new { cmd = "replay-save", id = 2,
                generation = 1 }), "unsupported", 2));
            Check("pause recording", Event(await Ask(new { cmd = "recording-pause", id = 3,
                generation = 1, paused = true }), "recording-pause", 3));
            replay = (await Ask(new { cmd = "status" })).GetProperty("replay");
            Check("paused recording remains attached", replay.GetProperty("recordingActive").GetBoolean() &&
                replay.GetProperty("state").GetString() == "paused");
            Check("resume recording", Event(await Ask(new { cmd = "recording-pause", id = 4,
                generation = 1, paused = false }), "recording-pause", 4));
            Check("whole-session stop finalizes recording", Event(await Ask(new { cmd = "replay-stop", id = 5,
                generation = 1 }), "replay-stop", 5) && await HasRecordingReceipt(5, "stopped"));

            Check("combined mode starts replay alone", Event(await Ask(new { cmd = "replay-start", id = 6,
                generation = 1, mode = "both", settings = recordingSettings }), "replay-start", 6) &&
                !(await Ask(new { cmd = "status" })).GetProperty("replay").GetProperty("recordingActive").GetBoolean());
            Check("attach recording", Event(await Ask(new { cmd = "recording-set", id = 7,
                generation = 2, on = true }), "recording-set", 7));
            Check("combined pause is unsupported", Error(await Ask(new { cmd = "recording-pause", id = 8,
                generation = 2, paused = true }), "unsupported", 8));
            Check("save while recording", Event(await Ask(new { cmd = "replay-save", id = 9,
                generation = 2 }), "replay-save", 9));
            recordingEngine.CompleteSave(clip);
            Check("detach recording while replay remains active", Event(await Ask(new { cmd = "recording-set", id = 10,
                generation = 2, on = false }), "recording-set", 10) && await HasRecordingReceipt(10, "active"));
            replay = (await Ask(new { cmd = "status" })).GetProperty("replay");
            Check("recording receipt leaves replay receipt intact", replay.GetProperty("save").GetProperty("id").GetInt64() == 9 &&
                replay.GetProperty("save").GetProperty("state").GetString() == "completed");
            Check("stale recording command is fenced", Error(await Ask(new { cmd = "recording-set", id = 11,
                generation = 1, on = true }), "stale-generation", 11));
            Check("invalid recording state is rejected", Error(await Ask(new { cmd = "recording-set", id = 12,
                generation = 2, on = "true" }), "invalid-recording-state", 12));
            Check("stop combined fixture", Event(await Ask(new { cmd = "replay-stop", id = 13,
                generation = 2 }), "replay-stop", 13));
        }
        finally
        {
            output.Delete(recursive: true);
        }

        async Task<bool> HasRecordingReceipt(long id, string state)
        {
            JsonElement current = (await Ask(new { cmd = "status" })).GetProperty("replay");
            JsonElement receipt = current.GetProperty("recording");
            return current.GetProperty("state").GetString() == state && !current.GetProperty("recordingActive").GetBoolean() &&
                receipt.GetProperty("id").GetInt64() == id && receipt.GetProperty("state").GetString() == "completed" &&
                File.Exists(receipt.GetProperty("path").GetString());
        }

        using var modern = new FakeEngine(new Version(10, 0, 22631), writeFixtureClips: true);
        protocol = new ProtocolSession(modern);
        JsonElement catalog = await Ask(new { cmd = "audio-catalog", id = 1 });
        Check("audio catalog preserves endpoint and executable identities",
            Event(catalog, "audio-catalog", 1) && catalog.GetProperty("generation").GetInt64() == 0 &&
            catalog.GetProperty("entries").EnumerateArray().Any(entry => entry.GetProperty("kind").GetString() == "input" &&
                entry.GetProperty("id").GetString() == "fixture-mic") &&
            catalog.GetProperty("entries").EnumerateArray().Any(entry => entry.GetProperty("kind").GetString() == "application" &&
                entry.GetProperty("id").GetString() == "fixture.exe"));
        Check("start with all advanced audio tracks assigned", Event(await Ask(new
        {
            cmd = "replay-start", id = 1, generation = 0,
            settings = new
            {
                outputDirectory = directory, audioRoutingMode = "advanced",
                captureMicrophone = true, advancedMicrophoneTrack = 6,
                processAudioRoutes = Enumerable.Range(1, 5)
                    .Select(track => new { executable = $"fixture{track}.exe", track }),
            },
        }), "replay-start", 1));
        replay = (await Ask(new { cmd = "status" })).GetProperty("replay");
        JsonElement[] tracks = replay.GetProperty("audio").GetProperty("tracks").EnumerateArray().ToArray();
        Check("track exhaustion preserves application and mic assignments",
            replay.GetProperty("audioFallback").GetString() == "NoFreeSystemTrack" &&
            tracks.Length == 6 &&
            Enumerable.Range(1, 5).All(number => tracks.Any(track =>
                track.GetProperty("role").GetString() == "application" &&
                track.GetProperty("number").GetInt32() == number &&
                track.GetProperty("executable").GetString() == $"fixture{number}.exe")) &&
            tracks.Any(track => track.GetProperty("role").GetString() == "microphone" &&
                track.GetProperty("number").GetInt32() == 6));

        Check("stop advanced fixture", Event(await Ask(new { cmd = "replay-stop", id = 2, generation = 1 }),
            "replay-stop", 2));
        Check("parse separate game tracks and audio controls", Event(await Ask(new
        {
            cmd = "replay-start", id = 3, generation = 1,
            settings = new
            {
                outputDirectory = directory, audioRoutingMode = "simple", separateAudioTracks = true,
                captureSystemAudio = true, captureMicrophone = true,
                systemAudioDeviceId = " speakers ", microphoneDeviceId = " headset ",
                systemAudioVolume = 81, microphoneVolume = 62, microphoneBoostDb = 7,
                systemAudioMuted = true, microphoneMuted = true, audioCodec = "opus", audioBitrateKbps = 128,
                processAudioRoutes = new[] { new { executable = "Discord.EXE", track = 4, enabled = false } },
            },
        }), "replay-start", 3));
        Check("normalized audio controls reach the engine", modern.EffectiveConfig is
        {
            SystemAudioDeviceId: "speakers", MicrophoneDeviceId: "headset",
            SystemAudioVolume: 81, MicrophoneVolume: 62, MicrophoneBoostDb: 7,
            SystemAudioMuted: true, MicrophoneMuted: true,
            AudioCodec: "opus", AudioBitrateKbps: 128,
            ProcessAudioRoutes: [{ Executable: "discord.exe", Track: 4, Enabled: false }],
        });
        replay = (await Ask(new { cmd = "status" })).GetProperty("replay");
        tracks = replay.GetProperty("audio").GetProperty("tracks").EnumerateArray().ToArray();
        Check("separate audio keeps the system, detected game and mic slots",
            replay.GetProperty("audioFallback").ValueKind == JsonValueKind.Null &&
            tracks.Select(track => (track.GetProperty("number").GetInt32(), track.GetProperty("role").GetString()!))
                .SequenceEqual(new[] { (1, "system"), (2, "application"), (3, "microphone") }));

        using var noProcessSource = new FakeEngine(new Version(10, 0, 22631));
        protocol = new ProtocolSession(noProcessSource);
        Check("missing process source starts in mixed mode", Event(await Ask(new { cmd = "replay-start", id = 1, settings }),
            "replay-start", 1));
        replay = (await Ask(new { cmd = "status" })).GetProperty("replay");
        Check("missing process source reports its fallback",
            replay.GetProperty("audioFallback").GetString() == "SourceUnavailable" &&
            replay.GetProperty("audio").GetProperty("mode").GetString() == "mixed");
        Check("stop source-unavailable fixture", Event(await Ask(new { cmd = "replay-stop", id = 2, generation = 1 }),
            "replay-stop", 2));
        var pc = new ModeAudioTrack("system", "PC");
        var mic = new ModeAudioTrack("microphone", "Microphone");
        var individual = new ModeAudioLaunch(
            new("individual", [pc with { Title = "PC (other)" }, mic]), new("dual", [pc, mic]),
            true, [], [], [], null);
        Check("parse mode launch policy on the wire", Event(await Ask(new
        {
            cmd = "replay-start", id = 3, generation = 1,
            settings = new { outputDirectory = directory, captureMicrophone = true },
            recordingAudio = individual,
        }), "replay-start", 3));
        replay = (await Ask(new { cmd = "status" })).GetProperty("replay");
        JsonElement effectiveAudio = replay.GetProperty("audio");
        Check("missing process source selects the Individual device fallback before building the layout",
            replay.GetProperty("audioFallback").GetString() == "SourceUnavailable" &&
            effectiveAudio.GetProperty("recordingMode").GetString() == "dual" &&
            effectiveAudio.GetProperty("tracks").EnumerateArray()
                .Select(track => track.GetProperty("title").GetString()).SequenceEqual(["PC", "Microphone"]));
        Check("stop Individual fallback fixture", Event(await Ask(new { cmd = "replay-stop", id = 4, generation = 2 }),
            "replay-stop", 4));

        var deviceLayout = new ModeAudioLayout("dual", [pc, mic]);
        var deviceOnly = new ModeAudioLaunch(deviceLayout, deviceLayout, false, [], [], [], null);
        Check("Device Dual starts without a process-audio source", Event(await Ask(new
        {
            cmd = "replay-start", id = 5,
            settings = new { outputDirectory = directory, captureSystemAudio = true, captureMicrophone = true, microphoneMuted = true },
            recordingAudio = deviceOnly,
        }), "replay-start", 5));
        replay = (await Ask(new { cmd = "status" })).GetProperty("replay");
        tracks = replay.GetProperty("audio").GetProperty("tracks").EnumerateArray().ToArray();
        Check("Device Dual reports only PC and Microphone, with no isolation fallback",
            replay.GetProperty("audioFallback").ValueKind == JsonValueKind.Null &&
            tracks.Select(track => (track.GetProperty("number").GetInt32(), track.GetProperty("role").GetString(),
                track.GetProperty("title").GetString())).SequenceEqual([(1, "system", "PC"), (2, "microphone", "Microphone")]));
        Check("Device Dual accepts a replay save with the mic muted", Event(await Ask(new
            { cmd = "replay-save", id = 6, generation = 3 }), "replay-save", 6));

        var monitor = new FakeMonitorSource();
        using var monitorEngine = new FakeEngine(new Version(10, 0, 22631), monitor: monitor);
        protocol = new ProtocolSession(monitorEngine);
        JsonElement dxgiFallback = await Ask(new { cmd = "replay-start", id = 1,
            settings = new { outputDirectory = directory, desktopCaptureMethod = "dxgi" } });
        replay = (await Ask(new { cmd = "status" })).GetProperty("replay");
        Check("DXGI falls back cleanly to delayed WGC when DXGI stays at zero",
            Event(dxgiFallback, "replay-start", 1) &&
            dxgiFallback.GetProperty("capture_stage").GetString() == "recording" &&
            dxgiFallback.GetProperty("capture_ready_ms").GetInt64() == 500 &&
            replay.GetProperty("state").GetString() == "active");
        _ = await Ask(new { cmd = "replay-stop", id = 100, generation = dxgiFallback.GetProperty("generation").GetInt64() });
        monitor = new FakeMonitorSource();
        using var autoMonitorEngine = new FakeEngine(new Version(10, 0, 22631), monitor: monitor);
        protocol = new ProtocolSession(autoMonitorEngine);
        started = await Ask(new { cmd = "replay-start", id = 2, settings = new { outputDirectory = directory } });
        replay = (await Ask(new { cmd = "status" })).GetProperty("replay");
        Check("Auto acknowledges recording only after a delayed WGC fallback is ready",
            Event(started, "replay-start", 2) && started.GetProperty("capture_stage").GetString() == "recording" &&
            started.GetProperty("capture_ready_ms").GetInt64() == 500 &&
            replay.GetProperty("state").GetString() == "active" &&
            replay.GetProperty("capture_ready_ms").GetInt64() == 500);
        monitor.ForceZero = true;
        replay = (await Ask(new { cmd = "status" })).GetProperty("replay");
        Check("Brief zero-size gap keeps replay active", replay.GetProperty("state").GetString() == "active");
        monitor.Advance(300);
        replay = (await Ask(new { cmd = "status" })).GetProperty("replay");
        Check("Sustained loss of source dimensions changes replay to faulted",
            replay.GetProperty("state").GetString() == "faulted" &&
            replay.GetProperty("capture_stage").GetString() == "failed" &&
            replay.GetProperty("fault").GetString() == MonitorSourceReadiness.LostReason);
        Console.WriteLine("NOT RUN real OBS replay start/save/stop (requires an interactive Windows GPU fixture)");
        return failures ? 1 : 0;
    }
}

internal sealed class FakeMonitorSource
{
    private readonly MonitorSourceReadiness _readiness;
    private long _now;
    private long? _sizeAvailableAt;
    internal bool ForceZero { get; set; }

    internal FakeMonitorSource() => _readiness = new(() => _now, Advance, timeoutMs: 300);

    private bool HasSize => !ForceZero && _now >= _sizeAvailableAt;
    internal void Advance(int ms) => _now += ms;
    internal bool IsLost() => _readiness.IsLost(HasSize);

    internal long Start(string requested)
    {
        long started = _now;
        _readiness.IsLost(true);
        MonitorSourceReadiness.Select(requested, MonitorCapturePolicy.Resolve(requested, true, true, false), method =>
        {
            _sizeAvailableAt = method == MonitorCapturePolicy.Wgc ? _now + 200 : null;
            return _readiness.Wait(() => HasSize);
        });
        return _now - started;
    }
}
