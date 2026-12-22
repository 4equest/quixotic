# Quixotic Cursors

[日本語](README.ja.md)

A dark pointer scheme for Windows with pink accents. It covers all 17 pointer roles, in ten sizes from 32 to 128 pixels.

![The 17 pointers](images/scheme.png)

There are also open and closed hands for dragging, and versions of four pointers with a badge for the Japanese input mode. Windows has no role for these, so they are for programs that load `.cur` files themselves.

![Pointers with input mode badges](images/ime.png)

![Pointers, one at a time](images/cursors.gif)

## Install

Requires Windows 11 and PowerShell 7.3 or later. Put this folder where you want to keep it, then run:

```powershell
.\Install.ps1
```

This adds a scheme named Quixotic for the current user and selects it. The previous pointers are saved in `%LOCALAPPDATA%\Quixotic\cursor-backup.json`.

```powershell
.\Install.ps1 Status
.\Install.ps1 Restore
```

`Restore` puts the previous pointers back and removes the scheme. If you move this folder, run `Install.ps1` again from the new place.

## Build

The finished cursors are in `assets`. Drawing them again takes Rust 1.89 or later with the MSVC toolchain, and the C# compiler that comes with Windows.

```powershell
.\Build.ps1 -Check     # compare with assets
.\Build.ps1 -Update    # replace assets
.\Build.ps1 -Images    # redraw the images above, requires ImageMagick 7
```

The shapes are in `tools/make_cursors.rs` and the badges in `tools/make_ime_cursors.cs`. `cargo test` checks the files, and `tests/Install.Tests.ps1` checks the installer on a temporary registry key. [`tools/metric`](tools/metric/README.md) measures the pointer size on each display.

## License

MIT
