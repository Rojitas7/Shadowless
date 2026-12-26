// Bind the linked engine's AppContext.BaseDirectory references to the staged
// OBS root without changing the .NET host's application base directory.
global using AppContext = Shadowless.EngineAppContext;

using System.Diagnostics;
using System.Globalization;
using System.Reflection;
using System.Runtime.InteropServices;

namespace Shadowless;

internal static class EngineAppContext
{
    static EngineAppContext() =>
        NativeLibrary.SetDllImportResolver(typeof(ObsReplayEngine).Assembly, ResolveLibrary);

    internal static string BaseDirectory { get; set; } = System.AppContext.BaseDirectory;

    private static nint ResolveLibrary(string library, Assembly assembly, DllImportSearchPath? searchPath)
    {
        if (library is not (ObsNative.Library or "ShadowlessObsBridge.dll"))
            return 0;
        string directory = BaseDirectory;
        if (library == "ShadowlessObsBridge.dll" && File.Exists(Path.Combine(System.AppContext.BaseDirectory, library)))
            directory = System.AppContext.BaseDirectory;
        return NativeLibrary.Load(Path.Combine(directory, library), assembly,
            DllImportSearchPath.UseDllDirectoryForDependencies | DllImportSearchPath.SafeDirectories);
    }
}

internal static class AppDataPaths
{
    private static readonly string HostData = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "Shadowless", "EngineHost");

    internal static string ObsConfigDirectory { get; private set; } = Path.Combine(HostData, "obs");
    internal static string ObsPluginCacheDirectory { get; private set; } = Path.Combine(HostData, "obs-plugin-cache");

    internal static void ApplyCapturePaths(Config settings)
    {
        ObsConfigDirectory = settings.ObsConfigDirectory ?? Path.Combine(HostData, "obs");
        // The linked cache helper prunes old directories. Limit it to a
        // dedicated child even when the caller supplies a shared cache root.
        ObsPluginCacheDirectory = settings.ObsPluginCacheRoot is { } root
            ? Path.Combine(root, "Shadowless.EngineHost.obs-plugin-cache")
            : Path.Combine(HostData, "obs-plugin-cache");
    }
}

internal static class Localization
{
    internal static string CultureName { get; set; } = "en-US";

    // Resource keys are diagnostic details on this boundary. Clients localize
    // protocol error codes. OBS itself receives the actual startup locale.
    internal static string Text(string key) => key switch
    {
        "L.Engine.BufferUnexpectedStop" => "Replay buffer stopped unexpectedly.",
        "L.Engine.RecordingUnexpectedStop" => "Recording stopped unexpectedly.",
        _ => key,
    };
    internal static string Format(string key, params object[] values) =>
        key + " " + string.Join(", ", values.Select(value => Convert.ToString(value, CultureInfo.InvariantCulture)));
}

internal static class Log
{
    private static readonly object Gate = new();
    private static readonly string LogPath = ResolveLogPath();

    private static string ResolveLogPath()
    {
        try
        {
            string? overridePath = Environment.GetEnvironmentVariable("SHADOWLESS_ENGINE_LOG");
            if (!string.IsNullOrWhiteSpace(overridePath))
            {
                string? parent = Path.GetDirectoryName(overridePath);
                if (!string.IsNullOrWhiteSpace(parent))
                    Directory.CreateDirectory(parent);
                return overridePath;
            }
            string local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            if (string.IsNullOrWhiteSpace(local))
                return string.Empty;
            string dir = Path.Combine(local, "Shadowless", "state", "logs");
            Directory.CreateDirectory(dir);
            return Path.Combine(dir, "enginehost.log");
        }
        catch
        {
            return string.Empty;
        }
    }

    internal static void Write(string message)
    {
        Trace.WriteLine(message, "Shadowless.Engine");
        if (string.IsNullOrEmpty(LogPath))
            return;
        try
        {
            lock (Gate)
            {
                File.AppendAllText(LogPath, $"{DateTime.UtcNow:O} {message}{Environment.NewLine}");
            }
        }
        catch
        {
            // Never let diagnostic file I/O break capture.
        }
    }
}
