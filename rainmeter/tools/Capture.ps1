#requires -Version 7.3
# Regenerates ../images from the real skins and plugin. It runs a separate
# portable copy of Rainmeter off screen, with its own settings and shared memory.
[CmdletBinding()]
param(
    [ValidateSet('en', 'ja')][string]$Language = 'en',
    [string]$Rainmeter = "$env:ProgramFiles\Rainmeter",
    [string]$Work = "$PSScriptRoot\..\target\capture"
)
$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
$images = "$project\images"
$Work = [IO.Path]::GetFullPath($Work)
$channel = "Local\QuixoticCapture-$PID"
$null = New-Item -ItemType Directory -Force -Path $images, $Work
# A new directory for every run, so nothing existing is overwritten.
$stage = (New-Item -ItemType Directory -Path "$Work\$([guid]::NewGuid().ToString('N').Substring(0,8))").FullName

$target = $env:CARGO_TARGET_DIR
try {
    $env:CARGO_TARGET_DIR = "$Work\build-$Language"
    $env:QUIXOTIC_PROGRESS_NAME = $channel
    $env:QUIXOTIC_LANGUAGE = $Language
    cargo build --release --manifest-path "$project\Cargo.toml"
    if ($LASTEXITCODE) { throw 'The plugin build failed.' }
} finally {
    if ($null -eq $target) { Remove-Item Env:CARGO_TARGET_DIR } else { $env:CARGO_TARGET_DIR = $target }
    Remove-Item Env:QUIXOTIC_PROGRESS_NAME, Env:QUIXOTIC_LANGUAGE
}

foreach ($item in 'Rainmeter.exe', 'Rainmeter.dll', 'Rainmeter.exe.config', 'Languages') {
    Copy-Item -LiteralPath "$Rainmeter\$item" -Destination $stage -Recurse
}
$null = New-Item -ItemType Directory -Path "$stage\Plugins", "$stage\Skins"
Copy-Item -LiteralPath "$Work\build-$Language\release\QuixoticDesktop.dll" -Destination "$stage\Plugins"
Copy-Item -LiteralPath "$project\Skins\Quixotic" -Destination "$stage\Skins" -Recurse
foreach ($skin in 'Activity', 'Drives') {
    # The scale, window background and drive usage differ from the published skin.
    $file = "$stage\Skins\Quixotic\$skin\$skin.ini"
    $text = [IO.File]::ReadAllText($file).Replace("[Rainmeter]`r`n", "[Rainmeter]`r`nBackgroundMode=2`r`nSolidColor=24,28,28`r`n")
    $text = $text.Replace("`r`nS=1`r`n", "`r`nS=1.5`r`n")
    foreach ($drive in @{ Row = 1; Used = 62 }, @{ Row = 2; Used = 35 }, @{ Row = 3; Used = 81 }, @{ Row = 4; Used = 0 }) {
        # Sample values instead of the drives of this PC. The fourth row is empty.
        $total = if ($drive.Used) { 100 } else { 0 }
        $text = $text -replace "(?m)(^\[Total$($drive.Row)\]\r?\n)Measure=FreeDiskSpace\r?\nDrive=.*\r?\nIgnoreRemovable=0\r?\nTotal=1", "`$1Measure=Calc`r`nFormula=$total"
        $text = $text -replace "(?m)(^\[Used$($drive.Row)\]\r?\n)Measure=FreeDiskSpace\r?\nDrive=.*\r?\nIgnoreRemovable=0\r?\nInvertMeasure=1", "`$1Measure=Calc`r`nFormula=$($drive.Used)`r`nMinValue=0`r`nMaxValue=100"
    }
    if ($text.Contains('Measure=FreeDiskSpace')) { throw 'The drive measures changed.' }
    [IO.File]::WriteAllText($file, $text, [Text.Encoding]::Unicode)
}
$window = "Active=1`r`nWindowX=-9000`r`nWindowY=-9000`r`nKeepOnScreen=0`r`nSavePosition=0`r`nClickThrough=1`r`nAlwaysOnTop=-2`r`n"
$settings = "[Rainmeter]`r`nSkinPath=$stage\Skins\`r`nTrayIcon=0`r`nDisableVersionCheck=1`r`nLogging=0`r`nHardwareAcceleration=0`r`n" +
    "[Quixotic\Activity]`r`n$window[Quixotic\Drives]`r`n$window"
