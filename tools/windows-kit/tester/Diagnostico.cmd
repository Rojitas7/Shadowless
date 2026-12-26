@echo off
setlocal DisableDelayedExpansion
set "APPDATA=%~dp0perfil\Roaming"
set "LOCALAPPDATA=%~dp0perfil\Local"
if "%~1"=="" (
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Collect-Diagnostics.ps1" -InstallDir "%~dp0Shadowless-0.4.0"
) else (
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Collect-Diagnostics.ps1" -InstallDir "%~dp0Shadowless-0.4.0" -Clip "%~1"
)
pause
