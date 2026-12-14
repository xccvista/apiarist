@echo off
setlocal EnableExtensions DisableDelayedExpansion
rem ASCII only: works with both the default Windows code page and UTF-8.
pushd "%~dp0.." || exit /b 1
set "PROFILE=debug"
set "FLAGS="
set "FULL=0"

:parse
if "%~1"=="" goto build
if /i "%~1"=="release" goto release
if /i "%~1"=="--release" goto release
if /i "%~1"=="--full-clean" (
  set "FULL=1"
  shift
  goto parse
)
if /i "%~1"=="--help" goto help
if /i "%~1"=="-h" goto help
if "%~1"=="/?" goto help
echo Unknown option. Run scripts\build.bat --help. 1>&2
popd
exit /b 2

:release
set "PROFILE=release"
set "FLAGS=--release"
shift
goto parse

:help
echo Usage: scripts\build.bat [release] [--full-clean]
echo Builds both Windows executables into dist. Keeps the build cache by default.
popd
exit /b 0

:build
cargo build --workspace --locked --target-dir target %FLAGS% || goto fail
if not exist dist mkdir dist || goto fail
for %%E in (apiarist apiarist-view) do (
  copy /y "target\%PROFILE%\%%E.exe" "dist\%%E.exe" >nul || (
    echo Cannot copy %%E.exe. Close both apiarist programs and retry. 1>&2
    goto fail
  )
)
if "%FULL%"=="1" cargo clean --target-dir target || goto fail
echo Ready: dist\apiarist-view.exe and dist\apiarist.exe
popd
exit /b 0

:fail
popd
exit /b 1
