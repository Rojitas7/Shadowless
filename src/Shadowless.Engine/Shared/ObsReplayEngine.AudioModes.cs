using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using NAudio.CoreAudioApi;
using NAudio.CoreAudioApi.Interfaces;
using Shadowless.Interop;

namespace Shadowless;

internal sealed record ModeAudioTrack(string Kind, string Title, string? Executable = null);

internal sealed record ModeAudioLayout(string Mode, ModeAudioTrack[] Tracks)
{
    internal int Mixer(string kind) => Array.FindIndex(Tracks, track => track.Kind == kind) + 1;
}

internal sealed record ModeAudioRule(string Pattern, bool Exact, string Group);
internal sealed record ModeAudioChoice(string Executable, bool Included, bool Game);

internal sealed record ModeAudioLaunch(
    ModeAudioLayout Requested, ModeAudioLayout Fallback, bool NeedsProcessAudio,
    ModeAudioRule[] Rules, ModeAudioChoice[] Choices, string[] Disabled, string? SelectedGame)
{
    // The fixed policy and titles come from contracts::planned_tracks. The host confirms
    // availability after loading libobs, before it creates any capture sources or outputs.
    internal ModeAudioLayout Resolve(AdvancedProcessAudioAvailability availability) =>
        NeedsProcessAudio && availability != AdvancedProcessAudioAvailability.Available ? Fallback : Requested;

    internal void Validate()
    {
        static bool ValidLayout(ModeAudioLayout? layout) =>
            layout is { Mode: "single" or "dual" or "groups" or "individual", Tracks.Length: <= 5 } &&
            layout.Tracks.All(track => track is { Kind: "mixed" or "system" or "game" or "chat" or "music" or "microphone",
                Title.Length: > 0 and <= 256, Executable: null }) &&
            layout.Tracks.Select(track => track.Kind).Distinct().Count() == layout.Tracks.Length &&
            (layout.Mode != "single" || layout.Tracks.All(track => track.Kind == "mixed"));
        if (!ValidLayout(Requested) || !ValidLayout(Fallback) ||
            Rules is null || Rules.Any(rule => rule?.Pattern is not { Length: > 0 }) ||
            Choices is null || Choices.Any(choice => choice?.Executable is not { Length: > 0 }) ||
            Disabled is null || Disabled.Any(name => name is null))
            throw new ArgumentException("Invalid recording audio layout or classification preferences.");
    }

    private static string AppName(string? executable) =>
        Path.GetFileNameWithoutExtension(Config.NormalizeExecutableName(executable));

    // Target track for an excluded app: only its inverted copy is mixed into PC (track 1), so it is recorded nowhere.
    // PC itself is the complement and never a positive target, so track 1 is free to mean "excluded".
    internal const int ExcludedTrack = 1;
    // Shadowless's own player (contracts::OWN_PLAYER_AUDIO_NAME on Linux) is identified by its process on Windows.
    private const string OwnPlayerExecutable = "shadowless-app";
    private const string OwnPlayerName = "Shadowless player";

    // Mirrors AppAudioPreferences::classify for Windows executable identities, with the live detected game taking
    // precedence over categories. Exclusion wins over everything: an excluded app is never recorded, in any mode.
    private string Group(string executable, string detectedGame)
    {
        string name = AppName(executable);
        ModeAudioChoice? choice = Choices.FirstOrDefault(choice => AppName(choice.Executable) == name ||
            name == OwnPlayerExecutable && string.Equals(choice.Executable, OwnPlayerName, StringComparison.OrdinalIgnoreCase));
        bool included = choice?.Included ?? (!Disabled.Any(disabled => AppName(disabled) == name) && name != OwnPlayerExecutable);
        if (!included)
            return "excluded";
        if (name == AppName(detectedGame) && name.Length != 0)
            return "game";
        if (choice?.Game == true || (name == AppName(SelectedGame) && name.Length != 0 && choice is null))
            return "game";

        ModeAudioRule? rule = Rules.FirstOrDefault(rule => (choice?.Game != false || rule.Group != "game") &&
            (rule.Exact ? name == AppName(rule.Pattern) :
                name.Contains(rule.Pattern, StringComparison.OrdinalIgnoreCase) ||
                executable.Contains(rule.Pattern, StringComparison.OrdinalIgnoreCase)));
        if (rule is not null)
            return rule.Group;
        if (name == "teams" || ChatNames.Any(name.Contains))
            return "chat";
        return MusicNames.Any(name.Contains) ? "music" : "system";
    }

    // The contracts crate keeps its builtin aliases private.
    private static readonly string[] ChatNames = [
        "discord", "teamspeak", "microsoft teams", "ms-teams", "zoom", "mumble", "slack", "skype",
        "vesktop", "webrtc voiceengine",
    ];
    private static readonly string[] MusicNames = [
        "spotify", "mpv", "vlc", "rhythmbox", "strawberry", "tidal", "audacious", "clementine", "foobar2000",
    ];

    internal static IReadOnlyList<ProcessAudioTarget> GroupTargets(
        ModeAudioLaunch policy, ModeAudioLayout layout, IEnumerable<string> executables, string detectedGame) =>
        executables.Select(Config.NormalizeExecutableName).Where(executable => executable.Length > 0)
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .Select(executable =>
            {
                string group = policy.Group(executable, detectedGame);
                return new ProcessAudioTarget(executable, group == "excluded" ? ExcludedTrack
                    : group == "system" ? 0 : layout.Mixer(group));
            })
            .Where(target => target.Track != 0).ToArray();
}

