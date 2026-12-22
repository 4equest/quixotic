#requires -Version 7.3
# Regenerates ../images from the program's own renderer. Needs ImageMagick 7.
$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
$target = $env:CARGO_TARGET_DIR ?? "$project\target"
cargo build --release --locked --manifest-path "$project\Cargo.toml"
if ($LASTEXITCODE) { throw 'The build failed.' }
$images = (New-Item -ItemType Directory -Force "$project\images").FullName
foreach ($lang in 'en', 'ja') {
    $suffix = $lang -eq 'ja' ? '.ja' : ''
    $work = (New-Item -ItemType Directory -Force "$target\images\$lang").FullName
    Start-Process "$target\release\quixotic-osd.exe" "--lang $lang --export `"$work`"" -Wait
    foreach ($name in 'volume', 'mute', 'brightness', 'contrast') {
        magick "$work\$name.pam" -strip -define png:exclude-chunks=date,time "$images\$name$suffix.png"
        if ($LASTEXITCODE) { throw "Could not convert $name." }
    }
    $levels = (Get-ChildItem "$work\level-*.pam" | Sort-Object Name).FullName
    $back = $levels[($levels.Count - 2)..1]
    magick -delay 7 -loop 0 $levels $back -background '#101414' -alpha remove -colors 128 `
        -layers Optimize -strip "$images\volume$suffix.gif"
    if ($LASTEXITCODE) { throw 'Could not create the GIF.' }
}
