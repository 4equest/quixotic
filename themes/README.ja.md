# Quixotic Night

[English](README.md)

VS Code、Windows Terminal、Discord（Vencord）、Microsoft Edge 用の、チャコールとローズの配色テーマです。

![VS Code](images/vscode.png)

Edge の新しいタブには日付と時刻を表示します。権限は不要で、外部との通信もありません。

![新しいタブ](images/edge-newtab.png)

## インストール

### VS Code、Windows Terminal、Vencord

Node.js 22 と PowerShell 7.3 以降が必要です。

```powershell
npm ci
.\Build.ps1
.\Manage.ps1 Apply
```

`Apply` は VS Code の拡張機能をインストールし、各アプリの配色の設定だけを変更します。コメントやほかの設定は残ります。アプリを選ぶときは `-App VSCode,Terminal` のように指定します。

```powershell
.\Manage.ps1 Status
.\Manage.ps1 Restore
```

`Restore` は `%LOCALAPPDATA%\Quixotic\themes` に保存した設定に戻します。途中で自分で変えた配色はそのまま残します。後から対象のアプリを変えるときは、先に復元してください。`vencord.css` を編集したときは `Manage.ps1 RefreshCSS` を実行します。

手動で入れる場合は、VS Code では `quixotic-night.vsix` を使い、Terminal では設定の `schemes` に `terminal/Quixotic-Night.json` の内容を追加し、Vencord では QuickCSS に `vencord.css` を貼り付けます。

### Edge

`edge://extensions` で開発者モードを有効にし、「展開して読み込み」でブラウザーの配色 `edge-theme` と新しいタブ `edge-newtab` を追加します。

## 配色を変える

`palette.json` を編集して `Build.ps1` を実行します。すでに適用している場合は、`Manage.ps1 Restore` の後に `Apply` をやり直してください。そのほかの色は `build.mjs` と `discord.mjs` にあります。テストは `npm test`、上の画像の作り直しは `tools/Capture.ps1` です。

## ライセンス

MIT
