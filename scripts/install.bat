@echo off
setlocal EnableExtensions

rem Install a previously built Millennium Windows release into Steam.
rem Usage: scripts\install.bat [build_dir]
rem Default build_dir: build-release (relative to the repository root).

set "ROOT=%~dp0.."
pushd "%ROOT%" || exit /b 1

set "BUILD_DIR=%~1"
if not defined BUILD_DIR set "BUILD_DIR=build-release"

if not exist "%BUILD_DIR%\" (
    echo [ERROR] Build directory not found: %BUILD_DIR%
    goto :fail
)

set "STEAM_PATH="
for /f "tokens=2,*" %%A in ('reg query "HKCU\Software\Valve\Steam" /v SteamPath 2^>nul ^| findstr /C:"SteamPath"') do set "STEAM_PATH=%%B"
if not defined STEAM_PATH (
    for /f "tokens=2,*" %%A in ('reg query "HKLM\SOFTWARE\WOW6432Node\Valve\Steam" /v InstallPath 2^>nul ^| findstr /C:"InstallPath"') do set "STEAM_PATH=%%B"
)
if not defined STEAM_PATH (
    echo [ERROR] Could not find Steam. Expected HKCU\Software\Valve\Steam\SteamPath.
    goto :fail
)

if not exist "%STEAM_PATH%\" (
    echo [ERROR] Steam directory does not exist: %STEAM_PATH%
    goto :fail
)

if not exist "%STEAM_PATH%\steam.exe" (
    echo [WARN] steam.exe was not found under %STEAM_PATH%.
)

tasklist /FI "IMAGENAME eq steam.exe" /NH | findstr /I /C:"steam.exe" >nul
if not errorlevel 1 (
    echo [ERROR] Steam is currently running. Close Steam, then run this script again.
    goto :fail
)

set "MISSING="
call :require_file "%BUILD_DIR%\millennium.bootstrap64.dll"
call :require_file "%BUILD_DIR%\millennium.dll"
call :require_file "%BUILD_DIR%\millennium.hhx64.dll"
call :require_file "%BUILD_DIR%\millennium.luavm64.exe"
call :require_file "%BUILD_DIR%\millennium.crashhandler64.exe"
if defined MISSING (
    echo.
    echo [ERROR] Missing required build outputs. Build the release first:
    echo         cmake --preset windows-release -DMILLENNIUM_BUILD_TO_STEAM_PATH=OFF
    echo         cmake --build build-release
    goto :fail
)

if not exist "%STEAM_PATH%\millennium\lib\" mkdir "%STEAM_PATH%\millennium\lib" >nul
if not exist "%STEAM_PATH%\millennium\bin\" mkdir "%STEAM_PATH%\millennium\bin" >nul

echo Installing Millennium from "%BUILD_DIR%" to "%STEAM_PATH%"...

rem The bootstrap shim must be named wsock32.dll in the Steam root.
call :copy_file "%BUILD_DIR%\millennium.bootstrap64.dll" "%STEAM_PATH%\wsock32.dll"
call :copy_file "%BUILD_DIR%\millennium.dll" "%STEAM_PATH%\millennium\lib\millennium.dll"
call :copy_file "%BUILD_DIR%\millennium.hhx64.dll" "%STEAM_PATH%\millennium\lib\millennium.hhx64.dll"
call :copy_file "%BUILD_DIR%\millennium.luavm64.exe" "%STEAM_PATH%\millennium\bin\millennium.luavm64.exe"
call :copy_file "%BUILD_DIR%\millennium.crashhandler64.exe" "%STEAM_PATH%\millennium\bin\millennium.crashhandler64.exe"

if defined FAILED goto :fail

echo.
echo [OK] Millennium installed successfully. Restart Steam to load it.
popd
exit /b 0

:require_file
if not exist "%~1" (
    echo [ERROR] Missing build output: %~1
    set "MISSING=1"
)
exit /b 0

:copy_file
copy /y "%~1" "%~2" >nul
if errorlevel 1 (
    echo [ERROR] Failed to copy "%~nx1" to "%~2".
    set "FAILED=1"
) else (
    echo [OK] %~nx1 -^> %~nx2
)
exit /b 0

:fail
popd
exit /b 1
