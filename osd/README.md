# Quixotic OSD

[日本語](README.ja.md)

Shows the volume of the default output, and the brightness and contrast of external monitors, for a moment when they change.

![Volume rising and falling](images/volume.gif)

| Volume | Muted |
|---|---|
| ![Volume](images/volume.png) | ![Muted](images/mute.png) |

| Brightness | Contrast |
|---|---|
| ![Brightness](images/brightness.png) | ![Contrast](images/contrast.png) |

## Requirements

- Windows 11 x64
- [Twinkle Tray](https://twinkletray.com/) for brightness and contrast. Without it, only the volume is shown.

## Usage

Run `quixotic-osd.exe`. It has no window or tray icon. To start it at sign-in, put a shortcut in the `shell:startup` folder.

| Option | |
|---|---|
| `--audio-only` | Ignore Twinkle Tray |
| `--exit` | Stop the running instance |
| `--preview volume` | Show a sample. Also `mute`, `brightness`, `contrast` and `monitors` |
| `--lang ja`, `--lang en` | Override the language, which otherwise follows the Windows display language |

Monitor values are read from Twinkle Tray while its slider is dragged or while F7, F9 or F10 is held. Assign its hotkeys to those keys, or change them in `src/twinkle.rs`.

The Windows volume indicator is not hidden. While the OSD is running, the named event `Local\QuixoticOsdReady` is signaled, and the Windhawk mod [quixotic-osd-indicator](https://github.com/4equest/windhawk-mods/blob/quixotic-osd-indicator/mods/quixotic-osd-indicator.wh.cpp) uses it to hide the original.

Hiragino Kaku Gothic ProN and Inter are used if installed. Otherwise the text uses Yu Gothic UI or Segoe UI.

## Build

Rust 1.89 or later with the MSVC toolchain.

```powershell
cargo build --release
```

`tools/Images.ps1` regenerates the images above.

## License

MIT
