# Quixotic カーソル

[English](README.md)

ピンクを差し色にした、Windows 用の暗い色のポインターです。17種類の役割すべてに、32～128 ピクセルの10サイズを用意しています。

![17種類のポインター](images/scheme.ja.png)

ほかに、ドラッグ用の開いた手と握った手、日本語入力のモードを示す印を付けた4種類のポインターがあります。Windows の設定には対応する役割がないので、`.cur` ファイルを自分で読み込むプログラム向けです。

![入力モードの印が付いたポインター](images/ime.png)

![ポインターを順に表示](images/cursors.gif)

## インストール

Windows 11 と PowerShell 7.3 以降が必要です。このフォルダーを保管する場所に置いてから実行します。

```powershell
.\Install.ps1
```

現在のユーザーに Quixotic というデザインを追加し、選択します。それまでのポインターは `%LOCALAPPDATA%\Quixotic\cursor-backup.json` に保存します。

```powershell
.\Install.ps1 Status
.\Install.ps1 Restore
```

`Restore` は元のポインターに戻し、デザインの登録を外します。フォルダーを移動したときは、移動先で `Install.ps1` をもう一度実行してください。

## ビルド

完成したカーソルは `assets` にあります。描き直すには Rust 1.89 以降（MSVC）と、Windows に付属する C# コンパイラを使います。

```powershell
.\Build.ps1 -Check     # assets と比較する
.\Build.ps1 -Update    # assets を置き換える
.\Build.ps1 -Images    # 上の画像を作り直す（ImageMagick 7 が必要）
```

形は `tools/make_cursors.rs`、入力モードの印は `tools/make_ime_cursors.cs` で描いています。`cargo test` はファイルを、`tests/Install.Tests.ps1` は一時的なレジストリキーを使って登録処理を検査します。[`tools/metric`](tools/metric/README.ja.md) は画面ごとのポインターの大きさを測ります。

## ライセンス

MIT
