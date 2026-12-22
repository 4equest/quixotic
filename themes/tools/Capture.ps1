#requires -Version 7.3
# Regenerates ../images from VS Code and Edge. Both run with a new, empty
# profile, so your own settings are not used.
[CmdletBinding()]
param(
    [ValidateSet('VSCode', 'Edge')][string[]]$App = @('VSCode', 'Edge'),
    [string]$Work = "$([IO.Path]::GetTempPath())quixotic-themes-capture"
)
$ErrorActionPreference = 'Stop'
$themes = Split-Path -Parent $PSScriptRoot
$null = New-Item -ItemType Directory -Force -Path $Work, "$themes\images"
$stage = (New-Item -ItemType Directory -Path "$Work\$([guid]::NewGuid().ToString('N').Substring(0, 8))").FullName

Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class AppWindow {
    delegate bool Visitor(IntPtr window, IntPtr data);
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L, T, R, B; }
    [DllImport("user32.dll")] static extern bool EnumWindows(Visitor visit, IntPtr data);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern int GetWindowTextLengthW(IntPtr window);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, uint flags);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr window, int id, out Rect rect, int size);
    public static IntPtr Find(uint process) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((window, data) => {
            uint owner; GetWindowThreadProcessId(window, out owner);
            if (owner != process || !IsWindowVisible(window) || GetWindowTextLengthW(window) == 0) return true;
            found = window; return false;
        }, IntPtr.Zero);
        return found;
    }
}
'@
$null = [AppWindow]::SetThreadDpiAwarenessContext([IntPtr]-4)

function Save-App([string]$Name, [string]$Program, [string[]]$Arguments, [int]$Width, [int]$Height, [int]$Seconds) {
    $process = Start-Process -FilePath $Program -ArgumentList $Arguments -PassThru
    try {
        $window = [IntPtr]::Zero
        foreach ($attempt in 1..120) {
            $window = [AppWindow]::Find($process.Id)
            if ($window -ne 0) { break }
            Start-Sleep -Milliseconds 100
        }
        if ($window -eq 0) { throw "$Name did not open a window." }
        $noActivate = 0x0014
        $null = [AppWindow]::SetWindowPos($window, 0, -9000, 0, $Width, $Height, $noActivate)
        Start-Sleep -Seconds $Seconds
        # The size can be adjusted once more after the DPI changes.
        $null = [AppWindow]::SetWindowPos($window, 0, -9000, 0, $Width, $Height, $noActivate)
        Start-Sleep -Seconds 2
        $outer = [AppWindow+Rect]::new(); $frame = [AppWindow+Rect]::new()
        $null = [AppWindow]::GetWindowRect($window, [ref]$outer)
        $null = [AppWindow]::DwmGetWindowAttribute($window, 9, [ref]$frame, 16)
        $image = [Drawing.Bitmap]::new($outer.R - $outer.L, $outer.B - $outer.T)
        $graphics = [Drawing.Graphics]::FromImage($image)
        try {
            $dc = $graphics.GetHdc()
            try { if (![AppWindow]::PrintWindow($window, $dc, 2)) { throw 'PrintWindow failed.' } }
            finally { $graphics.ReleaseHdc($dc) }
            $image.Save("$stage\$Name.png")
        } finally { $graphics.Dispose(); $image.Dispose() }
        # Remove the invisible resize border.
        $crop = '{0}x{1}+{2}+{3}' -f ($frame.R - $frame.L), ($frame.B - $frame.T), ($frame.L - $outer.L), ($frame.T - $outer.T)
        & magick "$stage\$Name.png" -crop $crop +repage -strip "$themes\images\$Name.png"
        if ($LASTEXITCODE) { throw 'Image conversion failed.' }
    } finally {
        # Only the process started here and its children.
        if (!$process.HasExited) { $process.Kill($true) }
    }
}

if ('VSCode' -in $App) {
    $code = Split-Path -Parent (Split-Path -Parent (Get-Command code.cmd -CommandType Application | Select-Object -First 1).Source)
    $null = New-Item -ItemType Directory -Path "$stage\code\User"
    $null = New-Item -ItemType Directory -Path "$stage\extensions"
    Copy-Item -LiteralPath "$themes\edge-newtab" -Destination "$stage\new-tab" -Recurse
    @{
        'workbench.colorTheme' = 'Quixotic Night'; 'workbench.startupEditor' = 'none'
        'workbench.secondarySideBar.defaultVisibility' = 'hidden'; 'chat.disableAIFeatures' = $true
        'security.workspace.trust.enabled' = $false; 'telemetry.telemetryLevel' = 'off'
        'update.mode' = 'none'; 'extensions.autoCheckUpdates' = $false; 'git.enabled' = $false; 'editor.minimap.enabled' = $false
        'workbench.enableExperiments' = $false; 'workbench.tips.enabled' = $false
    } | ConvertTo-Json | Set-Content -LiteralPath "$stage\code\User\settings.json"
    $profileArguments = @("--user-data-dir=`"$stage\code`"", "--extensions-dir=`"$stage\extensions`"")
    & "$code\bin\code.cmd" --user-data-dir "$stage\code" --extensions-dir "$stage\extensions" --install-extension "$themes\quixotic-night.vsix"
    if ($LASTEXITCODE) { throw 'The theme could not be installed.' }
    Save-App 'vscode' "$code\Code.exe" ($profileArguments + @('--skip-welcome', '--skip-release-notes', '--disable-gpu',
        '--disable-features=CalculateNativeWinOcclusion', "`"$stage\new-tab`"", "`"$stage\new-tab\tab.js`"")) 1500 900 14
}

if ('Edge' -in $App) {
    # Only the page itself. The browser colors need the installed extension.
    $edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
    $page = [Uri]::new("$themes\edge-newtab\index.html").AbsoluteUri
    $process = Start-Process -FilePath $edge -PassThru -ArgumentList @('--headless', "--user-data-dir=`"$stage\edge`"",
        '--no-first-run', '--window-size=1200,700', "--screenshot=`"$stage\edge-newtab.png`"", $page)
    if (!$process.WaitForExit(60000)) { $process.Kill($true); throw 'Edge did not finish.' }
    & magick "$stage\edge-newtab.png" -strip "$themes\images\edge-newtab.png"
    if ($LASTEXITCODE) { throw 'Image conversion failed.' }
}
Get-Item "$themes\images\*" | Select-Object Name, Length
