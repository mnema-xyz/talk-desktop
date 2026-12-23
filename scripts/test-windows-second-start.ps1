<#
Starts the real program again while a first copy is running, minimised, frozen, killed
and beside seven others, and looks at what a person would see: a second start brings the
window up, or says that the running copy does not answer. It never ends in silence, never
hangs with a frozen window, and never ends the other copy.

-Exe is the program of an unpacked portable copy (it keeps its data beside itself).
Needs a desktop session and an English system (it reads the message). Runs under Windows PowerShell 5.1 and PowerShell 7.
#>
param([Parameter(Mandatory = $true)][string]$Exe)
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class Second {
  delegate bool EnumProc(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, EnumProc f, IntPtr p);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr h, uint msg, IntPtr w, StringBuilder l, uint flags, uint timeout, out IntPtr result);
  [DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr process);
  [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr process);

  // True when the window's thread answers within the timeout.
  public static bool Answers(IntPtr h, uint ms) {
    IntPtr r;
    return SendMessageTimeout(h, 0, IntPtr.Zero, null, 0x2 /* SMTO_ABORTIFHUNG */, ms, out r) != IntPtr.Zero;
  }
  static string Class(IntPtr h) { StringBuilder s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
  static string Title(IntPtr h) { StringBuilder s = new StringBuilder(512); GetWindowText(h, s, 512); return s.ToString(); }
  static List<IntPtr> Of(uint pid) {
    List<IntPtr> found = new List<IntPtr>();
    EnumWindows(delegate (IntPtr h, IntPtr p) {
      uint owner; GetWindowThreadProcessId(h, out owner);
      if (owner == pid && IsWindowVisible(h)) found.Add(h);
      return true;
    }, IntPtr.Zero);
    return found;
  }
  // The program's main window, by the title the program looks for itself.
  public static IntPtr Main(uint pid) {
    foreach (IntPtr h in Of(pid)) if (Title(h).EndsWith("Mnema Desktop") || Title(h) == "Mnema Desktop \u2014 Instance") return h;
    return IntPtr.Zero;
  }
  // The message box of a process, and the text in it.
  public static IntPtr Box(uint pid) { foreach (IntPtr h in Of(pid)) if (Class(h) == "#32770") return h; return IntPtr.Zero; }
  public static string BoxText(IntPtr box) {
    StringBuilder all = new StringBuilder();
    EnumChildWindows(box, delegate (IntPtr h, IntPtr p) {
      if (Class(h) == "Static") {
        StringBuilder s = new StringBuilder(1024); IntPtr r;
        SendMessageTimeout(h, 0x0D /* WM_GETTEXT */, new IntPtr(1024), s, 0x2, 1000, out r);
        all.Append(s.ToString());
      }
      return true;
    }, IntPtr.Zero);
    return all.ToString();
  }
}
'@

# After the wait for the folder (1.5 s) the running copy has 3 s; the rest is for a slow machine.
$limit = 12
$name = [IO.Path]::GetFileNameWithoutExtension($Exe)
$all = New-Object System.Collections.ArrayList
$folder = Split-Path $Exe

function Start-Copy {
  $p = Start-Process -FilePath $Exe -WorkingDirectory $folder -PassThru
  $null = $p.Handle # keeps the exit code readable
  $null = $all.Add($p)
  return $p
}
function Wait-Main($p, $seconds) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ($clock.Elapsed.TotalSeconds -lt $seconds) {
    if ($p.HasExited) { throw "The program exited with $($p.ExitCode) before it showed a window" }
    $h = [Second]::Main($p.Id)
    if ($h -ne [IntPtr]::Zero) { return $h }
    Start-Sleep -Milliseconds 100
  }
  throw "No window within $seconds s"
}
# A cold machine keeps the program busy after its first window: it counts as up once it
# answered 20 times in a row (about 2 s).
function Wait-Settled($h) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  $inARow = 0
  while ($inARow -lt 20) {
    if ($clock.Elapsed.TotalSeconds -gt 60) { throw 'The program did not settle within 60 s' }
    if ([Second]::Answers($h, 1000)) { $inARow++ } else { $inARow = 0 }
    Start-Sleep -Milliseconds 100
  }
}
# A start that ends by itself: its exit code, within the limit and without a message.
function Assert-HandsOver($what) {
  $p = Start-Copy
  if (!$p.WaitForExit($limit * 1000)) { throw "${what}: the second start was still there after $limit s ($([Second]::BoxText([Second]::Box($p.Id))))" }
  if ($p.ExitCode -ne 0) { throw "${what}: exit code $($p.ExitCode), expected 0" }
  Write-Host "ok   $what (the second start ended after $([int]($p.ExitTime - $p.StartTime).TotalMilliseconds) ms with 0)"
}
# A start that says something: the box with the text within the limit; after OK the exit code is 1.
function Assert-Says($what) {
  $p = Start-Copy
  $clock = [Diagnostics.Stopwatch]::StartNew()
  $box = [IntPtr]::Zero
  while ($box -eq [IntPtr]::Zero) {
    if ($p.HasExited) { throw "${what}: the second start ended in silence with $($p.ExitCode)" }
    if ($clock.Elapsed.TotalSeconds -gt $limit) { throw "${what}: no message within $limit s" }
    Start-Sleep -Milliseconds 50
    $box = [Second]::Box($p.Id)
  }
  $after = [int]$clock.ElapsedMilliseconds
  $text = [Second]::BoxText($box)
  if ($text -notmatch 'already running but does not respond\. Wait a moment and try again\. If that does not help, end it in Task Manager and start it again\.') { throw "${what}: the message says '$text'" }
  $null = [Second]::PostMessage($box, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) # WM_CLOSE, as OK
  if (!$p.WaitForExit(5000)) { throw "${what}: still there after the message was closed" }
  if ($p.ExitCode -ne 1) { throw "${what}: exit code $($p.ExitCode), expected 1" }
  Write-Host "ok   $what (message after $after ms: $text)"
}

