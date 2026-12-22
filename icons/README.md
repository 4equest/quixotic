# Quixotic Icons

[日本語](README.ja.md)

Eleven folder icons, and a tool that recolors the standard Windows folders to match.

![The eleven icons](images/icons.png)

Small sizes use simpler drawings of their own, so the symbols stay readable down to 16 pixels.

![Icons from 96 to 16 pixels](images/sizes.png)

## Requirements

- Windows 11 x64
- PowerShell 7.3 or later
- Rust 1.89 or later with the MSVC toolchain, and the Windows SDK
- ImageMagick 7

## Build

```powershell
.\Build.ps1
```

The `.ico` files are written to `target\icons\assets`, each with 17 sizes from 16 to 256 pixels. To use one, open the properties of a folder, then Customize > Change Icon.

The artwork is in `svg`, with `svg\medium` for 24 to 36 pixels and `svg\small` for 16 and 20. `Build.ps1 Check` verifies an earlier build and `Build.ps1 Images` redraws the images above.

## Standard folders

`Build.ps1` also creates `target\icons\theme`. It reads the folder icons from the Windows on your PC, recolors them and puts them in two DLLs that contain no code. Windows files are not modified. The DLLs contain Microsoft artwork, so they are not included here and should not be redistributed.

To use them, set `target\icons` as the folder of the Windhawk mod [quixotic-folder-icons](https://github.com/4equest/windhawk-mods/blob/quixotic-folder-icons/mods/quixotic-folder-icons.wh.cpp). It also covers the known folders and the folder around thumbnails. For the standard folders only, you can instead install [Resource Redirect](https://windhawk.net/mods/icon-resource-redirect) and add `target\icons\theme` as a theme path. Build again after a Windows update that changes the folder icons.

## License

MIT, for the SVG files and the tools
