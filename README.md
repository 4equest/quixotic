# Quixotic

[日本語](README.ja.md)

Programs and themes for a dark charcoal and rose desktop on Windows 11.

![Events and holidays in the calendar](calendar/images/agenda.png)

| Folder | |
|---|---|
| [osd](osd) | Volume, brightness and contrast display |
| [calendar](calendar) | Japanese holidays and Google Calendar events for the Windows calendar |
| [rainmeter](rainmeter) | Rainmeter plugin and skins for drives, file transfers and media |
| [cursor](cursor) | Mouse pointers |
| [icons](icons) | Folder icons |
| [themes](themes) | Colors for VS Code, Windows Terminal, Discord and Microsoft Edge |

Each folder can be used on its own. See its README for images, requirements and setup.

![Mouse pointers](cursor/images/scheme.png)

## Build

Windows 11 x64, PowerShell 7.3, Rust 1.89 with the MSVC toolchain, the Windows SDK, Node.js 22 and ImageMagick 7. Run `npm ci` in `themes` once.

```powershell
.\Build.ps1
.\Build.ps1 -Component OSD,Cursor -Test
```

Most results are in `out`. Nothing is installed.

## License

[MIT](LICENSE). The holiday data in `calendar` and the font in `rainmeter` have their own licenses, described in those folders.
