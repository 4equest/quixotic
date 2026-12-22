# Quixotic Calendar

[日本語](README.ja.md)

Shows Japanese holidays and Google Calendar events for a date in the Windows 11 calendar flyout.

![Agenda for a day](images/agenda.png)

![Moving between dates](images/days.gif)

The events in the images are made up.

- `panel` (`quixotic-agenda.exe`) draws the card for the selected date.
- `sync` (`calendar-sync.exe`) reads your primary Google calendar every five minutes. It is optional; without it the card shows only holidays.

## Requirements

- Windows 11 x64
- [Windhawk](https://windhawk.net/) and the [Quixotic version of Notification Center Styler](https://github.com/4equest/windhawk-mods/blob/quixotic-notification-center/mods/quixotic-notification-center.wh.cpp), which passes the selected date to the panel and places the card in the flyout. The original mod does not do this.
- For events, your own Google OAuth client

## Usage

Run `quixotic-agenda.exe`. `--preview` shows a sample card without the mod, `--lang ja` or `--lang en` overrides the language, and `--exit` stops it.

To show events:

1. In [Google Cloud](https://console.cloud.google.com/), create a project, enable the Google Calendar API, and create an OAuth client of type "Desktop app". Download its JSON file. While the consent screen is in testing, add your own account as a test user. Google ends such sign-ins after seven days, so change the publishing status to production for regular use.
2. Sign in through the browser. Only read access to events is requested.

   ```powershell
   .\calendar-sync.exe --login path\to\client.json | Out-Host
   ```

   `Calendar synced.` appears when it has worked. Nothing is saved after an error.

3. Run `calendar-sync.exe` and leave it running.

`--sync-once` syncs once, `--exit` stops syncing, and `--logout` also deletes the saved account and events.

Events from 31 days ago to 92 days ahead are stored in `%LOCALAPPDATA%\Quixotic\Calendar`. The account is encrypted with Windows DPAPI. The event cache is not encrypted. Times use the Windows time zone.

## Build

Rust 1.89 or later with the MSVC toolchain.

```powershell
cargo build --release --manifest-path panel/Cargo.toml
cargo build --release --manifest-path sync/Cargo.toml
```

`tools/Images.ps1` regenerates the images above.

## License

MIT, except for the holiday data.

`data/syukujitsu.csv` is an unmodified copy of the table published by the Cabinet Office of Japan. It covers 1955 to 2027. The English holiday names are translations added by this project.

Source: [Cabinet Office website](https://www8.cao.go.jp/chosei/shukujitsu/gaiyou.html), [Public Data License 1.0](https://www.digital.go.jp/resources/open_data/public_data_license_v1.0)
