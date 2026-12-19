@echo off
cd /d "%~dp0"
where cargo >nul 2>nul || (echo Install Rust first: https://rustup.rs & pause & exit /b 1)
cargo build --release
if errorlevel 1 (cargo build --release 2> build-log.txt & echo. & echo Build failed. Log saved in build-log.txt & pause & exit /b 1)

rem Package: zip ready to share
if exist dist rmdir /s /q dist
mkdir dist\ImageViewer
copy /y target\release\image-viewer.exe dist\ImageViewer >nul
copy /y install.bat dist\ImageViewer >nul
copy /y install.ps1 dist\ImageViewer >nul
copy /y uninstall.bat dist\ImageViewer >nul
copy /y uninstall.ps1 dist\ImageViewer >nul
copy /y target\release\image-viewer.exe . >nul
powershell -NoProfile -Command "Compress-Archive -Path 'dist\ImageViewer' -DestinationPath 'dist\ImageViewer-win64.zip' -Force"
echo.
echo Done:
echo   image-viewer.exe              (run directly)
echo   dist\ImageViewer-win64.zip    (ready to share; contains install.bat)
pause
