Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public class U {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int ht, bool r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
'@
[U]::SetProcessDPIAware() | Out-Null
New-Item -ItemType Directory -Force shots | Out-Null
function Shot($n) { $b = [Windows.Forms.SystemInformation]::VirtualScreen; $i = New-Object Drawing.Bitmap $b.Width, $b.Height; $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen(0,0,0,0,$i.Size); $i.Save("$pwd\shots\$n.png") }
function Click($x, $y) { [U]::SetCursorPos($x,$y) | Out-Null; Start-Sleep -m 300; [U]::mouse_event(2,0,0,0,0); Start-Sleep -m 100; [U]::mouse_event(4,0,0,0,0); Start-Sleep -m 500 }
function Open($f) { $p = Start-Process target\release\ferrobeat.exe $f -PassThru -RedirectStandardError "shots\err.txt"; Start-Sleep 12; $p.Refresh(); [U]::MoveWindow($p.MainWindowHandle,0,0,1020,740,$true) | Out-Null; [U]::SetForegroundWindow($p.MainWindowHandle) | Out-Null; Start-Sleep 2; $p }
Copy-Item .check\heavy.fbeat song.fbeat
$p = Open 'song.fbeat'; "title: $($p.MainWindowTitle) running: $(!$p.HasExited)"; Shot 1-open
Click 24 183; Shot 2-muted
[Windows.Forms.SendKeys]::SendWait('^s'); Start-Sleep 3; Shot 3-saved
$a = Get-FileHash song.fbeat; Copy-Item song.fbeat shots\saved.fbeat
"closing: $($p.CloseMainWindow())"; Start-Sleep 4; "closed: $($p.HasExited) code $($p.ExitCode)"
$p = Open 'song.fbeat'; Click 24 183; Click 24 183; [Windows.Forms.SendKeys]::SendWait('^s'); Start-Sleep 3; Shot 4-reopened
"same after reopening: $((Get-FileHash song.fbeat).Hash -eq $a.Hash)"
$p.CloseMainWindow() | Out-Null; Start-Sleep 3; "closed: $($p.HasExited)"
Get-Content shots\err.txt | Where-Object { $_ -notmatch 'assertion' } | Select-Object -First 20

$b = (Get-Content -Raw shots\saved.fbeat | ConvertFrom-Json)
"muted tracks in the saved song: $(($b.channels | Where-Object mute).name -join ',')"
$p = Open '.check\plugin.fbeat'; Click 83 294; Start-Sleep 3; Shot 5-plugin
"running with the plugin window: $(!$p.HasExited)"
Stop-Process $p
$c = [Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq 'image/jpeg'
$q = New-Object Drawing.Imaging.EncoderParameters 1; $q.Param[0] = New-Object Drawing.Imaging.EncoderParameter ([Drawing.Imaging.Encoder]::Quality), 55L
foreach ($n in '1-open','3-saved','4-reopened','5-plugin') {
  $i = [Drawing.Image]::FromFile("$pwd\shots\$n.png"); $m = New-Object IO.MemoryStream; $i.Save($m, $c, $q)
  $t = [Convert]::ToBase64String($m.ToArray()); "SHOT $n"; for ($k = 0; $k -lt $t.Length; $k += 4000) { "B64 " + $t.Substring($k, [Math]::Min(4000, $t.Length - $k)) }
}
