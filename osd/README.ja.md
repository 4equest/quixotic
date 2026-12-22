# Quixotic OSD

[English](README.md)

既定の出力先の音量と、外部モニターの明るさ・コントラストを、変わったときに少しの間だけ表示します。

![音量が変わる様子](images/volume.ja.gif)

| 音量 | ミュート |
|---|---|
| ![音量](images/volume.ja.png) | ![ミュート](images/mute.ja.png) |

| 明るさ | コントラスト |
|---|---|
| ![明るさ](images/brightness.ja.png) | ![コントラスト](images/contrast.ja.png) |

## 必要なもの

- Windows 11 x64
- 明るさとコントラストの表示には [Twinkle Tray](https://twinkletray.com/)。なければ音量だけを表示します。

## 使い方

`quixotic-osd.exe` を実行します。ウィンドウやトレイアイコンはありません。サインイン時に起動するには、`shell:startup` フォルダーにショートカットを置きます。

| オプション | |
|---|---|
| `--audio-only` | Twinkle Tray を使わない |
| `--exit` | 動作中の OSD を終了する |
| `--preview volume` | 見本を表示する。`mute`、`brightness`、`contrast`、`monitors` も指定可能 |
| `--lang ja`、`--lang en` | 言語を指定する。省略時は Windows の表示言語に従う |

モニターの値は、Twinkle Tray のスライダーをドラッグしている間か、F7、F9、F10 を押している間に読み取ります。Twinkle Tray のホットキーをこれらのキーに割り当てるか、`src/twinkle.rs` のキーを変更してください。

Windows 標準の音量表示は隠しません。OSD の動作中は名前付きイベント `Local\QuixoticOsdReady` がシグナル状態になるので、Windhawk の mod [quixotic-osd-indicator](https://github.com/4equest/windhawk-mods/blob/quixotic-osd-indicator/mods/quixotic-osd-indicator.wh.cpp) は、これを見て標準の表示を隠します。

ヒラギノ角ゴ ProN と Inter があれば使い、なければ Yu Gothic UI か Segoe UI で表示します。

## ビルド

Rust 1.89 以降（MSVC）を使います。

```powershell
cargo build --release
```

上の画像は `tools/Images.ps1` で作り直せます。

## ライセンス

MIT