internal sealed class IndividualAudioSlots(int fixedCount)
{
    private readonly HashSet<string> _seen = new(StringComparer.OrdinalIgnoreCase);
    private readonly List<ModeAudioTrack> _tracks = [];
    private readonly List<string> _overflow = [];
    internal IReadOnlyList<ModeAudioTrack> Tracks => _tracks;
    internal IReadOnlyList<string> Overflow => _overflow;
    internal int OverflowCount => _seen.Count - _tracks.Count;
    internal bool HasSeen(string executable) => _seen.Contains(executable);

    internal void Observe(IEnumerable<(string Executable, string DisplayName)> applications)
    {
        foreach (var (executable, displayName) in applications)
        {
            if (!_seen.Add(executable))
                continue;
            if (fixedCount + _tracks.Count < 6)
                _tracks.Add(new("application", displayName, executable));
            // Keep the protocol frame bounded even for very long sessions.
            else if (_overflow.Count < 64)
                _overflow.Add(string.Concat(displayName.EnumerateRunes().Take(32)));
        }
    }

    internal IReadOnlyList<ProcessAudioTarget> Targets() => _tracks.Select((track, index) =>
        new ProcessAudioTarget(track.Executable!, fixedCount + index + 1)).ToArray();
}

public sealed partial class ObsReplayEngine
{
    internal ModeAudioLaunch? RecordingAudio { get; init; }
    internal bool UsesDeviceAudioTracks => RecordingAudio is { NeedsProcessAudio: false, Requested.Mode: "single" or "dual" };
    internal bool PreferredMicrophoneAvailable => _microphoneSource != 0 &&
        !string.IsNullOrEmpty(_microphoneDeviceId) &&
        (string.IsNullOrWhiteSpace(_config.MicrophoneDeviceId) || _config.MicrophoneDeviceId == "default" ||
            _config.MicrophoneDeviceId == _microphoneDeviceId);
    internal ModeAudioLayout? EffectiveModeAudio { get; private set; }
    internal IndividualAudioSlots? ModeAudioSlots { get; private set; }

    private bool _modeUsesProcesses;
    private readonly Dictionary<nint, nint> _modeAudioPairs = [];
    private bool? _modeComplementReady;
    private bool? _modeExclusionHold;

    internal string? ModeAudioFallback => ModeComplementFallback(_modeComplementReady, _modeExclusionHold == true);

    internal static string? ModeComplementFallback(bool? ready, bool excluded) =>
        ready == false ? (excluded ? "PcMutedForExclusion" : "PcDeviceMix") : null;

