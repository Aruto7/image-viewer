$cls = 'HKCU:\Software\Classes'
Get-Process image-viewer -ErrorAction SilentlyContinue | Stop-Process -Force
foreach ($e in '.png', '.jpg', '.jpeg', '.jfif', '.gif', '.webp', '.bmp', '.tif', '.tiff', '.ico', '.tga', '.dds', '.pnm', '.pbm', '.pgm', '.ppm', '.qoi', '.hdr', '.exr', '.ff', '.svg', '.svgz', '.psd', '.avif', '.heic', '.heif', '.jxl', '.jxr', '.wdp', '.dng', '.cr2', '.cr3', '.nef', '.arw', '.orf', '.rw2', '.raf', '.srw', '.pef') {
    Remove-ItemProperty "$cls\$e\OpenWithProgids" -Name 'ImageViewer.Image' -ErrorAction SilentlyContinue
}
Remove-Item -Recurse -Force "$cls\ImageViewer.Image", 'HKCU:\Software\ImageViewer' -ErrorAction SilentlyContinue
Remove-ItemProperty 'HKCU:\Software\RegisteredApplications' -Name ImageViewer -ErrorAction SilentlyContinue
Remove-Item -Force "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Image Viewer.lnk" -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force (Join-Path $env:LOCALAPPDATA 'Programs\ImageViewer') -ErrorAction SilentlyContinue
Write-Host 'Uninstalled.'
