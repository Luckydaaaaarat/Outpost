@echo off
REM Builds OutpostSandbox.exe on Windows. Needs Rust: https://rustup.rs
where cargo >nul 2>nul || (echo Rust is not installed. Get it from https://rustup.rs and re-run this file. & pause & exit /b 1)
cargo build --release
if errorlevel 1 (echo Build failed. & pause & exit /b 1)
copy /Y target\release\madness_outpost.exe OutpostSandbox.exe >nul
echo.
echo Done: OutpostSandbox.exe is in this folder. Double-click it to play.
pause
