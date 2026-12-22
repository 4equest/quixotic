#requires -Version 7.3
# Draws the cursors from source. Nothing is registered with Windows.
[CmdletBinding()]
param(
    [string]$Output = "$PSScriptRoot\target\artwork",
    # Compare the result with assets\ without changing it.
    [switch]$Check,
    # Replace assets\ with the result.
    [switch]$Update,
    # Regenerate images\ from assets\. Requires ImageMagick 7.
    [switch]$Images
)
$ErrorActionPreference = 'Stop'
$Output = [IO.Path]::GetFullPath($Output, $PWD.ProviderPath)
$null = New-Item -ItemType Directory -Force -Path "$Output\assets\ime"

function Invoke-Native([string]$Command, [string[]]$Arguments) {
    & $Command @Arguments
    if ($LASTEXITCODE) { throw "$(Split-Path -Leaf $Command) failed with exit code $LASTEXITCODE." }
}

$badges = "$Output\ime-cursors.exe"
Invoke-Native "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" @(
    '/nologo', '/optimize+', '/r:System.Drawing.dll', "/out:$badges", "$PSScriptRoot\tools\make_ime_cursors.cs")

Push-Location -LiteralPath $Output
try {
    Invoke-Native cargo @('run', '--release', '--quiet', '--manifest-path', "$PSScriptRoot\Cargo.toml", '--example', 'artwork')
} finally { Pop-Location }
Invoke-Native $badges @($Output)

$files = Get-ChildItem -LiteralPath "$Output\assets" -Filter *.cur -Recurse -File
if ($files.Count -ne 31) { throw "Expected 31 cursors, found $($files.Count)." }
foreach ($file in $files) {
    $relative = [IO.Path]::GetRelativePath($Output, $file.FullName)
    $saved = "$PSScriptRoot\$relative"
    if ($Update) { Copy-Item -LiteralPath $file.FullName -Destination $saved }
    elseif ($Check -and (Get-FileHash -LiteralPath $file.FullName).Hash -ne (Get-FileHash -LiteralPath $saved).Hash) {
        throw "The generated cursor differs: $relative"
    }
}

if ($Images) {
    $folder = "$PSScriptRoot\images"
    $null = New-Item -ItemType Directory -Force -Path $folder
    Push-Location -LiteralPath $PSScriptRoot
    try {
        $preview = @('run', '--release', '--quiet', '--example', 'preview', '--')
        Invoke-Native cargo ($preview + @("$Output\scheme.png", 'en'))
        Invoke-Native cargo ($preview + @("$Output\scheme.ja.png", 'ja'))
    } finally { Pop-Location }
    Invoke-Native $badges @($PSScriptRoot, '--preview', "$Output\ime.png")
    foreach ($name in 'scheme', 'scheme.ja', 'ime') {
        Invoke-Native magick @("$Output\$name.png", '-strip', "$folder\$name.png")
    }
    # One frame per file, always the 128 px image. IME canvases are twice as
    # large with the original cursor in the top left corner.
    $frames = @('arrow', 'hand', 'grab', 'grabbing', 'wait', 'appstarting', 'text',
        'ime\text-hiragana', 'ime\text-katakana', 'ime\text-alpha') | ForEach-Object {
        '('; "$PSScriptRoot\assets\$_.cur[9]"; '-background'; '#101313'; '-gravity'; 'NorthWest'
        '-extent'; '256x256'; '-flatten'; ')'
    }
    Invoke-Native magick (@('-delay', '90') + $frames +
        @('-crop', '200x160+0+0', '+repage', '-bordercolor', '#101313', '-border', '16', '-loop', '0', '-strip', "$folder\cursors.gif"))
}
"$($files.Count) cursors: $Output\assets"
