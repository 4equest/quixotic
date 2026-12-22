# Quixotic

[English](README.md)

Windows 11 のデスクトップを、暗いチャコールとローズの配色でそろえるためのプログラムとテーマです。

![カレンダーに表示した予定と祝日](calendar/images/agenda.ja.png)

| フォルダー | 内容 |
|---|---|
| [osd](osd/README.ja.md) | 音量、明るさ、コントラストの表示 |
| [calendar](calendar/README.ja.md) | Windows のカレンダーに、日本の祝日と Google カレンダーの予定を表示 |
| [rainmeter](rainmeter/README.ja.md) | ドライブ、ファイル転送、再生中のメディアを表示する Rainmeter のプラグインとスキン |
| [cursor](cursor/README.ja.md) | マウスポインター |
| [icons](icons/README.ja.md) | フォルダーアイコン |
| [themes](themes/README.ja.md) | VS Code、Windows Terminal、Discord、Microsoft Edge の配色 |

各フォルダーは単独で使えます。画像、必要な環境、導入方法は、それぞれの README にあります。

![マウスポインター](cursor/images/scheme.ja.png)

## ビルド

Windows 11 x64、PowerShell 7.3、Rust 1.89（MSVC）、Windows SDK、Node.js 22、ImageMagick 7 が必要です。最初に一度、`themes` で `npm ci` を実行してください。

```powershell
.\Build.ps1
.\Build.ps1 -Component OSD,Cursor -Test
```

結果は、ほとんどが `out` に入ります。インストールは行いません。

## ライセンス

[MIT](LICENSE)。`calendar` の祝日データと `rainmeter` のフォントには、それぞれ別のライセンスがあります。詳しくは各フォルダーを参照してください。
