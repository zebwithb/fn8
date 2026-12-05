@echo off
rem Installs fn8 from this folder into %LOCALAPPDATA%\Programs\fn8 and makes the fn8 shortcut.
"%~dp0fn8-update.exe" --install "%~dp0."
if errorlevel 1 (
  echo Install failed. See %LOCALAPPDATA%\fn8\logs\fn8-update.log
  pause
  exit /b 1
)
start "" "%LOCALAPPDATA%\Programs\fn8\app\fn8-ui.exe"
