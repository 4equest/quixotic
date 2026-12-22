#requires -Version 7.3
# Applies the theme to VS Code, Windows Terminal and Vencord, or restores the
# settings saved before. Run Build.ps1 and npm ci first.
[CmdletBinding()]
param(
    [ValidateSet('Status','Backup','Apply','Restore','RefreshCSS')][string]$Action='Status',
    # The default is every app whose settings file exists.
    [ValidateSet('VSCode','Terminal','Vencord')][string[]]$App,
    [string]$Backup="$env:LOCALAPPDATA\Quixotic\themes"
)
$ErrorActionPreference='Stop'
$owner=Join-Path $Backup 'extension.json'
$settings=[ordered]@{
    VSCode=Join-Path $env:APPDATA 'Code\User\settings.json'
    Terminal=Join-Path $env:LOCALAPPDATA 'Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json'
    Vencord=Join-Path $env:APPDATA 'Vencord\settings\quickCss.css'
}
$keys=@{VSCode='code';Terminal='terminal';Vencord='css'}
$choice=if($App){'explicit'}else{'default'}
if(!$App){$App=@($settings.Keys | Where-Object { Test-Path -LiteralPath $settings[$_] -PathType Leaf })}
$selected=($settings.Keys | Where-Object { $_ -in $App } | ForEach-Object { $keys[$_] }) -join ','
$extensions=if($env:VSCODE_EXTENSIONS){$env:VSCODE_EXTENSIONS}else{Join-Path $HOME '.vscode\extensions'}
$id='4equest.quixotic-night'
$package=Join-Path $PSScriptRoot 'quixotic-night.vsix'
$null=New-Item -ItemType Directory -Force -Path $Backup

function Invoke-ThemeSettings([string]$operation) {
    $result=& node (Join-Path $PSScriptRoot 'settings.mjs') $operation $Backup $settings.VSCode $settings.Terminal $settings.Vencord $selected $choice
    if($LASTEXITCODE){throw "Theme settings $operation failed."}
    return ($result | ConvertFrom-Json)
}
function Get-NightExtension {
    $index=Join-Path $extensions 'extensions.json'
    if(!(Test-Path -LiteralPath $index)){return}
    $list=Get-Content -LiteralPath $index -Raw | ConvertFrom-Json
    $list | Where-Object { $_.identifier.id -eq $id } | Select-Object -First 1
}
function Get-InstalledFingerprint($extension) {
    if(!$extension -or $extension.relativeLocation -ne "$id-1.0.0"){return 'different'}
    $folder=Join-Path $extensions "$id-1.0.0"
    if(!(Test-Path -LiteralPath $folder)){return 'missing'}
    $files=@(Get-ChildItem -LiteralPath $folder -File -Recurse | Sort-Object FullName)
    if($files.Count -lt 2){return 'modified'}
    return (($files | ForEach-Object { (Get-FileHash -LiteralPath $_.FullName).Hash }) -join '.')
}
function Invoke-CodePackage([string]$operation,[string]$target) {
    $code=(Get-Command 'code.cmd' -CommandType Application).Source
    & $code $operation $target | Out-Host
    if($LASTEXITCODE){throw "VS Code $operation failed."}
}
function Remove-OwnedThemeExtension {
    if(!(Test-Path -LiteralPath $owner)){return}
    $old=Get-Content -LiteralPath $owner -Raw | ConvertFrom-Json
    $installed=Get-NightExtension
    if($installed){
        if(($installed.metadata.installedTimestamp -ne $old.installedTimestamp) -or
           ((Get-InstalledFingerprint $installed) -ne $old.fingerprint)){
            Write-Warning 'The theme extension changed after installation and has been kept.'
        } else {
            Invoke-CodePackage '--uninstall-extension' $id
        }
    }
    Remove-Item -LiteralPath $owner
}
switch ($Action) {
    'RefreshCSS' { $result=Invoke-ThemeSettings RefreshCSS }
    'Backup' {
        $result=Invoke-ThemeSettings Backup
    }
    'Status' {
        $result=Invoke-ThemeSettings Status
    }
    'Apply' {
        if(!$selected){throw 'No supported settings file was found.'}
        if('VSCode' -in $App -and !(Test-Path -LiteralPath $package)){throw 'Run Build.ps1 first.'}
        $stage=Invoke-ThemeSettings Backup
        $new=$false
        # An earlier Apply may not have included VS Code.
        if('VSCode' -in $App -and $stage.PSObject.Properties['code'] -and !(Get-NightExtension)){
            Invoke-CodePackage '--install-extension' $package
            $installed=Get-NightExtension
            $fingerprint=Get-InstalledFingerprint $installed
            if($fingerprint -notmatch '^[0-9A-F]{64}(\.[0-9A-F]{64})+$'){throw 'VS Code did not register a complete theme.'}
            [ordered]@{installedTimestamp=$installed.metadata.installedTimestamp; fingerprint=$fingerprint} |
                ConvertTo-Json | Set-Content -LiteralPath $owner -Encoding utf8NoBOM
            $new=$true
        }
        try {
            $result=Invoke-ThemeSettings Apply
        } catch {
            if($stage.phase -ne 'applied') { $null=Invoke-ThemeSettings Restore }
            if($new){Remove-OwnedThemeExtension}
            throw
        }
    }
    'Restore' {
        $result=Invoke-ThemeSettings Restore
        Remove-OwnedThemeExtension
    }
}
[pscustomobject]@{ThemeState=$result.phase; Extension=[bool](Get-NightExtension); VSCode=$result.code; Terminal=$result.terminal; Vencord=$result.css}


