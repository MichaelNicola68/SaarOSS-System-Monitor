@echo off
setlocal
cd /d "%~dp0" || exit /b 1
where rustc.exe >nul 2>nul || (echo Rust fuer Windows x64 muss im PATH stehen. & pause & exit /b 1)
where wix.exe >nul 2>nul || (echo WiX Toolset 7 muss im PATH stehen. & pause & exit /b 1)
set "BAUDATEI=Neubau-%RANDOM%-%RANDOM%.exe"
if exist "%BAUDATEI%" exit /b 1
rustc.exe --edition=2021 bauen.rs -o "%BAUDATEI%" || (pause & exit /b 1)
".\%BAUDATEI%"
set "STATUS=%ERRORLEVEL%"
pause
exit /b %STATUS%
