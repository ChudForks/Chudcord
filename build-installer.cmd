@echo off
rem Builds dist\ChudcordSetup-<version>.exe: Chudcord's installer for Windows,
rem and next to it ChudcordSetup-<version>.exe.sha256, its checksum (for
rem anyone downloading it to check they got exactly this file), and, on the
rem PC that has Chudcord's update key, ChudcordSetup-<version>.exe.sig: the
rem signature installed copies need before they update to it (see
rem apps\setup\src\bin\sign.rs).
rem It builds Chudcord, the uninstaller and the setup program, then
rem chudcord-pack appends the first two to the setup program as a ZIP archive
rem (a self-extracting ZIP's layout, which ZIP tools and scanners can open).
setlocal
cd /d "%~dp0"

rem Paths on the building PC (its user folder, where the code is) stay out of
rem the programs: file names in panic messages start at "~" or "chudcord".
rem (Set as Windows' flags, next to .cargo\config.toml's: with those set, Cargo
rem would ignore the same flags given as build.rustflags.)
set "REMAP=--config "target.'cfg(windows)'.rustflags=['--remap-path-prefix=%USERPROFILE%=~','--remap-path-prefix=%CD%=chudcord']""
rem (The same for C code built along the way, such as Opus: MSVC's file-name trim.)
set "CFLAGS=/d1trimfile:%USERPROFILE%\"

rem The registry's address (server\README.md) is built in from the environment
rem variable CHUDCORD_REGISTRY_URL or, without it, from the first line of
rem registry-url.local (a file that stays on this PC). Neither: no registry.
if not defined CHUDCORD_REGISTRY_URL if exist registry-url.local set /p CHUDCORD_REGISTRY_URL=<registry-url.local
if defined CHUDCORD_REGISTRY_URL (echo Registry: built in) else (echo Registry: none)

rem Native ARM64 builds use clang for BoringSSL's assembly. OpenH264
rem builds without NASM there. Ninja lets CMake use clang for .S files.
set "SUFFIX="
for /f "tokens=2" %%h in ('rustc -vV ^| findstr /b "host:"') do if "%%h"=="aarch64-pc-windows-msvc" (
    set "SUFFIX=-arm64"
    rem Some ARM64 dependencies invoke clang directly. Only cl understands /d1trimfile.
    set "CL=%CL% %CFLAGS%"
    set "CFLAGS="
    call packaging\windows-arm64.cmd || exit /b 1
    goto llvm
)

rem NASM builds BoringSSL's assembly (the TLS library of Chudcord's connection
rem to Discord, crates\discord) and gives OpenH264 (the video codec for Go Live
rem and cameras) its fast one. Its installer doesn't add it to PATH: take it
rem from where it puts it then (per user since NASM 3). CMake finds it through
rem ASM_NASM, OpenH264 through NASM.
if not defined NASM if exist "%LOCALAPPDATA%\bin\NASM\nasm.exe" set "NASM=%LOCALAPPDATA%\bin\NASM\nasm.exe"
if not defined NASM if exist "%ProgramFiles%\NASM\nasm.exe" set "NASM=%ProgramFiles%\NASM\nasm.exe"
if not defined NASM for /f "delims=" %%n in ('where nasm 2^>nul') do if not defined NASM set "NASM=%%n"
if not defined NASM (echo NASM is missing: install it, see the README's Quick Start. & exit /b 1)
if not defined ASM_NASM set "ASM_NASM=%NASM%"
echo NASM: found

:llvm
rem LLVM's libclang makes BoringSSL's Rust bindings.
if not defined LIBCLANG_PATH if exist "%ProgramFiles%\LLVM\bin\libclang.dll" set "LIBCLANG_PATH=%ProgramFiles%\LLVM\bin"
if not defined LIBCLANG_PATH (echo LLVM is missing: install it, see the README's Quick Start. & exit /b 1)
echo LLVM: found

cargo build --release %REMAP% -p chudcord || exit /b 1
cargo build --release %REMAP% -p chudcord-setup || exit /b 1

rem The installer's name carries the version (the workspace's, in Cargo.toml).
set "VER="
for /f "tokens=2 delims== " %%v in ('findstr /b /c:"version = " Cargo.toml') do if not defined VER set "VER=%%~v"
if not defined VER (echo Couldn't read the version from Cargo.toml & exit /b 1)

if not exist dist mkdir dist
target\release\chudcord-pack.exe target\release\chudcord-setup.exe "dist\ChudcordSetup-%VER%%SUFFIX%.exe" || exit /b 1
powershell -NoProfile -Command "$h = (Get-FileHash -Algorithm SHA256 'dist\ChudcordSetup-%VER%%SUFFIX%.exe').Hash.ToLower(); Set-Content -Encoding ascii 'dist\ChudcordSetup-%VER%%SUFFIX%.exe.sha256' ($h + '  ChudcordSetup-%VER%%SUFFIX%.exe')" || exit /b 1

rem What installed copies read to hear of a new version: attach it to the release too.
> dist\latest.json echo {"stable":"%VER%","beta":"%VER%"}

rem The update key's signature, made where the key is (only the maintainer's PC).
if exist "dist\ChudcordSetup-%VER%%SUFFIX%.exe.sig" del "dist\ChudcordSetup-%VER%%SUFFIX%.exe.sig"
rem (.release\update-key in this folder, which Git ignores, or the one in the
rem user's folder. chudcord-sign takes the one CHUDCORD_UPDATE_KEY names.)
if not defined CHUDCORD_UPDATE_KEY if exist "%~dp0.release\update-key" set "CHUDCORD_UPDATE_KEY=%~dp0.release\update-key"
set "KEY=%CHUDCORD_UPDATE_KEY%"
if not defined KEY set "KEY=%USERPROFILE%\.chudcord-release\update-key"
if exist "%KEY%" (
    target\release\chudcord-sign.exe sign "dist\ChudcordSetup-%VER%%SUFFIX%.exe" %VER% || exit /b 1
) else (
    echo No update key on this PC: not signed. Installed copies only update to signed installers.
)
echo.
echo Built dist\ChudcordSetup-%VER%%SUFFIX%.exe
type "dist\ChudcordSetup-%VER%%SUFFIX%.exe.sha256"
