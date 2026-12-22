#requires -Version 7.3
# Registers the cursors in this folder as a Windows pointer scheme for the
# current user, or puts back the pointers that were selected before.
[CmdletBinding(SupportsShouldProcess)]
param(
    [ValidateSet('Install', 'Restore', 'Status')][string]$Action = 'Install',
    [string]$Backup = "$env:LOCALAPPDATA\Quixotic\cursor-backup.json",
    # Subkey of HKEY_CURRENT_USER. The tests point this at a temporary key.
    [string]$Key = 'Control Panel\Cursors'
)
$ErrorActionPreference = 'Stop'
$name = 'Quixotic'
$live = $Key -eq 'Control Panel\Cursors'
$japanese = (Get-UICulture).TwoLetterISOLanguageName -eq 'ja'
function Get-Text([string]$Ja, [string]$En) { if ($japanese) { $Ja } else { $En } }

# Windows reads a scheme as 17 comma-separated paths in this order.
$files = [ordered]@{
    Arrow = 'arrow'; Help = 'help'; AppStarting = 'appstarting'; Wait = 'wait'; Crosshair = 'crosshair'
    IBeam = 'text'; NWPen = 'pen'; No = 'no'; SizeNS = 'sizens'; SizeWE = 'sizewe'; SizeNWSE = 'sizenwse'
    SizeNESW = 'sizenesw'; SizeAll = 'move'; UpArrow = 'up'; Hand = 'hand'; Pin = 'pin'; Person = 'person'
}
$roles = @($files.Keys)
$slots = @('', 'Scheme Source') + $roles
$paths = @($files.Values | ForEach-Object { "$PSScriptRoot\assets\$_.cur" })
$scheme = $paths -join ','

function Read-Slot($Registry, [string]$Slot) {
    if ($null -eq $Registry -or $Slot -notin $Registry.GetValueNames()) { return $null }
    @{ value = $Registry.GetValue($Slot, $null, 'DoNotExpandEnvironmentNames'); kind = [string]$Registry.GetValueKind($Slot) }
}
function Write-Slot($Registry, [string]$Slot, $Item) {
    if ($null -eq $Item) { $Registry.DeleteValue($Slot, $false) }
    else { $Registry.SetValue($Slot, $Item.value, [Microsoft.Win32.RegistryValueKind]$Item.kind) }
}
function Test-Slot($Item, [string]$Slot) {
    if ($null -eq $Item) { return $true }
    if ($Slot -eq 'Scheme Source') { return $Item.kind -eq 'DWord' -and ($Item.value -is [int] -or $Item.value -is [long]) }
    $Item.kind -in 'String', 'ExpandString' -and $Item.value -is [string]
}
# The folder may have been moved, so recognize the scheme by its file names.
function Test-OwnScheme($Item) {
    if ($null -eq $Item) { return $false }
    $parts = ([string]$Item.value).Split(',')
    if ($parts.Count -ne $roles.Count) { return $false }
    for ($i = 0; $i -lt $roles.Count; $i++) {
        if (!$parts[$i].EndsWith("\assets\$($files[$i]).cur", 'OrdinalIgnoreCase')) { return $false }
    }
    $true
}
function Update-Pointers {
    if (!$live) { return }
    if (!('Quixotic.Pointers' -as [type])) {
        Add-Type -Namespace Quixotic -Name Pointers -MemberDefinition '[System.Runtime.InteropServices.DllImport("user32.dll", SetLastError=true)] public static extern bool SystemParametersInfoW(uint action, uint param, System.IntPtr value, uint flags);'
    }
    $setCursors = 0x0057
    if (![Quixotic.Pointers]::SystemParametersInfoW($setCursors, 0, [IntPtr]::Zero, 0)) {
        throw [ComponentModel.Win32Exception]::new([Runtime.InteropServices.Marshal]::GetLastWin32Error())
    }
}