try {
  # A copy that an earlier step ended may take a moment to go.
  Get-Process -Name $name -ErrorAction SilentlyContinue | Wait-Process -Timeout 15 -ErrorAction SilentlyContinue
  if (Get-Process -Name $name -ErrorAction SilentlyContinue) { throw "A copy of $name is running already" }
  $first = Start-Copy
  $window = Wait-Main $first 90
  # Later it must be older than the age up to which a copy counts as starting (30 s).
  $age = [Diagnostics.Stopwatch]::StartNew()
  Wait-Settled $window
  Assert-HandsOver 'a second start hands over to the running copy'

  $null = [Second]::ShowWindowAsync($window, 6) # SW_MINIMIZE
  Start-Sleep -Seconds 1
  if (![Second]::IsIconic($window)) { throw 'The window was not minimised; the check proved nothing' }
  Assert-HandsOver 'a minimised copy comes back'
  Start-Sleep -Milliseconds 500
  if ([Second]::IsIconic($window)) { throw 'The window is still minimised' }

  while ($age.Elapsed.TotalSeconds -lt 32) { Start-Sleep -Milliseconds 200 }
  if ([Second]::NtSuspendProcess($first.Handle) -ne 0) { throw 'The first copy could not be frozen' }
  Assert-Says 'a frozen copy is named'
  # By now Windows itself knows that the window hangs.
  Assert-Says 'a frozen copy is named again'
  $null = [Second]::NtResumeProcess($first.Handle)
  Wait-Settled $window
  Assert-HandsOver 'the copy goes on, so nobody ended it'

  $null = [Second]::ShowWindowAsync($window, 6)
  Start-Sleep -Seconds 1
  if (![Second]::IsIconic($window)) { throw 'The window was not minimised; the check proved nothing' }
  $null = [Second]::NtSuspendProcess($first.Handle)
  Assert-Says 'a frozen minimised copy does not hold up the second start'

  # The advice of the message: end it, start again.
  Stop-Process -Id $first.Id -Force
  $first.WaitForExit()
  $next = Start-Copy
  $null = Wait-Main $next 60
  Write-Host 'ok   after the frozen copy was ended the program starts'
  Stop-Process -Id $next.Id -Force
  $next.WaitForExit()

  $eight = 1..8 | ForEach-Object { Start-Copy }
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while (@($eight | Where-Object { !$_.HasExited }).Count -gt 1 -and $clock.Elapsed.TotalSeconds -lt 40) { Start-Sleep -Milliseconds 100 }
  $left = @($eight | Where-Object { !$_.HasExited })
  if ($left.Count -ne 1) { throw "Of eight starts at once $($left.Count) are left; messages: $(($left | ForEach-Object { [Second]::BoxText([Second]::Box($_.Id)) }) -join ' | ')" }
  $null = Wait-Main $left[0] 60
  if ([Second]::Box($left[0].Id) -ne [IntPtr]::Zero) { throw 'The copy that is left only shows a message' }
  Write-Host "ok   of eight starts at once one runs (exit codes of the others: $(($eight | Where-Object { $_.HasExited } | ForEach-Object { $_.ExitCode }) -join ' '))"
}
finally {
  foreach ($p in $all) { if (!$p.HasExited) { $null = [Second]::NtResumeProcess($p.Handle); Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } }
}
Write-Host 'second start check passed'
