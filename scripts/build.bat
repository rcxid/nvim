@echo off
setlocal enabledelayedexpansion

set "SCRIPT_DIR=%~dp0"
for %%I in ("%SCRIPT_DIR%..") do set "ROOT_DIR=%%~fI"

set "PROFILE=%~1"
if "%PROFILE%"=="" set "PROFILE=release"

if /I "%PROFILE%"=="release" (
    set "CARGO_ARGS=--release"
    set "OUT_DIR=%ROOT_DIR%\target\release"
) else if /I "%PROFILE%"=="debug" (
    set "CARGO_ARGS="
    set "OUT_DIR=%ROOT_DIR%\target\debug"
) else (
    echo Usage: %~nx0 [release^|debug]
    exit /b 1
)

REM Note: On Windows, mlua with features=["luajit", "module"] may require
REM pointing the linker to Neovim's lua51.lib import library if linking fails.
pushd "%ROOT_DIR%"
cargo build -p nvim_core %CARGO_ARGS%
if errorlevel 1 (
    popd
    exit /b 1
)
popd

set "SRC=%OUT_DIR%\nvim_core.dll"
if not exist "%SRC%" (
    echo Build artifact not found: %SRC%
    exit /b 1
)

if not exist "%ROOT_DIR%\lua" mkdir "%ROOT_DIR%\lua"
copy /Y "%SRC%" "%ROOT_DIR%\lua\nvim_core.dll" >nul
if errorlevel 1 exit /b 1

echo Installed %ROOT_DIR%\lua\nvim_core.dll
endlocal
