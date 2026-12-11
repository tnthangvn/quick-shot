# Cài QuickShot cho người dùng hiện tại (không cần quyền admin):
#   - copy vào %LOCALAPPDATA%\Programs\QuickShot
#   - tạo lối tắt trong Start Menu
#   - gán phím Print (tiến trình nền nhỏ, tự chạy khi đăng nhập)
# Chạy bằng cách bấm đúp install.cmd.
param([switch]$NoHotkey, [string]$Key = "Print")
$ErrorActionPreference = "Stop"
$src = Split-Path -Parent $MyInvocation.MyCommand.Path
$dst = Join-Path $env:LOCALAPPDATA "Programs\QuickShot"
$exe = Join-Path $dst "bin\quickshot.exe"

# Tắt bản đang chạy (tiến trình nền phím tắt) để ghi đè được file.
Get-Process quickshot -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

if ((Resolve-Path $src).Path -ne $dst) {
    New-Item -ItemType Directory -Force -Path $dst | Out-Null
    foreach ($d in "bin", "lib", "share") {
        Copy-Item -Recurse -Force (Join-Path $src $d) $dst
    }
    Copy-Item -Force (Join-Path $src "uninstall.cmd"), (Join-Path $src "uninstall.ps1"), (Join-Path $src "quickshot.svg") $dst
}

$shell = New-Object -ComObject WScript.Shell
$menu = Join-Path ([Environment]::GetFolderPath("Programs")) "QuickShot.lnk"
$lnk = $shell.CreateShortcut($menu)
$lnk.TargetPath = $exe
$lnk.Arguments = "gui"
$lnk.WorkingDirectory = Join-Path $dst "bin"
$lnk.IconLocation = "$exe,0"
$lnk.Description = "Chụp màn hình & chú thích"
$lnk.Save()

# Tên lối tắt phải là chữ không dấu: WScript.Shell không lưu được tên có dấu.
$settings = Join-Path ([Environment]::GetFolderPath("Programs")) "QuickShot Settings.lnk"
$lnk = $shell.CreateShortcut($settings)
$lnk.TargetPath = $exe
$lnk.Arguments = "settings"
$lnk.WorkingDirectory = Join-Path $dst "bin"
$lnk.Save()

if (-not $NoHotkey) {
    # Không dùng -Wait: nó chờ cả tiến trình nền giữ phím (không bao giờ thoát).
    $p = Start-Process -FilePath $exe -ArgumentList "hotkey", "--key", "`"$Key`"" -PassThru -WindowStyle Hidden
    $p.WaitForExit()
}

Write-Host "Đã cài QuickShot vào $dst"
if (-not $NoHotkey) { Write-Host "Bấm phím $Key để chụp (hoặc mở QuickShot trong Start Menu)." }
Write-Host "Gỡ: chạy uninstall.cmd trong $dst"
