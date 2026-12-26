# Verified Windows notice texts

Unmodified upstream copyright/license texts collected for the Windows 0.3.0
preflight. `SOURCES.json` records their exact source URLs and SHA-256 hashes.
The .NET version 10.0.15 is identified in the actual draft executable's embedded
runtime configuration. NAudio 2.3.0 and H.NotifyIcon 2.4.1 source commits are
recorded by the exact package nuspec metadata. System.Drawing.Common and
Microsoft.Win32.SystemEvents notice files come from their 10.0.0 NuGet packages.

`BuildRelease.ps1` already copies this directory recursively into new packages.
These additions do not modify the existing v0.3.0 draft binaries. This collection
is incomplete for the native OBS, FFmpeg and libmpv dependency closures; see
`docs/RELEASE_PREFLIGHT.md`. It does not clear the distribution gate.

## .NET 10.0.15 Windows x64 runtime

Shadowless 0.4.0 publishes EngineHost with the self-contained
`Microsoft.NETCore.App` 10.0.15 runtime for `win-x64`. The two upstream texts in this folder are byte-identical copies from the [dotnet/runtime v10.0.15 source tag](https://github.com/dotnet/runtime/tree/v10.0.15)
at commit `a3788b714954`. [dotnet-runtime-10.0.15-LICENSE.TXT](dotnet-runtime-10.0.15-LICENSE.TXT) contains the runtime's MIT
license. [dotnet-runtime-10.0.15-THIRD-PARTY-NOTICES.TXT](dotnet-runtime-10.0.15-THIRD-PARTY-NOTICES.TXT) contains the notices
for components identified by upstream.

These notices cover the runtime pack's files under `engine/`, including
`coreclr.dll`, `clrjit.dll`, `hostfxr.dll`, `hostpolicy.dll`, `createdump.exe`,
the garbage collector and diagnostics DLLs, the `System.*.dll` and
`Microsoft.*.dll` framework assemblies, and the runtime-pack copies of
`System.dll`, `WindowsBase.dll`, `mscorlib.dll`, and `netstandard.dll`. Use the
published dependency metadata to verify membership and identify any separately
resolved NuGet or desktop assemblies.

`engine/msquic.dll` comes from Microsoft's MsQuic project. The runtime's
third-party notices include the MsQuic attribution and identify its MIT
license. It is MsQuic 2.5.12 (file version 2.5.12.0), byte-identical to the
copy in the `Microsoft.NETCore.App.Runtime.win-x64` 10.0.15 runtime pack (MIT).
`Microsoft.DiaSymReader.Native.amd64.dll` (14.50.35740.0) is a member of the same pack. [MsQuic upstream](https://github.com/microsoft/msquic)
