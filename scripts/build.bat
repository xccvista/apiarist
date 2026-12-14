@echo off
rem scripts/build.bat —— build.sh 的 Windows 版：构建 apiarist 并控制 target 体积膨胀
rem 注意：本文件以 GBK/ANSI 编码保存（cmd 原生解析），勿转成 UTF-8。
rem
rem 用法（cmd 或双击）：
rem   scripts\build.bat                # debug 构建，exe 拷到 dist/，自动清增量缓存
rem   scripts\build.bat release        # release 构建
rem   scripts\build.bat --full-clean   # 全清 target（exe 已在 dist/，不受影响）
rem
rem 体积策略（与 build.sh 一致）：
rem   1. 最终产物（apiarist.exe / apiarist-view.exe）始终拷到 dist/ —— 之后怎么清理都不影响使用；
rem   2. 构建后默认删 target\*\incremental（纯缓存，可随时重建，通常占数百 MB）；
rem   3. --full-clean：cargo clean 全清（释放最大，代价是下次全量重编）。
setlocal
cd /d "%~dp0.."

set "PROFILE=debug"
set "FULL=0"

:parse
if "%~1"=="" goto parsed
set "ARG=%~1"
set "KNOWN=0"
if /i "%ARG%"=="release"      ( set "PROFILE=release" & set "KNOWN=1" )
if /i "%ARG%"=="--release"    ( set "PROFILE=release" & set "KNOWN=1" )
if /i "%ARG%"=="--full-clean" ( set "FULL=1" & set "KNOWN=1" )
if /i "%ARG%"=="-h"           goto help
if /i "%ARG%"=="--help"       goto help
if /i "%ARG%"=="/?"           goto help
if "%KNOWN%"=="0" goto unknown
shift
goto parse

:unknown
echo 未知参数: %ARG% （--help 看用法）
exit /b 2

:help
echo 用法:
echo   scripts\build.bat                debug 构建，exe 拷到 dist/，自动清增量缓存
echo   scripts\build.bat release        release 构建
echo   scripts\build.bat --full-clean   全清 target（exe 已在 dist/，不受影响）
exit /b 0

:parsed
set "FLAGS="
if "%PROFILE%"=="release" set "FLAGS=--release"

echo == cargo build %PROFILE% ==
cargo build %FLAGS%
if errorlevel 1 goto fail

rem ---- 产物外移：dist/ 与 target 解耦，之后随意清理 ----
if not exist dist mkdir dist
set "COPY_FAIL=0"
for %%E in (apiarist apiarist-view) do (
  if exist "target\%PROFILE%\%%E.exe" (
    copy /y "target\%PROFILE%\%%E.exe" "dist\%%E.exe" >nul
    if errorlevel 1 (
      echo 警告: %%E.exe 拷贝失败，dist 可能被运行中的进程占用，关闭 apiarist / apiarist-view 后重试
      set "COPY_FAIL=1"
    )
  ) else (
    echo 警告: 未找到 target\%PROFILE%\%%E.exe
    set "COPY_FAIL=1"
  )
)
echo == dist/ ==
dir /b dist

echo == 清理 ==
if "%FULL%"=="1" (
  echo 全清 target/（exe 已保存在 dist/）...
  cargo clean
) else (
  if exist "target\debug\incremental" rd /s /q "target\debug\incremental"
  if exist "target\release\incremental" rd /s /q "target\release\incremental"
  echo 已清增量缓存（target\debug\incremental、target\release\incremental）
)

echo == 完成 ==
echo 可执行文件:    dist\apiarist.exe / dist\apiarist-view.exe
if "%COPY_FAIL%"=="1" (
  echo 注意: 部分产物未拷贝，关闭占用进程后重跑本脚本
  pause
  exit /b 1
)
pause
exit /b 0

:fail
echo 构建失败
pause
exit /b 1