    internal ModeAudioTrack[] ModeAudioInventory() => EffectiveModeAudio is { } layout
        ? [.. layout.Tracks, .. ModeAudioSlots?.Tracks ?? []] : [];

    private void ResolveModeAudio()
    {
        if (RecordingAudio is not { } requested)
            return;
        ModeAudioLayout effective = requested.Resolve(ProcessAudioAvailability);
        EffectiveModeAudio = effective;
        _modeUsesProcesses = requested.NeedsProcessAudio && ReferenceEquals(effective, requested.Requested);
        if (_modeUsesProcesses && effective.Mode == "individual")
            ModeAudioSlots = new(effective.Tracks.Length);
        if (requested.NeedsProcessAudio && !_modeUsesProcesses)
        {
            AudioRoutingFallback = ProcessAudioAvailability;
            Log.Write($"Application audio is merged into PC ({ProcessAudioAvailability}).");
        }
    }

    private static uint ModeMicrophoneMixer(ModeAudioLayout layout)
    {
        int number = layout.Mixer("microphone");
        return MixerBit(number == 0 ? 1 : number); // Single or a microphone merged into PC.
    }

    private IReadOnlyList<ProcessAudioTarget> ModeAudioTargets(ProcessSnapshot snapshot)
    {
        if (ModeAudioSlots is { } slots)
        {
            var excluded = ModeAudioLaunch.GroupTargets(RecordingAudio!, EffectiveModeAudio!,
                snapshot.Nodes.Select(node => node.Executable), _activeGameExecutable)
                .Where(target => target.Track == ModeAudioLaunch.ExcludedTrack).ToArray();
            slots.Observe(ActiveAudioApplications(snapshot, slots).Where(app => !excluded.Any(target =>
                string.Equals(target.Executable, app.Executable, StringComparison.OrdinalIgnoreCase))));
            return [.. slots.Targets(), .. excluded];
        }
        return ModeAudioLaunch.GroupTargets(RecordingAudio!, EffectiveModeAudio!,
            snapshot.Nodes.Select(node => node.Executable), _activeGameExecutable);
    }

    private static IReadOnlyList<(string Executable, string DisplayName)> ActiveAudioApplications(
        ProcessSnapshot snapshot, IndividualAudioSlots slots)
    {
        var nodes = snapshot.Nodes.ToDictionary(node => node.Identity.ProcessId);
        var applications = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        using var endpoints = new MMDeviceEnumerator();
        foreach (var endpoint in endpoints.EnumerateAudioEndPoints(DataFlow.Render, DeviceState.Active))
        {
            using (endpoint)
            {
                try
                {
                    AudioSessionManager manager = endpoint.AudioSessionManager;
                    try
                    {
                        manager.RefreshSessions();
                        SessionCollection sessions = manager.Sessions;
                        for (int index = 0; index < sessions.Count; index++)
                        {
                            try
                            {
                                using AudioSessionControl session = sessions[index];
                                if (session.State != AudioSessionState.AudioSessionStateActive || session.IsSystemSoundsSession ||
                                    !nodes.TryGetValue(session.GetProcessID, out ProcessNode? node) ||
                                    slots.HasSeen(node.Executable) || applications.ContainsKey(node.Executable))
                                    continue;
                                applications.Add(node.Executable, ApplicationDisplayName(session, node));
                            }
                            catch (COMException) { } // A session may exit during enumeration.
                        }
                    }
                    finally { manager.Dispose(); }
                }
                catch (COMException) { } // An endpoint may disappear; continue enumerating.
            }
        }
        return applications.Select(app => (app.Key, app.Value)).ToArray();
    }

