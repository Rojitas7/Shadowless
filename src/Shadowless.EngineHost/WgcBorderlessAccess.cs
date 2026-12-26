using System.Runtime.InteropServices;

namespace Shadowless.EngineHost;

/// <summary>
/// Requests WinRT <c>GraphicsCaptureAccess.RequestAccessAsync(GraphicsCaptureAccessKind.Borderless)</c>
/// using direct combase/WinRT COM interop (no extra WinRT SDK projection dependency).
/// Required on Windows 10 build >= 20348 and Windows 11 so OBS WGC capture can disable the yellow border.
/// </summary>
internal static class WgcBorderlessAccess
{
    private const int BorderlessMinimumBuild = 20348;
    private const int GraphicsCaptureAccessKindBorderless = 0;
    private const int AppCapabilityAccessStatusAllowed = 4;
    private const int AsyncStatusStarted = 0;
    private const int AsyncStatusCompleted = 1;
    private const int RoInitMultithreaded = 1;
    private const int S_OK = 0;
    private const int S_FALSE = 1;
    private const int RPC_E_CHANGED_MODE = unchecked((int)0x80010106);

    private static readonly Guid IidGraphicsCaptureAccessStatics = new("743ED370-06EC-5040-A58A-901F0F757095");
    private static readonly Guid IidAsyncInfo = new("00000036-0000-0000-C000-000000000046");

    private static readonly object Gate = new();
    private static bool _prepared;
    private static bool _allowed;
    private static string _statusLabel = "NotChecked";

    internal static string StatusLabel => _statusLabel;

    internal static bool EnsureRequested(Action<string>? log = null)
    {
        lock (Gate)
        {
            if (_prepared)
                return _allowed;

            _prepared = true;
            int build = Environment.OSVersion.Version.Build;
            if (!OperatingSystem.IsWindows() || build < BorderlessMinimumBuild)
            {
                _allowed = false;
                _statusLabel = "Unsupported";
                log?.Invoke($"WGC borderless preflight: build={build}, status=Unsupported, borderlessAllowed=false.");
                return false;
            }

            try
            {
                (_allowed, _statusLabel) = RequestViaWinRt(TimeSpan.FromSeconds(5));
                log?.Invoke($"WGC borderless preflight: build={build}, status={_statusLabel}, borderlessAllowed={_allowed}.");
            }
            catch (Exception ex)
            {
                _allowed = false;
                _statusLabel = "Failed";
                log?.Invoke($"WGC borderless preflight failed (build={build}); falling back safely: {ex.GetType().Name}.");
            }

            return _allowed;
        }
    }

    private static (bool Allowed, string Status) RequestViaWinRt(TimeSpan timeout)
    {
        int initHr = RoInitialize(RoInitMultithreaded);
        bool uninit = initHr == S_OK || initHr == S_FALSE;
        if (initHr < 0 && initHr != RPC_E_CHANGED_MODE)
            return (false, $"RoInitFailed(0x{initHr:X8})");

        nint className = 0;
        nint factory = 0;
        nint asyncOp = 0;
        nint asyncInfo = 0;
        try
        {
            const string runtimeClass = "Windows.Graphics.Capture.GraphicsCaptureAccess";
            int hr = WindowsCreateString(runtimeClass, (uint)runtimeClass.Length, out className);
            if (hr < 0 || className == 0)
                return (false, $"HStringFailed(0x{hr:X8})");

            Guid iid = IidGraphicsCaptureAccessStatics;
            hr = RoGetActivationFactory(className, ref iid, out factory);
            if (hr < 0 || factory == 0)
                return (false, $"FactoryUnavailable(0x{hr:X8})");

            // IGraphicsCaptureAccessStatics::RequestAccessAsync is vtable slot 6 (after IInspectable 0..5).
            var requestAsync = GetVtableDelegate<RequestAccessAsyncDelegate>(factory, 6);
            hr = requestAsync(factory, GraphicsCaptureAccessKindBorderless, out asyncOp);
            if (hr < 0 || asyncOp == 0)
                return (false, $"RequestFailed(0x{hr:X8})");

            Guid infoIid = IidAsyncInfo;
            hr = Marshal.QueryInterface(asyncOp, in infoIid, out asyncInfo);
            if (hr < 0 || asyncInfo == 0)
                return (false, $"AsyncInfoFailed(0x{hr:X8})");

            // IAsyncInfo::get_Status is vtable slot 7 (after IInspectable 0..5 and get_Id at 6).
            var getStatus = GetVtableDelegate<GetAsyncStatusDelegate>(asyncInfo, 7);
            long deadline = Environment.TickCount64 + (long)timeout.TotalMilliseconds;
            int asyncStatus = AsyncStatusStarted;
            while (true)
            {
                hr = getStatus(asyncInfo, out asyncStatus);
                if (hr < 0)
                    return (false, $"StatusFailed(0x{hr:X8})");
                if (asyncStatus != AsyncStatusStarted)
                    break;
                if (Environment.TickCount64 >= deadline)
                    return (false, "TimedOut");
                Thread.Sleep(15);
            }

            if (asyncStatus != AsyncStatusCompleted)
                return (false, $"AsyncStatus({asyncStatus})");

            // IAsyncOperation<AppCapabilityAccessStatus>::GetResults is vtable slot 8.
            var getResults = GetVtableDelegate<GetResultsDelegate>(asyncOp, 8);
            hr = getResults(asyncOp, out int accessStatus);
            if (hr < 0)
                return (false, $"GetResultsFailed(0x{hr:X8})");

            string label = accessStatus switch
            {
                0 => "DeniedBySystem",
                1 => "NotDeclaredByApp",
                2 => "DeniedByUser",
                3 => "UserPromptRequired",
                4 => "Allowed",
                _ => $"Unknown({accessStatus})",
            };
            return (accessStatus == AppCapabilityAccessStatusAllowed, label);
        }
        finally
        {
            if (asyncInfo != 0) Marshal.Release(asyncInfo);
            if (asyncOp != 0) Marshal.Release(asyncOp);
            if (factory != 0) Marshal.Release(factory);
            if (className != 0) WindowsDeleteString(className);
            if (uninit) RoUninitialize();
        }
    }

    private static T GetVtableDelegate<T>(nint comPtr, int slot) where T : Delegate
    {
        nint vtable = Marshal.ReadIntPtr(comPtr);
        nint fnPtr = Marshal.ReadIntPtr(vtable, slot * IntPtr.Size);
        return Marshal.GetDelegateForFunctionPointer<T>(fnPtr);
    }

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int RequestAccessAsyncDelegate(nint self, int kind, out nint asyncOp);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int GetAsyncStatusDelegate(nint self, out int status);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int GetResultsDelegate(nint self, out int accessStatus);

    [DllImport("combase.dll", ExactSpelling = true)]
    private static extern int RoInitialize(int initType);

    [DllImport("combase.dll", ExactSpelling = true)]
    private static extern void RoUninitialize();

    [DllImport("combase.dll", ExactSpelling = true)]
    private static extern int RoGetActivationFactory(nint activatableClassId, ref Guid iid, out nint factory);

    [DllImport("combase.dll", ExactSpelling = true, CharSet = CharSet.Unicode)]
    private static extern int WindowsCreateString(string sourceString, uint length, out nint hstring);

    [DllImport("combase.dll", ExactSpelling = true)]
    private static extern int WindowsDeleteString(nint hstring);
}
