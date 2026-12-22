# Quixotic Night

[日本語](README.ja.md)

A charcoal and rose color theme for VS Code, Windows Terminal, Discord (Vencord) and Microsoft Edge.

![VS Code](images/vscode.png)

The Edge new tab page shows the time and date. It needs no permissions and sends nothing over the network.

![The new tab page](images/edge-newtab.png)

## Install

### VS Code, Windows Terminal and Vencord

Requires Node.js 22 and PowerShell 7.3 or later.

```powershell
npm ci
.\Build.ps1
.\Manage.ps1 Apply
```

`Apply` installs the VS Code extension and changes only the color settings of each app. Comments and other settings are kept. To choose the apps, add for example `-App VSCode,Terminal`.

```powershell
.\Manage.ps1 Status
.\Manage.ps1 Restore
```

`Restore` puts back the settings saved in `%LOCALAPPDATA%\Quixotic\themes`. Colors that you changed yourself in the meantime are left alone. To choose other apps later, restore first. After editing `vencord.css`, run `Manage.ps1 RefreshCSS`.

To install by hand, use `quixotic-night.vsix` for VS Code, add `terminal/Quixotic-Night.json` to `schemes` in the Terminal settings, or paste `vencord.css` into the Vencord QuickCSS editor.

### Edge

Open `edge://extensions`, turn on Developer mode, and use Load unpacked to add `edge-theme` for the browser colors and `edge-newtab` for the new tab page.

## Changing the colors

Edit `palette.json` and run `Build.ps1`. If the theme is already applied, run `Manage.ps1 Restore` and then `Apply` again. The remaining colors are in `build.mjs` and `discord.mjs`. `npm test` runs the tests, and `tools/Capture.ps1` regenerates the images above.

## License

MIT