    private static string ApplicationDisplayName(AudioSessionControl session, ProcessNode node)
    {
        string? title = null;
        try { title = session.DisplayName; }
        catch (COMException) { }
        if (string.IsNullOrWhiteSpace(title) || title.StartsWith('@'))
        {
            try
            {
                using Process process = Process.GetProcessById((int)node.Identity.ProcessId);
                title = process.MainModule?.FileVersionInfo.FileDescription;
            }
            catch (Exception exception) when (exception is Win32Exception or InvalidOperationException or
                ArgumentException or NotSupportedException) { }
        }
        string executableName = Path.GetFileNameWithoutExtension(node.Executable);
        if (string.IsNullOrWhiteSpace(title) || title.StartsWith('@'))
            title = executableName;
        return string.Concat(title.Trim().EnumerateRunes().Take(96));
    }

    private nint CreateModeAudioPair(ProcessIdentity identity, int track)
    {
        if (track == ModeAudioLaunch.ExcludedTrack)
        {
            // Excluded: subtract it from PC and record it nowhere. The pair maps the source to itself.
            nint only = CreateProcessAudioSource(identity, 1, excludeTarget: false, invert: true);
            if (only != 0)
                _modeAudioPairs.Add(only, only);
            return only;
        }
        nint source = CreateProcessAudioSource(identity, track, excludeTarget: false);
        if (source == 0)
            return 0;
        try
        {
            // Keep the full loopback alive. Subtract only trees whose matching stem and
            // timestamped inverse are both capturing, so pending/failed routes stay on PC.
            nint subtraction = CreateProcessAudioSource(identity, 1, excludeTarget: false, invert: true);
            if (subtraction != 0)
            {
                _modeAudioPairs.Add(source, subtraction);
                return source;
            }
        }
        finally
        {
            if (!_modeAudioPairs.ContainsKey(source))
                DestroyProcessAudioSource(source);
        }
        return 0;
    }

    private ProcessAudioSourceStatus ReadModeAudioPairStatus(nint source)
    {
        ProcessAudioSourceStatus primary = ReadProcessAudioStatus(source);
        ProcessAudioSourceStatus subtraction = ReadProcessAudioStatus(_modeAudioPairs[source]);
        return primary.State == ProcessAudioSourceState.Capturing ? subtraction : primary;
    }

    private void DestroyModeAudioPair(nint source)
    {
        if (_modeAudioPairs.Remove(source, out nint subtraction) && subtraction != source)
            DestroyProcessAudioSource(subtraction);
        DestroyProcessAudioSource(source);
    }

    private void EnsureModeComplement()
    {
        try { ReconcileSeparateSystemAudio(null); }
        catch (InvalidOperationException) { } // The device source remains active and the next reconcile retries.
    }

    private static bool ModeSourceCapturing(nint source) =>
        source != 0 && TryReadProcessAudioStatus(source, out ProcessAudioSourceStatus status) &&
        status.State == ProcessAudioSourceState.Capturing;

    private void ApplyModeAudioLevels()
    {
        bool ready = ModeSourceCapturing(_separateSystemSource);
        if (_modeComplementReady != ready)
        {
            if (!ready)
                Log.Write("Process audio complement is unavailable; using the output device until it recovers.");
            _modeComplementReady = ready;
        }
        float gain = SystemAudioGain;
        // An excluded app is running (a subtraction-only pair) and the complement is not capturing: the device mix
        // would contain it, so PC stays silent until the complement recovers. Exclusion wins over completeness.
        bool excludedRunning = _modeAudioPairs.Any(pair => pair.Key == pair.Value);
        if (!ready && excludedRunning && _modeExclusionHold != true)
            Log.Write("PC audio is held silent: an excluded application is running and the process complement is unavailable.");
        _modeExclusionHold = !ready && excludedRunning;
        if (_systemAudioSource != 0)
            ObsNative.obs_source_set_volume(_systemAudioSource, ready || excludedRunning ? 0 : gain);
        if (_separateSystemSource != 0)
            ObsNative.obs_source_set_volume(_separateSystemSource, ready ? gain : 0);
        foreach ((nint source, nint subtraction) in _modeAudioPairs)
        {
            bool paired = ready && ModeSourceCapturing(source) && ModeSourceCapturing(subtraction);
            ObsNative.obs_source_set_volume(source, paired ? gain : 0);
            ObsNative.obs_source_set_volume(subtraction, paired ? gain : 0);
        }
    }
}
