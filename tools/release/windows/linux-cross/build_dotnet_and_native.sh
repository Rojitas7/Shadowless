#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
SRC="${SRC:?Set SRC to the Shadowless repository checkout}"
XWIN_DIR="${XWIN_DIR:?Set XWIN_DIR to the xwin splat directory}"
WORK_DIR="${WORK_DIR:?Set WORK_DIR to the cross-build working directory}"
DOTNET_BIN="${DOTNET_BIN:-$(command -v dotnet || echo "$HOME/.dotnet/dotnet")}"
NUGET_PACKAGES="${NUGET_PACKAGES:-$HOME/.nuget/packages}"

STAGE="$WORK_DIR/stage"
NATIVE_OUT="$WORK_DIR/native-build"
mkdir -p "$NATIVE_OUT" "$STAGE/engine/obs-plugins/64bit" "$WORK_DIR/dotnet-home"

DOTNET_EXTRA_ARGS=()
if [[ "${DOTNET_OFFLINE:-0}" == "1" ]]; then
  NUGET_CFG="$WORK_DIR/NuGet.Config"
  cat > "$NUGET_CFG" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<configuration>
  <config>
    <add key="globalPackagesFolder" value="$NUGET_PACKAGES" />
  </config>
  <packageSources>
    <clear />
    <add key="local-cache" value="$NUGET_PACKAGES" />
  </packageSources>
</configuration>
EOF
  DOTNET_EXTRA_ARGS=(--source "$NUGET_PACKAGES" "-p:RestoreConfigFile=$NUGET_CFG")
fi

echo "=== 1/3: dotnet publish Shadowless.EngineHost (win-x64, self-contained) ==="
DOTNET_CLI_HOME="$WORK_DIR/dotnet-home" \
DOTNET_SKIP_FIRST_TIME_EXPERIENCE=1 \
DOTNET_CLI_TELEMETRY_OPTOUT=1 \
NUGET_PACKAGES="$NUGET_PACKAGES" \
"$DOTNET_BIN" publish "$SRC/src/Shadowless.EngineHost/Shadowless.EngineHost.csproj" \
  -c Release -r win-x64 --self-contained true \
  "${DOTNET_EXTRA_ARGS[@]}" \
  -o "$STAGE/engine" \
  -p:EnableWindowsTargeting=true \
  -p:RuntimeFrameworkVersion=10.0.15 \
  -p:Version=0.1.0 \
  -p:ContinuousIntegrationBuild=true \
  -p:DebugType=None \
  -p:DebugSymbols=false

XWIN_INCLUDES=(
  "/imsvc$XWIN_DIR/crt/include"
  "/imsvc$XWIN_DIR/sdk/include/ucrt"
  "/imsvc$XWIN_DIR/sdk/include/um"
  "/imsvc$XWIN_DIR/sdk/include/shared"
  "/imsvc$XWIN_DIR/sdk/include/winrt"
)
XWIN_LIBS=(
  "/libpath:$XWIN_DIR/crt/lib/x86_64"
  "/libpath:$XWIN_DIR/sdk/lib/ucrt/x86_64"
  "/libpath:$XWIN_DIR/sdk/lib/um/x86_64"
)

echo "=== 2/3: Build ShadowlessObsBridge.dll ==="
clang-cl --target=x86_64-pc-windows-msvc -fuse-ld=lld-link \
  /std:c++20 /O2 /MD /EHsc /DWIN32_LEAN_AND_MEAN /DNOMINMAX \
  "${XWIN_INCLUDES[@]}" \
  /c "$SRC/native/ObsBridge/ShadowlessObsBridge.cpp" \
  "/Fo$NATIVE_OUT/ShadowlessObsBridge.obj"

lld-link /DLL /MACHINE:X64 /OPT:REF /OPT:ICF \
  "${XWIN_LIBS[@]}" \
  "$NATIVE_OUT/ShadowlessObsBridge.obj" \
  dxgi.lib \
  "/OUT:$STAGE/engine/ShadowlessObsBridge.dll"

echo "=== 3/3: Build shadowless-process-audio.dll ==="
clang-cl --target=x86_64-pc-windows-msvc -fuse-ld=lld-link \
  /std:c++20 /O2 /MD /W4 /permissive- /EHsc \
  /DWIN32_LEAN_AND_MEAN /DNOMINMAX /DUNICODE /D_UNICODE /D_WIN32_WINNT=0x0A00 \
  "/FI$SCRIPT_DIR/clang_udiv128_shim.h" \
  "${XWIN_INCLUDES[@]}" \
  "/imsvc$WORK_DIR/obs-sdk/include" \
  /c "$SRC/native/ProcessAudio/ShadowlessProcessAudio.cpp" \
  "/Fo$NATIVE_OUT/ShadowlessProcessAudio.obj"

lld-link /DLL /MACHINE:X64 /OPT:REF /OPT:ICF \
  "${XWIN_LIBS[@]}" \
  "$NATIVE_OUT/ShadowlessProcessAudio.obj" \
  "$WORK_DIR/obs-import/obs.lib" \
  avrt.lib ole32.lib \
  "/OUT:$STAGE/engine/obs-plugins/64bit/shadowless-process-audio.dll"

rm -f \
  "$STAGE/engine/ShadowlessObsBridge.lib" \
  "$STAGE/engine/ShadowlessObsBridge.exp" \
  "$STAGE/engine/obs-plugins/64bit/shadowless-process-audio.lib" \
  "$STAGE/engine/obs-plugins/64bit/shadowless-process-audio.exp"

ls -lh \
  "$STAGE/engine/Shadowless.EngineHost.exe" \
  "$STAGE/engine/Shadowless.EngineHost.dll" \
  "$STAGE/engine/Shadowless.Engine.dll" \
  "$STAGE/engine/ShadowlessObsBridge.dll" \
  "$STAGE/engine/obs-plugins/64bit/shadowless-process-audio.dll"