[IO.File]::WriteAllText("$stage\Rainmeter.ini", $settings, [Text.Encoding]::Unicode)

Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class SkinWindow {
    delegate bool Visitor(IntPtr window, IntPtr data);
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L, T, R, B; }
    [DllImport("user32.dll")] static extern bool EnumWindows(Visitor visit, IntPtr data);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr window, StringBuilder text, int size);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    public static IntPtr Find(uint process, string name) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((window, data) => {
            uint owner; GetWindowThreadProcessId(window, out owner);
            var text = new StringBuilder(1024); GetWindowTextW(window, text, text.Capacity);
            if (owner == process && text.ToString().EndsWith(name)) { found = window; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
'@
function Save-Window([IntPtr]$Window, [string]$Path) {
    $r = [SkinWindow+Rect]::new()
    if (![SkinWindow]::GetWindowRect($Window, [ref]$r)) { throw 'The skin window is gone.' }
    $image = [Drawing.Bitmap]::new($r.R - $r.L, $r.B - $r.T)
    $g = [Drawing.Graphics]::FromImage($image)
    try {
        $dc = $g.GetHdc()
        try { if (![SkinWindow]::PrintWindow($Window, $dc, 2)) { throw 'PrintWindow failed.' } }
        finally { $g.ReleaseHdc($dc) }
        $image.Save($Path)
    } finally { $g.Dispose(); $image.Dispose() }
}
# Rainmeter draws in unscaled pixels, so measure its windows the same way.
$null = [SkinWindow]::SetThreadDpiAwarenessContext([IntPtr]-1)
$mutex = [Threading.Mutex]::new($false, "$channel-Writers")
$memory = [IO.MemoryMappedFiles.MemoryMappedFile]::CreateNew($channel, 1024)
$view = $memory.CreateViewAccessor()
function Publish([double]$outer, [double]$inner, [string]$state = 'running') {
    $json = @{
        active = $true; updated = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds(); count = 2
        percent = $outer; state = 'running'; remainingSec = [int](1.5 * (100 - $outer)); speedBps = 9e7
        second = @{ percent = $inner; state = $state }
    } | ConvertTo-Json -Compress
    $bytes = [byte[]]::new(1024)
    $null = [Text.Encoding]::UTF8.GetBytes($json, 0, $json.Length, $bytes, 0)
    $null = $mutex.WaitOne()
    try { $view.WriteArray(0, $bytes, 0, 1024) } finally { $mutex.ReleaseMutex() }
}
$app = $null
try {
    Publish 0 0
    $app = Start-Process -FilePath "$stage\Rainmeter.exe" -ArgumentList "`"$stage\Rainmeter.ini`"" -PassThru
    foreach ($attempt in 1..40) {
        Publish 0 0
        Start-Sleep -Milliseconds 250
        $activity = [SkinWindow]::Find($app.Id, 'Activity.ini')
        $drives = [SkinWindow]::Find($app.Id, 'Drives.ini')
        if ($activity -ne 0 -and $drives -ne 0) { break }
    }
    if ($activity -eq 0 -or $drives -eq 0) { throw 'The skins did not start.' }
    foreach ($i in 0..33) {
        $outer = [Math]::Min(100, 3 * $i + 1)
        Publish $outer ([Math]::Min(100, 1.6 * $i + 20)) ($(if ($i -in 14..19) { 'paused' } else { 'running' }))
        # The plugin and the skin each poll every 500 ms.
        Start-Sleep -Milliseconds 1150
        Save-Window $activity ('{0}\frame-{1:00}.png' -f $stage, $i)
    }
    Save-Window $drives "$stage\drives.png"
} finally {
    if ($app -and !$app.HasExited) { Stop-Process -InputObject $app }
    $view.Dispose(); $memory.Dispose(); $mutex.Dispose()
}
magick "$stage\drives.png" -trim +repage -bordercolor "#181C1C" -border 24 -strip "$images\drives.png"
$suffix = if ($Language -eq 'ja') { '.ja' } else { '' }
magick -delay 14 "$stage\frame-*.png" -resize 360x360 -layers Optimize -loop 0 -strip "$images\activity$suffix.gif"
if ($LASTEXITCODE) { throw 'Image conversion failed.' }
Get-Item "$images\*" | Select-Object Name, Length