$write = $Action -ne 'Status' -and !$WhatIfPreference
$cursors = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($Key, $write)
if (!$cursors) { throw "HKCU\$Key was not found." }
$schemes = $cursors.OpenSubKey('Schemes', $write)
try {
    $registered = Read-Slot $schemes $name
    $before = @{}
    foreach ($slot in $slots) { $before[$slot] = Read-Slot $cursors $slot }
    $named = $before[''].value -eq $name -and $before['Scheme Source'].value -eq 1
    $active = ($roles | ForEach-Object { [string]$before[$_].value }) -join ','
    $selected = $named -and (Test-OwnScheme $registered) -and $active -eq $registered.value
    $saved = Test-Path -LiteralPath $Backup -PathType Leaf

    if ($Action -eq 'Status') {
        return [pscustomobject]@{
            Scheme = $before[''].value; Selected = $selected; Registered = $null -ne $registered
            Current = $registered.value -eq $scheme; Backup = $saved
        }
    }
    if ($registered -and !(Test-OwnScheme $registered)) {
        throw (Get-Text "Quixotic という名前の別のデザインが登録されています。変更しませんでした。" 'A different scheme named Quixotic is registered. Nothing was changed.')
    }
    if ($named -and !$selected) {
        throw (Get-Text 'Quixotic の一部のポインターが個別に変更されています。Windows の設定で別のデザインを選んでから、もう一度実行してください。' 'Some Quixotic pointers were customized. Select another scheme in Windows, then try again.')
    }
    if ($selected -and !$saved) {
        throw (Get-Text "元のポインターの控えがありません: $Backup" "The backup of the original pointers is missing: $Backup")
    }

    $target = @{}
    if ($Action -eq 'Install') {
        if ($scheme.Split(',').Count -ne $roles.Count -or $scheme.Contains('%')) {
            throw (Get-Text 'コンマまたは % を含まないフォルダーに置いてください。' 'Move this folder to a path without commas or percent signs.')
        }
        foreach ($file in $paths) {
            if (!(Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing: $file" }
        }
        foreach ($slot in $slots) {
            if (!(Test-Slot $before[$slot] $slot)) { throw "Unsupported registry value: $slot" }
        }
        for ($i = 0; $i -lt $roles.Count; $i++) { $target[$roles[$i]] = @{ value = $paths[$i]; kind = 'ExpandString' } }
        $target[''] = @{ value = $name; kind = 'String' }
        $target['Scheme Source'] = @{ value = 1; kind = 'DWord' }
        $newScheme = @{ value = $scheme; kind = 'ExpandString' }
    } else {
        $newScheme = $null
        if ($selected) {
            $data = Get-Content -LiteralPath $Backup -Raw | ConvertFrom-Json -AsHashtable
            foreach ($slot in $slots) {
                if ($data -isnot [Collections.IDictionary] -or !$data.Contains($slot) -or !(Test-Slot $data[$slot] $slot)) {
                    throw (Get-Text "控えの内容が正しくありません: $Backup" "The backup is not valid: $Backup")
                }
                $target[$slot] = $data[$slot]
            }
        } elseif (!$registered) {
            return (Get-Text 'Quixotic は登録されていません。' 'Quixotic is not installed.')
        }
        # Another scheme is selected: keep it and only remove ours from the list.
    }
    if (!$PSCmdlet.ShouldProcess("HKCU\$Key", $Action)) { return }

    if ($Action -eq 'Install' -and !$selected) {
        $folder = Split-Path -Parent ([IO.Path]::GetFullPath($Backup, $PWD.ProviderPath))
        $null = New-Item -ItemType Directory -Force -Path $folder
        $partial = "$Backup.$([guid]::NewGuid().ToString('N'))"
        $before | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $partial -Encoding utf8NoBOM
        Move-Item -LiteralPath $partial -Destination $Backup -Force
    }
    try {
        if (!$schemes) { $schemes = $cursors.CreateSubKey('Schemes') }
        Write-Slot $schemes $name $newScheme
        foreach ($slot in $target.Keys) { Write-Slot $cursors $slot $target[$slot] }
        if ($target.Count) { Update-Pointers }
    } catch {
        foreach ($slot in $target.Keys) { Write-Slot $cursors $slot $before[$slot] }
        if ($schemes) { Write-Slot $schemes $name $registered }
        if ($target.Count) { Update-Pointers }
        throw
    }
    if ($Action -eq 'Restore' -and $saved) { Remove-Item -LiteralPath $Backup }
    if ($Action -eq 'Install') { Get-Text 'ポインターを Quixotic に変更しました。' 'The Quixotic pointers are now in use.' }
    else { Get-Text 'Quixotic の登録を外しました。' 'Quixotic was removed.' }
} finally {
    if ($schemes) { $schemes.Dispose() }
    $cursors.Dispose()
}
