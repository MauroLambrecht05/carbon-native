@echo off
REM carbon-cli wrapper (Windows cmd).
REM Dispatch order:
REM   1. Rust binary at cli\rust\target\release\carbon.exe (pure-Rust hot path).
REM      Cache miss shells to bun internally. Set CARBON_USE_BUN=1 to skip.
REM   2. bun cli\src\index.ts (current default).
REM   3. Compiled bun-build binary at cli\dist\carbon.exe (legacy fallback).

setlocal
set "RUST_EXE=%~dp0..\cli\rust\target\release\carbon.exe"
set "CLI_SRC=%~dp0..\cli\src\index.ts"
set "CLI_EXE=%~dp0..\cli\dist\carbon.exe"

if "%CARBON_USE_COMPILED%"=="1" if exist "%CLI_EXE%" goto :run_compiled
if "%CARBON_USE_BUN%"=="1" goto :try_bun
if exist "%RUST_EXE%" goto :run_rust

:try_bun
where bun >nul 2>&1
if not errorlevel 1 goto :run_bun

if exist "%CLI_EXE%" goto :run_compiled

echo carbon: no carbon binary found. Tried: 1>&2
echo   Rust:     %RUST_EXE% 1>&2
echo   bun src:  %CLI_SRC% (requires bun on PATH) 1>&2
echo   compiled: %CLI_EXE% 1>&2
echo carbon: install bun (https://bun.sh) or run cargo build --release in cli\rust\. 1>&2
exit /b 1

:run_rust
"%RUST_EXE%" %*
exit /b %ERRORLEVEL%

:run_bun
bun "%CLI_SRC%" %*
exit /b %ERRORLEVEL%

:run_compiled
"%CLI_EXE%" %*
exit /b %ERRORLEVEL%
