@echo off
setlocal
cd /d "%~dp0\.."
where cargo >nul 2>nul || (echo Rust toolchain is required on the build machine. & exit /b 1)
where node >nul 2>nul || (echo Node.js 24 is required on the build machine only. & exit /b 1)
call npm ci --no-audit --no-fund || exit /b 1
rustup target add x86_64-pc-windows-msvc || exit /b 1
node scripts\build-package.mjs --target x86_64-pc-windows-msvc || exit /b 1
echo Package build completed. Check src-tauri\target\x86_64-pc-windows-msvc\release\bundle\nsis.
endlocal
