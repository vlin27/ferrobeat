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
function Open($f) { $p = Start-Process target\release\ferrobeat.exe $f -PassThru -RedirectStandardError "shots\err.txt"; Start-Sleep 12; $p.Refresh(); [U]::MoveWindow($p.MainWindowHandle,0,0,1024,740,$true) | Out-Null; [U]::SetForegroundWindow($p.MainWindowHandle) | Out-Null; Start-Sleep 2; $p }
$env:FBEXE = "$pwd\target\release\ferrobeat.exe"; $env:FBOUT = "$pwd\shots"; $env:PYTHONUTF8 = '1'
function Big($p) { [U]::MoveWindow($p.MainWindowHandle,0,0,1440,900,$true) | Out-Null; Start-Sleep 2 }
Copy-Item .check\house.fbeat song.fbeat
$p = Open 'song.fbeat'; "title: $($p.MainWindowTitle) running: $(!$p.HasExited)"; Shot 1-open
[Windows.Forms.SendKeys]::SendWait(' '); Start-Sleep 3; [Windows.Forms.SendKeys]::SendWait(' ')
Click 24 128; Start-Sleep 1; [Windows.Forms.SendKeys]::SendWait('^s'); Start-Sleep 3; Shot 2-saved
$b = (Get-Content -Raw song.fbeat | ConvertFrom-Json); "muted: $(($b.channels | Where-Object mute).name -join ',') version $($b.version)"
Click 135 48; Click 169 97; Start-Sleep 1; Shot 3-ai
Click 38 99; Start-Sleep 1; Shot 4-ai-on
"--- tools"; python .check\app_tools.py $env:FBEXE 2>&1; Shot 5-made; "--- styles"; python .check\sweep.py '' 2 2>&1

"running: $(!$p.HasExited)"; Get-ChildItem shots | Select-Object Name, Length
Remove-Item shots\*.wav, shots\*.flac
Stop-Process $p
$c = [Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq 'image/jpeg'
$q = New-Object Drawing.Imaging.EncoderParameters 1; $q.Param[0] = New-Object Drawing.Imaging.EncoderParameter ([Drawing.Imaging.Encoder]::Quality), 55L
foreach ($n in '1-open','4-ai-on','5-made') {
  $i = [Drawing.Image]::FromFile("$pwd\shots\$n.png"); $m = New-Object IO.MemoryStream; $i.Save($m, $c, $q)
  $t = [Convert]::ToBase64String($m.ToArray()); "SHOT $n"; for ($k = 0; $k -lt $t.Length; $k += 4000) { "B64 " + $t.Substring($k, [Math]::Min(4000, $t.Length - $k)) }
}
