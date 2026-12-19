$ErrorActionPreference = 'Stop'
$dir = Join-Path $env:LOCALAPPDATA 'Programs\ImageViewer'
$exe = Join-Path $dir 'image-viewer.exe'
$exts = '.png', '.jpg', '.jpeg', '.jfif', '.gif', '.webp', '.bmp', '.tif', '.tiff', '.ico', '.tga', '.dds', '.pnm', '.pbm', '.pgm', '.ppm', '.qoi', '.hdr', '.exr', '.ff', '.svg', '.svgz', '.psd', '.avif', '.heic', '.heif', '.jxl', '.jxr', '.wdp', '.dng', '.cr2', '.cr3', '.nef', '.arw', '.orf', '.rw2', '.raf', '.srw', '.pef'
$prog = 'ImageViewer.Image'
$cls = 'HKCU:\Software\Classes'

Get-Process image-viewer -ErrorAction SilentlyContinue | Stop-Process -Force
New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'image-viewer.exe') $dir -Force

# File type handler
New-Item -Force "$cls\$prog" -Value 'Image' | Out-Null
New-Item -Force "$cls\$prog\DefaultIcon" -Value "`"$exe`",0" | Out-Null
New-Item -Force "$cls\$prog\shell\open\command" -Value "`"$exe`" `"%1`"" | Out-Null
foreach ($e in $exts) {
    New-Item -Force "$cls\$e\OpenWithProgids" | Out-Null
    New-ItemProperty "$cls\$e\OpenWithProgids" -Name $prog -Value '' -PropertyType String -Force | Out-Null
}

# Register as a default-app candidate
$cap = 'HKCU:\Software\ImageViewer\Capabilities'
New-Item -Force "$cap\FileAssociations" | Out-Null
Set-ItemProperty $cap ApplicationName 'Image Viewer'
Set-ItemProperty $cap ApplicationDescription 'Fast, lightweight image viewer'
foreach ($e in $exts) { Set-ItemProperty "$cap\FileAssociations" $e $prog }
New-Item -Force 'HKCU:\Software\RegisteredApplications' | Out-Null
Set-ItemProperty 'HKCU:\Software\RegisteredApplications' ImageViewer 'Software\ImageViewer\Capabilities'

# Start menu shortcut
$lnk = (New-Object -ComObject WScript.Shell).CreateShortcut("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Image Viewer.lnk")
$lnk.TargetPath = $exe
$lnk.Save()

Add-Type -Namespace W -Name S -MemberDefinition '[DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, uint f, System.IntPtr a, System.IntPtr b);'
[W.S]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)

Write-Host 'Installed. Windows only lets you choose the default yourself:'
Write-Host 'in the Settings page that opens, search for "Image Viewer" and set it as default for the image types.'
Start-Process 'ms-settings:defaultapps'
