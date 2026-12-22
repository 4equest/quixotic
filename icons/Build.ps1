#requires -Version 7.3
# Builds the icons from svg\ and the folder theme from the installed Windows.
# Nothing is registered with Windows.
[CmdletBinding()]
param(
    # Build: create both. Check: verify an earlier build. Images: redraw images\.
    # Survey: list the Windows folder resources used by the theme.
    [ValidateSet('Build', 'Check', 'Images', 'Survey')][string]$Action = 'Build',
    [string]$Output = "$PSScriptRoot\target\icons"
)
$ErrorActionPreference = 'Stop'
$Output = [IO.Path]::GetFullPath($Output, $PWD.ProviderPath)
function Invoke-Native([string]$Command, [string[]]$Arguments) {
    & $Command @Arguments
    if ($LASTEXITCODE) { throw "$(Split-Path -Leaf $Command) failed with exit code $LASTEXITCODE." }
}
$saved = @{}
foreach ($name in 'TEMP', 'TMP', 'Path', 'LIB', 'MAGICK_TEMPORARY_PATH', 'MAGICK_THREAD_LIMIT', 'QUIXOTIC_MAGICK', 'QUIXOTIC_THEME_OUT', 'QUIXOTIC_ART_ROOT') {
    $saved[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}
Push-Location -LiteralPath $PSScriptRoot
try {
    $null = New-Item -ItemType Directory -Force -Path "$Output\build", "$Output\assets", "$Output\theme\tmp"
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    $msvc = Get-ChildItem "$vs\VC\Tools\MSVC\*\bin\Hostx64\x64\link.exe" | Sort-Object FullName | Select-Object -Last 1 -ExpandProperty DirectoryName
    $sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\Lib\*\um\x64\user32.lib" | Sort-Object FullName | Select-Object -Last 1
    if (!$msvc -or !$sdk) { throw 'Install the Visual Studio C++ x64 tools and the Windows SDK.' }
    $library = Split-Path -Parent (Split-Path -Parent $sdk.DirectoryName)
    $env:LIB = "$([IO.Path]::GetFullPath("$msvc\..\..\..\lib\x64"));$library\um\x64;$library\ucrt\x64"
    $env:Path = "$msvc;$env:Path"
    $env:TEMP = $env:TMP = $env:MAGICK_TEMPORARY_PATH = "$Output\build"
    $env:MAGICK_THREAD_LIMIT = '1'
    $env:QUIXOTIC_MAGICK = (Get-Command magick.exe -CommandType Application | Select-Object -First 1).Source
    $env:QUIXOTIC_THEME_OUT = "$Output\theme"
    $env:QUIXOTIC_ART_ROOT = $PSScriptRoot.Replace('\', '/')
    $flags = @('--edition', '2024', '-O')

    if ($Action -ne 'Survey') {
        Invoke-Native rustc ($flags + @("$PSScriptRoot\build.rs", '-o', "$Output\build\icons.exe"))
        Set-Location -LiteralPath $Output
        Invoke-Native "$Output\build\icons.exe" @("--$($Action.ToLowerInvariant())")
    }
    if ($Action -eq 'Images') {
        $null = New-Item -ItemType Directory -Force -Path "$PSScriptRoot\images"
        Copy-Item -LiteralPath "$Output\icons.png", "$Output\icons.ja.png", "$Output\sizes.png" -Destination "$PSScriptRoot\images"
        return
    }
    Invoke-Native rustc ($flags + @("$PSScriptRoot\theme\build.rs", '-o', "$Output\theme\tmp\theme.exe"))
    Set-Location -LiteralPath "$Output\theme"
    Invoke-Native "$Output\theme\tmp\theme.exe" @($Action)
    Invoke-Native "$Output\theme\tmp\theme.exe" @("Shell$Action")
    if ($Action -eq 'Build') { Copy-Item -LiteralPath "$PSScriptRoot\theme\theme.ini" -Destination "$Output\theme" }
    "Output: $Output"
} finally {
    Pop-Location
    foreach ($name in $saved.Keys) {
        if ($null -eq $saved[$name]) { Remove-Item -LiteralPath "Env:$name" -ErrorAction Ignore }
        else { Set-Item -LiteralPath "Env:$name" -Value $saved[$name] }
    }
}
