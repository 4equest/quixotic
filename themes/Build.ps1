#requires -Version 7.3
# Regenerates the theme files from palette.json and packs quixotic-night.vsix.
$ErrorActionPreference = 'Stop'
& node "$PSScriptRoot\build.mjs"
if ($LASTEXITCODE) { throw 'Theme generation failed.' }
$package = "$PSScriptRoot\quixotic-night.vsix"
$extension = Get-Content -LiteralPath "$PSScriptRoot\vscode\package.json" -Raw | ConvertFrom-Json
$zip = [IO.Compression.ZipArchive]::new([IO.File]::Open($package, 'Create'), 'Create')
function Write-Entry([string]$Name, [string]$Text) {
    $writer = [IO.StreamWriter]::new($zip.CreateEntry($Name).Open(), [Text.UTF8Encoding]::new($false))
    try { $writer.Write($Text) } finally { $writer.Dispose() }
}
try {
    Write-Entry '[Content_Types].xml' @"
<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="json" ContentType="application/json" />
  <Default Extension="vsixmanifest" ContentType="text/xml" />
</Types>
"@
    Write-Entry 'extension.vsixmanifest' @"
<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011">
  <Metadata>
    <Identity Language="en-US" Id="$($extension.name)" Version="$($extension.version)" Publisher="$($extension.publisher)"/>
    <DisplayName>$($extension.displayName)</DisplayName>
    <Description xml:space="preserve">$($extension.description)</Description>
    <Tags>theme</Tags>
    <Categories>Themes</Categories>
    <Properties><Property Id="Microsoft.VisualStudio.Code.Engine" Value="$($extension.engines.vscode)"/></Properties>
  </Metadata>
  <Installation><InstallationTarget Id="Microsoft.VisualStudio.Code"/></Installation>
  <Dependencies/>
  <Assets><Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/></Assets>
</PackageManifest>
"@
    foreach ($file in 'package.json', 'themes/night.json') {
        Write-Entry "extension/$file" ([IO.File]::ReadAllText("$PSScriptRoot\vscode\$file"))
    }
} finally { $zip.Dispose() }
"Package: $package"
