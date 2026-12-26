# Requires PowerShell 7 on Windows x64. Invoke from any directory in a clean checkout.
[CmdletBinding()]
param(
    [string]$OutputDirectory,
    [string]$InnoSetupCompiler
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if (-not $IsWindows -or [Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'X64') {
    throw 'Build-Release04.ps1 requires PowerShell 7 on Windows x64.'
}

function Invoke-Checked([string]$Command, [string[]]$Arguments) {
    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Command failed (exit $LASTEXITCODE)."
    }
}

$version = '0.4.0'
$dotnetRuntime = '10.0.15'
$target = 'x86_64-pc-windows-msvc'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../..'))
if (-not $OutputDirectory) {
    $OutputDirectory = Join-Path $root "artifacts/release/$version/windows"
}
$output = [IO.Path]::GetFullPath($OutputDirectory)
if (-not $output.StartsWith($root + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
    throw "Release output must stay inside the checkout: $output"
}
if (Test-Path -LiteralPath $output) {
    throw "Output directory already exists: $output. Choose a fresh directory with -OutputDirectory."
}
$iscc = $InnoSetupCompiler
if (-not $iscc) {
    $iscc = Get-Command ISCC.exe -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1 -ExpandProperty Source
}
if (-not $iscc) {
    $iscc = Join-Path $env:ProgramFiles 'Inno Setup 7/ISCC.exe'
}
if (-not (Test-Path -LiteralPath $iscc -PathType Leaf)) {
    throw 'Inno Setup 7.1 or newer (ISCC.exe) is required. Pass -InnoSetupCompiler if needed.'
}
$iscc = (Get-Item -LiteralPath $iscc).FullName

$scratch = Join-Path $root "runtime/release04-$([guid]::NewGuid().ToString('N'))"
$stage = Join-Path $output 'stage'
$engine = Join-Path $stage 'engine'
$obs = Join-Path $scratch 'obs'
$sdk = Join-Path $scratch 'obs-sdk'
$ffmpeg = Join-Path $scratch 'ffmpeg'
$mpv = Join-Path $scratch 'mpv'

Push-Location $root
try {
    $commit = Invoke-Checked git @('rev-parse', 'HEAD')
    $sourceTree = if (Invoke-Checked git @('status', '--porcelain')) { 'dirty' } else { 'clean' }
    $rust = Invoke-Checked rustc @('--version')
    $dotnetSdk = Invoke-Checked dotnet @('--version')
    $cmake = (Invoke-Checked cmake @('--version') | Select-Object -First 1)
    $inno = (Get-Item -LiteralPath $iscc).VersionInfo.ProductVersion
    $lock = Get-Content tools/deps/ffmpeg.lock.json -Raw | ConvertFrom-Json

    New-Item -ItemType Directory -Path $scratch, $engine | Out-Null
    & ./tools/AcquireFfmpegRuntime.ps1 -Destination $ffmpeg -Flavor Shared
    & ./tools/AcquireObsRuntime.ps1 -Destination $obs
    & ./tools/AcquireObsPluginSdk.ps1 -Destination $sdk
    # Reuse the CI import-library generator. Keep its runner environment file private to this build.
    $previousGitHubEnv = $env:GITHUB_ENV
    $previousRunnerTemp = $env:RUNNER_TEMP
    $previousTemp = $env:TEMP
    $previousPath = $env:PATH
    $previousLib = $env:LIB
    $importDir = Join-Path $scratch 'mpv-import'
    try {
        $env:GITHUB_ENV = Join-Path $scratch 'mpv-build.env'
        $env:RUNNER_TEMP = $scratch
        $env:TEMP = $scratch
        if (-not (Get-Command 7z.exe -ErrorAction SilentlyContinue)) {
            $env:PATH = "$(Join-Path $env:ProgramFiles '7-Zip');$env:PATH"
        }
        & ./tools/ci/Get-MpvImportLib.ps1 -OutDir $importDir
        & ./tools/AcquireMpvRuntime.ps1 -Destination $mpv
        $env:TEMP = $previousTemp
        $env:LIB = "$importDir;$previousLib"
        Invoke-Checked cargo @('build', '--locked', '--release', '--target', $target,
            '--target-dir', 'apps/shadowless-app/target', '--manifest-path',
            'apps/shadowless-app/Cargo.toml', '--features', 'mpv,shadowless-core-proto/production')
    }
    finally {
        $env:GITHUB_ENV = $previousGitHubEnv
        $env:RUNNER_TEMP = $previousRunnerTemp
        $env:TEMP = $previousTemp
        $env:PATH = $previousPath
        $env:LIB = $previousLib
    }

    Invoke-Checked cargo @('build', '--locked', '--release', '--target', $target,
        '--target-dir', 'target', '-p', 'shadowless-core-proto', '--features', 'production',
        '--bin', 'shadowless-core-proto')
    Invoke-Checked cargo @('build', '--locked', '--release', '--target', $target,
        '--target-dir', 'apps/overlay-win/target', '--manifest-path', 'apps/overlay-win/Cargo.toml')

    # The launcher must run even when the rest of the package cannot load the VC++ runtime.
    $previousRustFlags = $env:RUSTFLAGS
    $previousEncodedRustFlags = $env:CARGO_ENCODED_RUSTFLAGS
    try {
        if ($previousEncodedRustFlags) {
            $env:CARGO_ENCODED_RUSTFLAGS = @($previousEncodedRustFlags, '-C', 'target-feature=+crt-static') -join [char]31
        }
        else {
            $env:RUSTFLAGS = "$previousRustFlags -C target-feature=+crt-static".Trim()
        }
        Invoke-Checked cargo @('build', '--locked', '--release', '--target', $target,
            '--target-dir', 'target/launch-static', '-p', 'shadowless-core-proto', '--features', 'production',
            '--bin', 'shadowless-launch')
    }
    finally {
        $env:RUSTFLAGS = $previousRustFlags
        $env:CARGO_ENCODED_RUSTFLAGS = $previousEncodedRustFlags
    }
    Copy-Item -LiteralPath "target/launch-static/$target/release/shadowless-launch.exe" -Destination "$stage/Shadowless.exe"
    Copy-Item -LiteralPath @(
        "apps/shadowless-app/target/$target/release/shadowless-app.exe"
        "target/$target/release/shadowless-core-proto.exe"
        "apps/overlay-win/target/$target/release/overlay-win.exe"
        "$mpv/libmpv-2.dll"
        "$ffmpeg/ffmpeg.exe"
        "$ffmpeg/ffprobe.exe"
        "$ffmpeg/LICENSE.FFmpeg.txt"
        'LICENSE'
        'THIRD_PARTY_NOTICES.md'
    ) -Destination $stage
    Copy-Item -LiteralPath 'assets/GameCatalog.json' -Destination "$stage/game-catalog.json"
    Get-ChildItem -LiteralPath $ffmpeg -File -Filter '*.dll' | Copy-Item -Destination $stage

    # Self-contained .NET and OBS are colocated. The standalone FFmpeg DLLs stay beside the Rust tools.
    Invoke-Checked dotnet @('publish', 'src/Shadowless.EngineHost', '-c', 'Release',
        '-r', 'win-x64', '--self-contained', 'true', '-o', $engine,
        "-p:RuntimeFrameworkVersion=$dotnetRuntime", "-p:Version=$version",
        '-p:ContinuousIntegrationBuild=true', '-p:DebugType=None', '-p:DebugSymbols=false')
    Get-ChildItem -LiteralPath "$obs/bin" -File | Copy-Item -Destination $engine
    # The 0.3 portable updater checks for obs.dll at the payload root.
    Copy-Item -LiteralPath "$engine/obs.dll" -Destination $stage
    Copy-Item -LiteralPath "$obs/obs-plugins", "$obs/data" -Destination $engine -Recurse
    $pluginBuild = Join-Path $scratch 'process-audio'
    Invoke-Checked cmake @('-S', 'native/ProcessAudio', '-B', $pluginBuild, '-A', 'x64',
        "-DOBS_INCLUDE_DIR=$sdk/include")
    Invoke-Checked cmake @('--build', $pluginBuild, '--config', 'Release', '--target', 'ShadowlessProcessAudio')
    Copy-Item -LiteralPath "$pluginBuild/Release/shadowless-process-audio.dll" -Destination "$engine/obs-plugins/64bit"

    $notices = Invoke-Checked git @('ls-files', '--', 'licenses/GPL-3.0.txt',
        'licenses/LGPL-2.1.txt', 'licenses/LGPL-3.0.txt', 'licenses/README.md',
        'licenses/third-party/obs', 'licenses/third-party/mpv',
        'licenses/third-party/ffmpeg', 'licenses/third-party/windows')
    foreach ($notice in $notices) {
        if ($notice -match '/(?:test|tests)/|\.(?:cfg|sh)$') {
            continue
        }
        $destination = Join-Path $stage $notice
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $destination) | Out-Null
        Copy-Item -LiteralPath $notice -Destination $destination
    }

    @(
        "Shadowless $version Windows x64"
        "commit=$commit"
        "source_tree=$sourceTree"
        "installer_mode=legacy-upgrade"
        "target=$target"
        "rust=$rust"
        "cmake=$cmake"
        "inno_setup=$inno"
        "dotnet_sdk=$dotnetSdk"
        "engine_host_runtime=Microsoft.NETCore.App $dotnetRuntime (self-contained win-x64)"
        "obs=$(Get-Content -LiteralPath "$obs/VERSION")"
        "obs_archive_sha256=$(Get-Content -LiteralPath "$obs/SOURCE_SHA256")"
        "obs_sdk_source_sha256=$(Get-Content -LiteralPath "$sdk/SOURCE_SHA256")"
        "ffmpeg=$($lock.version) (shared; $($lock.builder.release_tag))"
        "ffmpeg_commit=$($lock.upstream.commit)"
        "ffmpeg_archive=$($lock.archives.shared.name)"
        "ffmpeg_archive_sha256=$($lock.archives.shared.sha256)"
        "mpv=$(Get-Content -LiteralPath "$mpv/VERSION")"
        "mpv_source=$(Get-Content -LiteralPath "$mpv/SOURCE_URL")"
        "mpv_archive_sha256=$(Get-Content -LiteralPath "$mpv/SOURCE_SHA256")"
        'vc_runtime=external (Microsoft Visual C++ Redistributable x64)'
    ) | Set-Content -LiteralPath "$stage/BUILD.txt" -Encoding utf8
    $payload = Get-ChildItem -LiteralPath $stage -Recurse -File -Force | Sort-Object FullName
    $payload | ForEach-Object {
        $relative = [IO.Path]::GetRelativePath($stage, $_.FullName).Replace('\', '/')
        $sha = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        "$sha  $relative"
    } | Set-Content -LiteralPath "$stage/SHA256SUMS.txt" -Encoding utf8
    Invoke-Checked python @('-I', "$PSScriptRoot/check_package.py", $stage)

    $definitions = @("/DSourceDir=$stage", "/DOutputDir=$output")
    Invoke-Checked $iscc ($definitions + @('installer/Shadowless-0.4.iss'))
    $setupPath = Join-Path $output "Shadowless-$version-Setup-win-x64.exe"
    if (-not (Test-Path -LiteralPath $setupPath -PathType Leaf)) {
        throw 'ISCC completed without producing the expected Setup executable.'
    }

    $archivePath = Join-Path $output "Shadowless-$version-Portable-win-x64.zip"
    $archive = [IO.Compression.ZipFile]::Open($archivePath, [IO.Compression.ZipArchiveMode]::Create)
    try {
        $files = Get-ChildItem -LiteralPath $stage -Recurse -File -Force | Sort-Object FullName
        foreach ($file in $files) {
            $relative = [IO.Path]::GetRelativePath($stage, $file.FullName).Replace('\', '/')
            $entry = $archive.CreateEntry("Shadowless-$version/$relative", [IO.Compression.CompressionLevel]::Optimal)
            $entry.LastWriteTime = [DateTimeOffset]::new(1980, 1, 1, 0, 0, 0, [TimeSpan]::Zero)
            $inputStream = [IO.File]::OpenRead($file.FullName)
            try {
                $outputStream = $entry.Open()
                try { $inputStream.CopyTo($outputStream) }
                finally { $outputStream.Dispose() }
            }
            finally { $inputStream.Dispose() }
        }
    }
    finally { $archive.Dispose() }

    $assetHashes = foreach ($asset in (Get-Item -LiteralPath $setupPath, $archivePath)) {
        if ($asset.Length -le 0 -or $asset.Length -gt 512MB) {
            throw "Release asset exceeds 0.3 updater size limits: $($asset.Name) ($($asset.Length) bytes)."
        }
        $hash = (Get-FileHash -LiteralPath $asset.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $($asset.Name)"
    }
    $assetHashes | Set-Content -LiteralPath "$output/SHA256SUMS.txt" -Encoding ascii
    Write-Host "Windows package staged at $output"
}
finally {
    Pop-Location
    if (Test-Path -LiteralPath $scratch -PathType Container) {
        Remove-Item -LiteralPath $scratch -Recurse -Force
    }
}
