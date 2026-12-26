using NAudio.CoreAudioApi;

namespace Shadowless;

internal static class AudioDevices
{
    internal static IReadOnlyList<(string Id, string Name)> ListRenderDevices() =>
        List(DataFlow.Render);

    internal static IReadOnlyList<(string Id, string Name)> ListCaptureDevices() =>
        List(DataFlow.Capture);

    // Resolve again on endpoint notifications; never overwrite the saved preference.
    internal static string ResolveSystemOutput(string preferredId) =>
        ResolveEndpoint(preferredId, DataFlow.Render, [Role.Multimedia, Role.Console]);

    // Resolve again on endpoint notifications; never overwrite the saved preference.
    internal static string ResolveMicrophone(string preferredId) =>
        ResolveEndpoint(preferredId, DataFlow.Capture, [Role.Console, Role.Multimedia, Role.Communications]);

    private static string ResolveEndpoint(string preferredId, DataFlow flow, Role[] roles)
    {
        try
        {
            using var enumerator = new MMDeviceEnumerator();
            if (!string.IsNullOrWhiteSpace(preferredId) && preferredId != "default")
            {
                try
                {
                    using var preferred = enumerator.GetDevice(preferredId);
                    if (preferred.State == DeviceState.Active && preferred.DataFlow == flow)
                        return preferred.ID;
                }
                catch (System.Runtime.InteropServices.COMException) { }
            }
            foreach (Role role in roles)
            {
                try
                {
                    if (!enumerator.HasDefaultAudioEndpoint(flow, role))
                        continue;
                    using var fallback = enumerator.GetDefaultAudioEndpoint(flow, role);
                    if (fallback.State == DeviceState.Active)
                        return fallback.ID;
                }
                catch (System.Runtime.InteropServices.COMException) { }
            }
            foreach (var device in enumerator.EnumerateAudioEndPoints(flow, DeviceState.Active))
            {
                using (device)
                    return device.ID;
            }
            return "";
        }
        catch
        {
            return "";
        }
    }

    private static IReadOnlyList<(string Id, string Name)> List(DataFlow flow)
    {
        using var enumerator = new MMDeviceEnumerator();
        return enumerator
            .EnumerateAudioEndPoints(flow, DeviceState.Active)
            .Select(device => (device.ID, device.FriendlyName))
            .ToList();
    }
}
