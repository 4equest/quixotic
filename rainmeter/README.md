# Quixotic for Rainmeter

[日本語](README.ja.md)

Two skins and the plugin behind them.

**Activity** shows file transfers as rings, with a second ring when two are running. With no transfer, it shows the song or video that is playing.

![Two transfers in progress](images/activity.gif)

**Drives** shows how full each drive is. The white mark is the level when Rainmeter started, so you can see what has changed since. Click a row to open the drive.

![Drive usage](images/drives.png)

## Requirements

- Windows 11 x64
- [Rainmeter](https://www.rainmeter.net/) 4.5 or later, 64-bit

## Install

1. Build the plugin and copy `QuixoticDesktop.dll` to `%APPDATA%\Rainmeter\Plugins`.
2. Copy `Skins\Quixotic` to your Rainmeter skins folder, usually `Documents\Rainmeter\Skins`.
3. Refresh Rainmeter and load `Quixotic\Activity` and `Quixotic\Drives`.

## Settings

Edit the `[Variables]` section of each skin.

| Variable | |
|---|---|
| `S` | Scale. `1.5` is 150% |
| `Font` | Font of Activity |
| `Drive1` to `Drive4` | Drive letters. Rows of missing drives are hidden |

Text is Japanese when the Windows display language is Japanese, and English otherwise.

## Sending transfer progress

Activity does not detect copies by itself. The Windhawk mod [quixotic-file-operation-styler](https://github.com/4equest/windhawk-mods/blob/quixotic-file-operation-styler/mods/quixotic-file-operation-styler.wh.cpp) sends the progress of Explorer.

Other programs can do the same. A program that knows the progress writes UTF-8 JSON, ending with a zero byte, to the 1024-byte shared memory `Local\QuixoticProgress-v1`. It holds the mutex `Local\QuixoticProgress-v1-Writers` while writing.

```json
{
  "active": true, "updated": 1767225600, "state": "running",
  "percent": 64, "count": 2, "remainingSec": 54, "speedBps": 90000000,
  "second": { "percent": 54, "state": "paused" }
}
```

`updated` is the Unix time in seconds, and data older than three seconds is ignored. `state` is `running`, `paused` or `error`. `second` is optional.

## Build

Rust 1.89 or later with the MSVC toolchain.

```powershell
cargo build --release
```

`tools/Capture.ps1` regenerates the images above with a separate copy of Rainmeter.

## License

MIT. The Lato font is included under the [SIL Open Font License](Skins/Quixotic/@Resources/Fonts/Lato-OFL.txt).
