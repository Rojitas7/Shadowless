@echo off
setlocal DisableDelayedExpansion
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Iniciar-Shadowless.ps1"
if errorlevel 1 pause
