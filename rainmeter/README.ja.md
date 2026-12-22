# Quixotic for Rainmeter

[English](README.md)

2つのスキンと、そのためのプラグインです。

**Activity** は、ファイル転送の進み具合をリングで表示します。2件同時に転送しているときは内側にもリングが出ます。転送がないときは再生中の曲や動画を表示します。

![2件の転送中](images/activity.ja.gif)

**Drives** は、ドライブの使用率を表示します。白い印は Rainmeter を起動したときの位置で、そこからの増減がわかります。行をクリックするとドライブを開きます。

![ドライブの使用率](images/drives.png)

## 必要なもの

- Windows 11 x64
- [Rainmeter](https://www.rainmeter.net/) 4.5 以降（64ビット版）

## インストール

1. プラグインをビルドし、`QuixoticDesktop.dll` を `%APPDATA%\Rainmeter\Plugins` にコピーします。
2. `Skins\Quixotic` を Rainmeter のスキンフォルダー（通常は `ドキュメント\Rainmeter\Skins`）にコピーします。
3. Rainmeter を更新し、`Quixotic\Activity` と `Quixotic\Drives` を読み込みます。

## 設定

各スキンの `[Variables]` を編集します。

| 変数 | |
|---|---|
| `S` | 倍率。`1.5` で 150% |
| `Font` | Activity のフォント |
| `Drive1`～`Drive4` | ドライブ文字。存在しないドライブの行は表示しません |

Windows の表示言語が日本語なら日本語、それ以外では英語で表示します。

## 転送の進み具合を送る

Activity が自分でコピーを検出することはありません。エクスプローラーの進み具合は、Windhawk の mod [quixotic-file-operation-styler](https://github.com/4equest/windhawk-mods/blob/quixotic-file-operation-styler/mods/quixotic-file-operation-styler.wh.cpp) が送ります。

ほかのプログラムから送ることもできます。進み具合を知っているプログラムが、1024 バイトの共有メモリ `Local\QuixoticProgress-v1` に、末尾を 0 にした UTF-8 の JSON を書き込みます。書き込む間はミューテックス `Local\QuixoticProgress-v1-Writers` を保持します。

```json
{
  "active": true, "updated": 1767225600, "state": "running",
  "percent": 64, "count": 2, "remainingSec": 54, "speedBps": 90000000,
  "second": { "percent": 54, "state": "paused" }
}
```

`updated` は秒単位の Unix 時刻で、3秒より古いデータは無視します。`state` は `running`、`paused`、`error` のいずれかです。`second` は省略できます。

## ビルド

Rust 1.89 以降（MSVC）が必要です。

```powershell
cargo build --release
```

上の画像は `tools/Capture.ps1` で、別に用意した Rainmeter のコピーを使って作り直せます。

## ライセンス

MIT。同梱の Lato フォントは [SIL Open Font License](Skins/Quixotic/@Resources/Fonts/Lato-OFL.txt) です。
