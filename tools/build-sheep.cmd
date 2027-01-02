@echo off
setlocal
pushd "%~dp0.." || exit /b 1
set "mode=debug"
set "flags="
if /i "%~1"=="--release" (
    set "mode=release"
    set "flags=--release"
) else if not "%~1"=="" if /i not "%~1"=="--helpers-only" (
    echo Usage: build-sheep.cmd [--release ^| --helpers-only]
    goto fail
)
set "target_dir="
set "target_flag="
if defined CARGO_BUILD_TARGET (
    set "target_dir=%CARGO_BUILD_TARGET%\"
    set "target_flag=--target %CARGO_BUILD_TARGET%"
)
set "helpers=build\windows\helpers"
set "out=build\windows\%mode%"
if not defined CARGO_TARGET_DIR set "CARGO_TARGET_DIR=launcher\target"
cmake -S tools\java -B "%helpers%" -G Ninja -U "Java_*_EXECUTABLE" || goto fail
cmake --build "%helpers%" --parallel 4 || goto fail
if not exist "%out%\jars\" mkdir "%out%\jars" || goto fail
for %%J in (JavaCheck NewLaunch NewLaunchLegacy) do (
    copy /Y "%helpers%\jars\%%J.jar" "%out%\jars\" >nul || goto fail
)
if /i "%~1"=="--helpers-only" goto done
cargo build --locked --manifest-path launcher\Cargo.toml --bin minecraft-workspace %target_flag% %flags% || goto fail
copy /Y "%CARGO_TARGET_DIR%\%target_dir%%mode%\minecraft-workspace.exe" "%out%\SheepLauncher.exe" >nul || goto fail
:done
echo Windows build directory: %out%
popd
exit /b 0
:fail
popd
exit /b 1
