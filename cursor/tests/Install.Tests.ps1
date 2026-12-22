#requires -Version 7.3
# Exercises Install.ps1 on a temporary registry key and a copy of the cursors.
# The pointers in use are never touched.
$ErrorActionPreference = 'Stop'
$id = [guid]::NewGuid().ToString('N')
$key = "Software\QuixoticCursorTest-$id"
$root = "$([IO.Path]::GetTempPath())QuixoticCursorTest-$id"
$real = 'HKCU:\Control Panel\Cursors'
function Get-Real { (Get-Item $real, "$real\Schemes" | ForEach-Object { $k = $_; $_.GetValueNames() | Sort-Object | ForEach-Object { "$_=$($k.GetValue($_, $null, 'DoNotExpandEnvironmentNames'))" } }) -join "`n" }
$untouched = Get-Real
$script:passed = 0
function Assert([bool]$Condition, [string]$Message) {
    if (!$Condition) { throw "FAILED: $Message" }
    $script:passed++
}
function Assert-Throws([scriptblock]$Block, [string]$Message) {
    $failed = $false
    try { $null = & $Block } catch { $failed = $true }
    Assert $failed $Message
}
function Get-Snapshot {
    $k = Get-Item "HKCU:\$key"
    $s = Get-Item "HKCU:\$key\Schemes" -ErrorAction Ignore
    (@($k, $s) | Where-Object { $_ } | ForEach-Object {
        $item = $_
        $item.GetValueNames() | Sort-Object | ForEach-Object {
            "$_|$($item.GetValueKind($_))|$($item.GetValue($_, $null, 'DoNotExpandEnvironmentNames'))"
        }
    }) -join "`n"
}
try {
    foreach ($copy in 'one', 'two', 'a,b') {
        $null = New-Item -ItemType Directory -Force -Path "$root\$copy\assets"
        Copy-Item "$PSScriptRoot\..\Install.ps1" "$root\$copy"
        Copy-Item "$PSScriptRoot\..\assets\*.cur" "$root\$copy\assets"
    }
    $backup = "$root\saved\backup.json"
    function Run([string]$Copy, [string]$Action) { & "$root\$Copy\Install.ps1" -Action $Action -Key $key -Backup $backup }

    # A mixture of absent, empty, REG_SZ and REG_EXPAND_SZ values.
    $null = New-Item "HKCU:\$key"
    Set-Item "HKCU:\$key" 'Windows Black'
    $null = New-ItemProperty "HKCU:\$key" 'Scheme Source' -Value 2 -PropertyType DWord
    $null = New-ItemProperty "HKCU:\$key" Arrow -Value '%SystemRoot%\cursors\arrow_r.cur' -PropertyType ExpandString
    $null = New-ItemProperty "HKCU:\$key" Help -Value 'C:\Windows\cursors\help_r.cur' -PropertyType String
    $null = New-ItemProperty "HKCU:\$key" IBeam -Value '' -PropertyType ExpandString
    $null = New-ItemProperty "HKCU:\$key" CursorBaseSize -Value 48 -PropertyType DWord
    $original = Get-Snapshot

    & "$root\one\Install.ps1" -Action Install -Key $key -Backup $backup -WhatIf
    Assert ((Get-Snapshot) -eq $original -and !(Test-Path $backup)) 'WhatIf changes nothing'

    $null = Run one Install
    $status = Run one Status
    Assert ($status.Selected -and $status.Current -and $status.Backup) 'install selects the scheme'
    $list = (Get-Item "HKCU:\$key\Schemes").GetValue('Quixotic').Split(',')
    Assert ($list.Count -eq 17 -and !($list | Where-Object { !(Test-Path -LiteralPath $_) })) 'all 17 files exist'
    Assert ($list[5].EndsWith('\text.cur') -and $list[14].EndsWith('\hand.cur')) 'roles keep the Windows order'
    Assert ((Get-ItemProperty "HKCU:\$key").CursorBaseSize -eq 48) 'other values are kept'

    $first = (Get-FileHash $backup).Hash
    $null = Run one Install
    $null = Run two Install
    Assert ((Run two Status).Current -and !(Run one Status).Current) 'install from another folder moves the paths'
    Assert ((Get-FileHash $backup).Hash -eq $first) 'reinstalling keeps the original backup'
    $null = Run one Restore
    Assert ((Get-Snapshot) -eq $original -and !(Test-Path $backup)) 'restore is exact'
    $null = Run one Restore
    Assert ((Get-Snapshot) -eq $original) 'restoring twice is harmless'

    $null = Run one Install
    $installed = Get-Snapshot
    Set-ItemProperty "HKCU:\$key" Hand 'C:\mine.cur'
    $custom = Get-Snapshot
    Assert-Throws { Run one Restore } 'customized pointers block restore'
    Assert-Throws { Run one Install } 'customized pointers block install'
    Assert ((Get-Snapshot) -eq $custom) 'customized pointers are kept'
    $null = New-ItemProperty "HKCU:\$key" Hand -Value $list[14] -PropertyType ExpandString -Force
    Assert ((Get-Snapshot) -eq $installed) 'the test returned to the installed state'

    Move-Item $backup "$backup.away"
    Assert-Throws { Run one Restore } 'a missing backup blocks restore'
    Set-Content $backup '{"Arrow":{"kind":"Binary","value":"x"}}'
    Assert-Throws { Run one Restore } 'an invalid backup blocks restore'
    Assert ((Get-Snapshot) -eq $installed) 'a failed restore changes nothing'
    Move-Item "$backup.away" $backup -Force

    Set-Item "HKCU:\$key" 'Other'
    Set-ItemProperty "HKCU:\$key" Arrow 'C:\other.cur'
    $null = Run one Restore
    $now = Get-Item "HKCU:\$key"
    Assert ($now.GetValue('') -eq 'Other' -and $now.GetValue('Arrow') -eq 'C:\other.cur') 'another selected scheme is kept'
    Assert ('Quixotic' -notin (Get-Item "HKCU:\$key\Schemes").GetValueNames()) 'our entry is removed from the list'

    Set-ItemProperty "HKCU:\$key\Schemes" Quixotic 'C:\a.cur,C:\b.cur'
    $foreign = Get-Snapshot
    Assert-Throws { Run one Install } 'a foreign scheme with the same name is kept'
    Assert ((Get-Snapshot) -eq $foreign) 'the foreign scheme is unchanged'
    Remove-ItemProperty "HKCU:\$key\Schemes" Quixotic
    Assert-Throws { Run 'a,b' Install } 'a comma in the path is rejected'
    Remove-Item "$root\two\assets\pin.cur"
    Assert-Throws { Run two Install } 'a missing file is rejected'

    Assert ((Get-Real) -eq $untouched) 'the real pointer settings are unchanged'
    "$script:passed checks passed"
} finally {
    Remove-Item "HKCU:\$key" -Recurse -ErrorAction Ignore
    Remove-Item -LiteralPath $root -Recurse -ErrorAction Ignore
}
