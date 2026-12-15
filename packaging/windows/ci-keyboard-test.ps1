# Chẩn đoán bàn phím trên máy Windows của CI (không dùng cho người dùng).
# Giả lập phím thật bằng keybd_event rồi xem quickshot có nhận phím không,
# cửa sổ chụp có lên trước không, và bàn phím ở app khác còn dùng được không.
param([Parameter(Mandatory)] [string]$Exe, [string]$OldExe = "", [string]$Out = $env:RUNNER_TEMP)
$ErrorActionPreference = "Continue"

Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class K {
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr after, string cls, string title);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, StringBuilder l);
  public static void Tap(byte vk) { keybd_event(vk, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(40); keybd_event(vk, 0, 2, UIntPtr.Zero); }
  public static void Combo(byte[] mods, byte vk) {
    foreach (var m in mods) keybd_event(m, 0, 0, UIntPtr.Zero);
    Tap(vk);
    for (int i = mods.Length - 1; i >= 0; i--) keybd_event(mods[i], 0, 2, UIntPtr.Zero);
  }
  public static string Fg() {
    var h = GetForegroundWindow(); uint pid; GetWindowThreadProcessId(h, out pid);
    var t = new StringBuilder(256); GetWindowText(h, t, 256);
    var c = new StringBuilder(256); GetClassName(h, c, 256);
    return "pid=" + pid + " class=" + c + " title=" + t;
  }
  public static uint FgPid() { uint pid; GetWindowThreadProcessId(GetForegroundWindow(), out pid); return pid; }
}
"@

$VK_ESC = 0x1B; $VK_CTRL = 0x11; $VK_ALT = 0x12; $VK_F9 = 0x78
$result = @{}

function Gui-Procs { Get-CimInstance Win32_Process -Filter "Name='quickshot.exe'" | Where-Object { $_.CommandLine -match '\sgui(\s|$)' } }

"== A. Mở gui trực tiếp, bấm Esc"
"foreground trước: " + [K]::Fg()
$g = Start-Process $Exe -ArgumentList "--debug", "gui" -PassThru -RedirectStandardError "$Out/kbA.err"
Start-Sleep -Seconds 5
"gui pid=$($g.Id); foreground: " + [K]::Fg()
$result.A_focus = ([K]::FgPid() -eq $g.Id)
[K]::Tap($VK_ESC)
Start-Sleep -Seconds 3
$result.A_esc_closes = $g.HasExited
if (-not $g.HasExited) { Stop-Process -Id $g.Id -Force }
"--- log gui A:"; Get-Content "$Out/kbA.err" | Select-String -Pattern "key|monitor|lỗi|error|warn" | Select-Object -First 30

"== B. Tiến trình nền phím tắt, bấm Ctrl+Alt+F9"
$d = Start-Process $Exe -ArgumentList "daemon", "--key", "`"<Ctrl><Alt>F9`"" -PassThru
Start-Sleep -Seconds 2
"daemon pid=$($d.Id) chạy=$(-not $d.HasExited)"
[K]::Combo([byte[]]@($VK_CTRL, $VK_ALT), $VK_F9)
Start-Sleep -Seconds 5
$gp = Gui-Procs | Select-Object -First 1
$result.B_gui_started = [bool]$gp
"gui từ phím tắt: $($gp.ProcessId); foreground: " + [K]::Fg()
if ($gp) {
  $result.B_focus = ([K]::FgPid() -eq $gp.ProcessId)
  [K]::Tap($VK_ESC)
  Start-Sleep -Seconds 3
  $result.B_esc_closes = -not (Get-Process -Id $gp.ProcessId -ErrorAction SilentlyContinue)
  Gui-Procs | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
}

"== C. Có tiến trình nền, gõ chữ vào Notepad"
$n = Start-Process notepad -PassThru
Start-Sleep -Seconds 3
$n.Refresh()
[void][K]::SetForegroundWindow($n.MainWindowHandle)
Start-Sleep -Milliseconds 500
"foreground: " + [K]::Fg()
foreach ($c in [char[]]"ABC") { [K]::Tap([byte][int]$c) }
Start-Sleep -Seconds 1
$text = ""
foreach ($cls in "Edit", "RichEditD2DPT") {
  $e = [K]::FindWindowEx($n.MainWindowHandle, [IntPtr]::Zero, $cls, $null)
  if ($e -ne [IntPtr]::Zero) { $sb = New-Object System.Text.StringBuilder 256; [void][K]::SendMessage($e, 0x0D, [IntPtr]256, $sb); $text = $sb.ToString(); break }
}
"notepad nhận: '$text'"
$result.C_notepad_typing = ($text -match "abc")
Stop-Process -Id $n.Id -Force -ErrorAction SilentlyContinue
Stop-Process -Id $d.Id -Force -ErrorAction SilentlyContinue

function Test-ConsoleHeld([string]$X, [string]$Label) {
  # Như bấm đúp install.cmd: một cửa sổ cmd chạy "quickshot hotkey". Khi cmd xong,
  # cửa sổ console (conhost) phải đóng; còn sống nghĩa là quickshot đã bám vào nó.
  $c = Start-Process cmd.exe -ArgumentList "/c", "`"`"$X`" hotkey --key `"<Ctrl><Alt>F9`"`"" -PassThru
  if (-not $c.WaitForExit(20000)) { "[$Label] cmd không thoát"; return $true }
  Start-Sleep -Seconds 3
  $held = [bool](Get-CimInstance Win32_Process -Filter "Name='conhost.exe' AND ParentProcessId=$($c.Id)")
  $daemon = Get-CimInstance Win32_Process -Filter "Name='quickshot.exe'" | Where-Object { $_.CommandLine -like "*daemon*" }
  "[$Label] tiến trình nền chạy=$([bool]$daemon) ; cửa sổ cmd còn giữ mở=$held"
  Start-Process $X -ArgumentList "hotkey", "--remove" -Wait -WindowStyle Hidden
  Get-Process quickshot -ErrorAction SilentlyContinue | Stop-Process -Force
  return $held
}

"== D. Cửa sổ cmd lúc cài có bị giữ mở không"
$r = Test-ConsoleHeld $Exe "bản mới"; $r[0]; $result.D_new_console_held = $r[-1]
if ($OldExe) { $r = Test-ConsoleHeld $OldExe "bản 1.0.0"; $r[0]; $result.D_old_console_held = $r[-1] }

"== Kết quả"
$result.GetEnumerator() | Sort-Object Name | Format-Table -AutoSize | Out-String
$bad = @()
foreach ($k in "A_focus", "A_esc_closes", "B_gui_started", "B_focus", "B_esc_closes", "C_notepad_typing") { if (-not $result[$k]) { $bad += $k } }
if ($result.D_new_console_held) { $bad += "D_new_console_held" }
if ($bad) { throw "Lỗi bàn phím: $($bad -join ', ')" }
"Bàn phím OK"
