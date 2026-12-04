@echo off
rem Cargo runner for fn8 (see .cargo\config.toml, target.x86_64-pc-windows-msvc.runner).
rem Puts the pinned FFmpeg DLL folder first on PATH for the child process only, then runs it.
rem It runs in the same console as cargo: no new window. Keep the folder name equal to
rem $FfmpegDir in scripts\dev-setup.ps1.
setlocal
set "PATH=%~dp0..\.dev\ffmpeg-8.1.3-lgpl-shared-20261130\bin;%PATH%"
%*
exit /b %ERRORLEVEL%
