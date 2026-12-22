# Quixotic アイコン

[English](README.md)

11種類のフォルダーアイコンと、Windows 標準のフォルダーを同じ配色に変えるツールです。

![11種類のアイコン](images/icons.ja.png)

小さいサイズには専用の簡単な図柄を使い、16 ピクセルでも見分けられるようにしています。

![96～16 ピクセルでの見え方](images/sizes.png)

## 必要なもの

- Windows 11 x64
- PowerShell 7.3 以降
- Rust 1.89 以降（MSVC）と Windows SDK
- ImageMagick 7

## ビルド

```powershell
.\Build.ps1
```

`target\icons\assets` に `.ico` ファイルができます。それぞれ 16～256 ピクセルの17サイズ入りです。使うときは、フォルダーのプロパティから「カスタマイズ」→「アイコンの変更」で選びます。

| ファイル | 用途 |
|---|---|
| `documents.ico` | 書類 |
| `development.ico` | 開発 |
| `downloads.ico` | ダウンロード |
| `archive.ico` | 保管 |
| `pictures.ico` | 写真 |
| `music.ico` | 音楽 |
| `videos.ico` | 動画 |
| `desktop.ico` | デスクトップ |
| `links.ico` | リンク |
| `favorites.ico` | お気に入り |
| `games.ico` | ゲーム |

原画は `svg` にあり、24～36 ピクセルは `svg\medium`、16 と 20 ピクセルは `svg\small` を使います。`Build.ps1 Check` は作成済みのファイルを検査し、`Build.ps1 Images` は上の画像を作り直します。

## 標準のフォルダー

`Build.ps1` は `target\icons\theme` も作ります。お使いの PC の Windows からフォルダーのアイコンを読み取り、色を変えて、コードを含まない2つの DLL に入れたものです。Windows のファイルは変更しません。この DLL には Microsoft の画像が含まれるため、ここには収録していません。再配布もしないでください。

使うには、Windhawk の mod [quixotic-folder-icons](https://github.com/4equest/windhawk-mods/blob/quixotic-folder-icons/mods/quixotic-folder-icons.wh.cpp) の設定で `target\icons` を指定します。既知のフォルダーと、縮小表示の外枠にも対応します。標準のフォルダーだけでよければ、[Resource Redirect](https://windhawk.net/mods/icon-resource-redirect) をインストールし、`target\icons\theme` をテーマのパスに追加する方法もあります。Windows の更新でフォルダーのアイコンが変わったときは、ビルドし直してください。

## ライセンス

SVG ファイルとツールは MIT
