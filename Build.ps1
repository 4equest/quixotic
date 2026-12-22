#requires -Version 7.3
# Builds the programs into out\. Nothing is installed or registered.
[CmdletBinding()]
param(
    [ValidateSet('OSD', 'Calendar', 'Rainmeter', 'Cursor', 'Icons', 'Themes', 'Mods', 'Borders')]
    [string[]]$Component,
    [switch]$Test
)
$ErrorActionPreference = 'Stop'

function Invoke-Native([string]$Command, [string[]]$Arguments) {
    & $Command @Arguments
    if ($LASTEXITCODE) { throw "$Command $($Arguments[0]) failed with exit code $LASTEXITCODE." }
}

function Build-Cargo([string]$Folder) {
    $options = @('--release', '--locked', '--quiet', '--manifest-path', "$PSScriptRoot\$Folder\Cargo.toml")
    Invoke-Native cargo (@('build') + $options)
    if ($Test) { Invoke-Native cargo (@('test') + $options) }
}

# Other repositories, built as well if they are in repos\.
$optional = @{ Mods = 'repos\my-windhawk-mods'; Borders = 'repos\tacky-borders' }
$selected = if ($Component) { $Component } else {
    @('OSD', 'Calendar', 'Rainmeter', 'Cursor', 'Icons', 'Themes') +
        @($optional.Keys | Where-Object { Test-Path -LiteralPath "$PSScriptRoot\$($optional[$_])" })
}

$previous = @{ CARGO_TARGET_DIR = $env:CARGO_TARGET_DIR; CARGO_HOME = $env:CARGO_HOME }
try {
    $env:CARGO_TARGET_DIR = "$PSScriptRoot\out\rust"
    if (Test-Path -LiteralPath "$PSScriptRoot\deps\cargo-home") { $env:CARGO_HOME = "$PSScriptRoot\deps\cargo-home" }

    foreach ($name in $selected) {
        "Building $name"
        switch ($name) {
            'OSD' { Build-Cargo 'osd' }
            'Calendar' { Build-Cargo 'calendar\panel'; Build-Cargo 'calendar\sync' }
            'Rainmeter' { Build-Cargo 'rainmeter' }
            'Cursor' {
                & "$PSScriptRoot\cursor\Build.ps1" -Output "$PSScriptRoot\out\cursor" -Check:$Test
                if ($Test) {
                    Build-Cargo 'cursor'
                    Build-Cargo 'cursor\tools\metric'
                    & "$PSScriptRoot\cursor\tests\Install.Tests.ps1"
                }
            }
            'Icons' {
                & "$PSScriptRoot\icons\Build.ps1" Build -Output "$PSScriptRoot\out\icons"
                if ($Test) { & "$PSScriptRoot\icons\Build.ps1" Check -Output "$PSScriptRoot\out\icons" }
            }
            'Themes' {
                & "$PSScriptRoot\themes\Build.ps1"
                if ($Test) { Invoke-Native node @('--test', "$PSScriptRoot\themes\tests.mjs") }
            }
            'Mods' { & "$PSScriptRoot\repos\my-windhawk-mods\build.ps1" -Test:$Test }
            'Borders' {
                Push-Location -LiteralPath "$PSScriptRoot\repos\tacky-borders"
                try {
                    Invoke-Native cargo @('build', '--release', '--locked', '--quiet')
                    if ($Test) { Invoke-Native cargo @('test', '--release', '--locked', '--quiet', '--lib') }
                } finally { Pop-Location }
            }
        }
    }
} finally {
    # Setting a variable to $null would leave an empty one, which Cargo rejects.
    foreach ($name in $previous.Keys) {
        if ($null -eq $previous[$name]) { Remove-Item -LiteralPath "Env:$name" -ErrorAction Ignore }
        else { Set-Item -LiteralPath "Env:$name" -Value $previous[$name] }
    }
}
"Finished. The results are in $PSScriptRoot\out."
