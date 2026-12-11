# Gỡ QuickShot: bỏ phím tắt, lối tắt Start Menu và thư mục cài đặt.
# Cấu hình trong %APPDATA%\quickshot được giữ lại.
$dst = Join-Path $env:LOCALAPPDATA "Programs\QuickShot"
$exe = Join-Path $dst "bin\quickshot.exe"
if (Test-Path $exe) {
    $p = Start-Process -FilePath $exe -ArgumentList "hotkey", "--remove" -PassThru -WindowStyle Hidden
    $p.WaitForExit()
}
Get-Process quickshot -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$programs = [Environment]::GetFolderPath("Programs")
Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $programs "QuickShot.lnk"), (Join-Path $programs "QuickShot - Cài đặt.lnk")
# Script này có thể đang nằm trong $dst: xoá sau khi thoát.
Start-Process -WindowStyle Hidden cmd.exe -ArgumentList "/c", "ping -n 3 127.0.0.1 >nul & rmdir /s /q `"$dst`""
Write-Host "Đã gỡ QuickShot (cấu hình trong %APPDATA%\quickshot vẫn giữ)."
