@echo off
rem Runs one command at below-normal priority with 4 build jobs, so that a game the owner
rem plays keeps its CPU time. Child processes (cargo, rustc, bun, python) inherit the priority.
rem It runs in the same console: no new window. The exit code is the exit code of the command.
rem
rem Usage: scripts\low.cmd cargo test -p fn8-types
setlocal
if "%~1"=="" (
  echo Usage: scripts\low.cmd ^<command^> [arguments] 1>&2
  exit /b 2
)
if not defined CARGO_BUILD_JOBS set "CARGO_BUILD_JOBS=4"
start "" /b /wait /belownormal %*
exit /b %ERRORLEVEL%
