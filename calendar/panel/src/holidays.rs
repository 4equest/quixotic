//! Japanese national holidays from the Cabinet Office table, embedded at build
//! time so that the card needs no network access.
//! https://www8.cao.go.jp/chosei/shukujitsu/syukujitsu.csv
use std::{collections::BTreeMap, sync::OnceLock};
use windows::Win32::Globalization::{MB_ERR_INVALID_CHARS, MultiByteToWideChar};

const CSV: &[u8] = include_bytes!("../../data/syukujitsu.csv");
static HOLIDAYS: OnceLock<BTreeMap<String, String>> = OnceLock::new();

fn table() -> BTreeMap<String, String> {
    let mut utf16 = vec![0; CSV.len()];
    let count = unsafe { MultiByteToWideChar(932, MB_ERR_INVALID_CHARS, CSV, Some(&mut utf16)) };
    let mut holidays = BTreeMap::<String, String>::new();
    // Two unquoted columns, yyyy/m/d and the official name.
    for line in String::from_utf16_lossy(&utf16[..count as usize])
        .lines()
        .skip(1)
    {
        let Some((date, title)) = line.split_once(',') else {
            continue;
        };
        let mut parts = date.split('/').map(|s| s.parse::<u32>());
        let (Some(Ok(y)), Some(Ok(m)), Some(Ok(d)), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if !title.trim().is_empty() {
            let entry = holidays.entry(format!("{y:04}{m:02}{d:02}")).or_default();
            if !entry.is_empty() {
                entry.push('・');
            }
            entry.push_str(title.trim());
        }
    }
    holidays
}

pub fn name(key: &str) -> Option<&'static str> {
    HOLIDAYS.get_or_init(table).get(key).map(String::as_str)
}

/// English names. They are translations, not part of the official table.
pub fn english(name: &str) -> &str {
    match name {
        "元日" => "New Year's Day",
        "成人の日" => "Coming of Age Day",
        "建国記念の日" => "National Foundation Day",
        "天皇誕生日" => "Emperor's Birthday",
        "春分の日" => "Vernal Equinox Day",
        "昭和の日" => "Showa Day",
        "憲法記念日" => "Constitution Memorial Day",
        "みどりの日" => "Greenery Day",
        "こどもの日" => "Children's Day",
        "海の日" => "Marine Day",
        "山の日" => "Mountain Day",
        "敬老の日" => "Respect for the Aged Day",
        "秋分の日" => "Autumnal Equinox Day",
        "スポーツの日" | "体育の日（スポーツの日）" => "Sports Day",
        "体育の日" => "Health and Sports Day",
        "文化の日" => "Culture Day",
        "勤労感謝の日" => "Labor Thanksgiving Day",
        "休日" | "休日（祝日扱い）" => "Public holiday",
        "結婚の儀" => "Imperial wedding",
        "大喪の礼" => "Imperial funeral",
        "即位礼正殿の儀" => "Enthronement ceremony",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_cabinet_office_table() {
        assert_eq!(
            table().len(),
            CSV.split(|&b| b == b'\n').filter(|r| !r.is_empty()).count() - 1
        );
        assert_eq!(name("19550101"), Some("元日"));
        assert_eq!(name("20270101"), Some("元日"));
        assert_eq!(name("20270111"), Some("成人の日"));
        assert_eq!(name("20270112"), None);
        assert_eq!(name("20270322"), Some("休日"));
        assert_eq!(name("20271123"), Some("勤労感謝の日"));
    }
    #[test]
    fn every_holiday_has_an_english_name() {
        for name in table().values() {
            assert!(english(name).is_ascii(), "{name}");
        }
    }
}
