using System.Runtime.InteropServices;

namespace Shadowless;

internal static class ObsLogBridge
{
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate void LogCallback(
        int level,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string message);

    private static readonly LogCallback Callback = Write;

    [DllImport("ShadowlessObsBridge.dll", CallingConvention = CallingConvention.Cdecl)]
    [return: MarshalAs(UnmanagedType.I1)]
    private static extern bool shadowless_install_obs_log_handler(LogCallback callback);

    [DllImport("ShadowlessObsBridge.dll", CallingConvention = CallingConvention.Cdecl)]
    private static extern void shadowless_remove_obs_log_handler();

    private static readonly object ErrorGate = new();
    private static readonly Queue<string> RecentErrors = new();
    private static volatile bool _sawFatalDxgiError;

    internal static bool Install()
    {
        bool installed = shadowless_install_obs_log_handler(Callback);
        if (!installed)
            Log.Write("OBS log bridge could not be installed.");
        return installed;
    }

    internal static void Remove() => shadowless_remove_obs_log_handler();

    internal static void ResetCaptureAttemptErrors()
    {
        _sawFatalDxgiError = false;
        lock (ErrorGate) RecentErrors.Clear();
    }

    internal static bool SawFatalDxgiError => _sawFatalDxgiError;

    internal static IReadOnlyList<string> GetRecentErrors()
    {
        lock (ErrorGate) return [.. RecentErrors];
    }

    private static void Write(int level, string message)
    {
        // libobs log levels: 100=ERROR, 200=WARNING.
        if (level <= 200 && !string.IsNullOrWhiteSpace(message))
        {
            if (message.Contains("DXGI_ERROR_UNSUPPORTED", StringComparison.OrdinalIgnoreCase) ||
                message.Contains("DXGI_ERROR_ACCESS_DENIED", StringComparison.OrdinalIgnoreCase) ||
                message.Contains("E_ACCESSDENIED", StringComparison.OrdinalIgnoreCase) ||
                message.Contains("Failed to create duplicator", StringComparison.OrdinalIgnoreCase))
            {
                _sawFatalDxgiError = true;
            }
            lock (ErrorGate)
            {
                if (RecentErrors.Count >= 8) RecentErrors.Dequeue();
                RecentErrors.Enqueue($"libobs[{level}]: {message}");
            }
        }
        Log.Write($"libobs[{level}]: {message}");
    }
}
