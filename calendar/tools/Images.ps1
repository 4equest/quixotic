#requires -Version 7.3
# Regenerates ../images from the panel's own renderer. The events are made up.
# Needs ImageMagick 7.
$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
$target = $env:CARGO_TARGET_DIR ?? "$project\panel\target"
cargo build --release --locked --manifest-path "$project\panel\Cargo.toml"
if ($LASTEXITCODE) { throw 'The build failed.' }
$images = (New-Item -ItemType Directory -Force "$project\images").FullName
foreach ($lang in 'en', 'ja') {
    $suffix = $lang -eq 'ja' ? '.ja' : ''
    $work = (New-Item -ItemType Directory -Force "$target\images\$lang").FullName
    Start-Process "$target\release\quixotic-agenda.exe" "--lang $lang --export `"$work`"" -Wait
    magick "$work\agenda.pam" -strip -define png:exclude-chunks=date,time "$images\agenda$suffix.png"
    if ($LASTEXITCODE) { throw 'Could not convert the panel.' }
    $days = (Get-ChildItem "$work\day-*.pam" | Sort-Object Name).FullName
    magick -delay 130 -loop 0 $days -background '#2c3232' -gravity south -extent 656x496+0-24 `
        -colors 128 -layers Optimize -strip "$images\days$suffix.gif"
    if ($LASTEXITCODE) { throw 'Could not create the GIF.' }
}
