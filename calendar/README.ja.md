# Quixotic Calendar

[English](README.md)

Windows 11 のカレンダーに、選んだ日の祝日と Google カレンダーの予定を表示します。

![1 日の予定](images/agenda.ja.png)

![日付を移る様子](images/days.ja.gif)

画像の予定は架空のものです。

- `panel`（`quixotic-agenda.exe`）は、選んだ日のカードを描きます。
- `sync`（`calendar-sync.exe`）は、Google のメインカレンダーを 5 分ごとに読み取ります。使わなければ祝日だけを表示します。

## 必要なもの

- Windows 11 x64
- [Windhawk](https://windhawk.net/) と、[Quixotic 版の Notification Center Styler](https://github.com/4equest/windhawk-mods/blob/quixotic-notification-center/mods/quixotic-notification-center.wh.cpp)。選んだ日付をパネルに渡し、カードをカレンダーの中に表示します。元の mod にこの機能はありません。
- 予定を表示する場合は、自分で作成した Google の OAuth クライアント

## 使い方

`quixotic-agenda.exe` を実行します。`--preview` は mod なしで見本を表示し、`--lang ja` と `--lang en` は言語を指定し、`--exit` は終了します。

予定を表示する手順は次のとおりです。

1. [Google Cloud](https://console.cloud.google.com/) でプロジェクトを作り、Google Calendar API を有効にして、種類が「デスクトップ アプリ」の OAuth クライアントを作成します。その JSON ファイルをダウンロードします。同意画面が「テスト」の間は、自分のアカウントをテストユーザーに追加してください。この状態のログインは7日で切れるため、続けて使う場合は公開ステータスを「本番環境」に変えます。
2. ブラウザーでログインします。求める権限は予定の読み取りだけです。

   ```powershell
   .\calendar-sync.exe --login path\to\client.json | Out-Host
   ```

   成功すると「予定を同期しました。」と表示します。エラーのときは何も保存しません。

3. `calendar-sync.exe` を実行し、起動したままにします。

`--sync-once` は 1 回だけ同期し、`--exit` は同期を終了します。`--logout` は終了したうえで、保存したアカウントと予定も削除します。

31 日前から 92 日後までの予定を `%LOCALAPPDATA%\Quixotic\Calendar` に保存します。アカウント情報は Windows の DPAPI で暗号化しますが、予定のキャッシュは暗号化しません。時刻は Windows のタイムゾーンで表示します。

## ビルド

Rust 1.89 以降（MSVC）を使います。

```powershell
cargo build --release --manifest-path panel/Cargo.toml
cargo build --release --manifest-path sync/Cargo.toml
```

上の画像は `tools/Images.ps1` で作り直せます。

## ライセンス

祝日データを除き、MIT です。

`data/syukujitsu.csv` は内閣府が公表している表をそのまま収録したもので、1955 年から 2027 年までが対象です。英語の祝日名は、このプロジェクトで付けた訳です。

出典：[内閣府ウェブサイト](https://www8.cao.go.jp/chosei/shukujitsu/gaiyou.html)、[公共データ利用規約（第1.0版）](https://www.digital.go.jp/resources/open_data/public_data_license_v1.0)
