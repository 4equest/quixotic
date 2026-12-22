use crate::{Result, storage, zone};
use chrono::{DateTime, Days, NaiveDate, NaiveDateTime, SecondsFormat, Utc};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const URL: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";
pub const SCOPE: &str = "https://www.googleapis.com/auth/calendar.events.readonly";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    items: Vec<Event>,
    next_page_token: Option<String>,
}
#[derive(Deserialize)]
struct Event {
    status: Option<String>,
    summary: Option<String>,
    start: Option<When>,
    end: Option<When>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct When {
    date: Option<String>,
    date_time: Option<String>,
}
// Holds no display text, so the cache does not depend on the language.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    time: String,
    title: String,
    #[serde(default)]
    all_day: bool,
}
#[derive(Serialize, Deserialize)]
struct Agenda {
    updated: i64,
    days: BTreeMap<String, Vec<Entry>>,
}

fn title(summary: Option<&str>) -> String {
    let clean = summary
        .unwrap_or_default()
        .split_whitespace()
        .filter(|word| {
            let lower = word.to_ascii_lowercase();
            !lower.contains("://") && !lower.contains("www.") && !lower.starts_with("mailto:")
        })
        .collect::<Vec<_>>()
        .join(" ");
    clean.chars().take(250).collect()
}
fn midnight(day: NaiveDate) -> NaiveDateTime {
    day.and_hms_opt(0, 0, 0).unwrap()
}
fn instant(t: &When) -> Option<NaiveDateTime> {
    if let Some(date) = &t.date {
        return Some(midnight(NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?));
    }
    DateTime::parse_from_rfc3339(t.date_time.as_ref()?)
        .ok()
        .and_then(|dt| zone::to_local(dt.to_utc()))
}

/// Local times can run backwards when daylight saving time ends.
fn reversed(start: &When, end: &When) -> bool {
    let utc = |t: &When| DateTime::parse_from_rfc3339(t.date_time.as_ref()?).ok();
    matches!((utc(start), utc(end)), (Some(start), Some(end)) if end < start)
}

impl Agenda {
    fn new() -> Self {
        Self {
            updated: 0,
            days: BTreeMap::new(),
        }
    }
    fn add(&mut self, event: &Event, from: NaiveDate, until: NaiveDate) {
        if event.status.as_deref() == Some("cancelled") {
            return;
        }
        let Some(start) = event.start.as_ref().and_then(instant) else {
            return;
        };
        let Some(end) = event.end.as_ref().and_then(instant) else {
            return;
        };
        let allday = event.start.as_ref().is_some_and(|s| s.date.is_some());
        if (allday && end <= start)
            || matches!((&event.start, &event.end), (Some(a), Some(b)) if reversed(a, b))
        {
            return;
        }
        let mut day = start.date().max(from);
        while day < until && (midnight(day) < end || (end == start && day == start.date())) {
            let next = day + Days::new(1);
            let time = if allday {
                String::new()
            } else {
                let left = start.max(midnight(day)).format("%H:%M");
                let right = if end >= midnight(next) {
                    "24:00".to_owned()
                } else {
                    end.format("%H:%M").to_string()
                };
                format!("{left}–{right}")
            };
            self.days
                .entry(day.format("%Y%m%d").to_string())
                .or_default()
                .push(Entry {
                    time,
                    title: title(event.summary.as_deref()),
                    all_day: allday,
                });
            day = next;
        }
    }
    fn finish(&mut self, updated: i64) {
        self.updated = updated;
        for entries in self.days.values_mut() {
            entries.sort_by(|a, b| {
                (!a.all_day, &a.time, &a.title).cmp(&(!b.all_day, &b.time, &b.title))
            });
        }
    }
    fn index(&self) -> String {
        let mut index = format!("{}\n", self.updated);
        for day in self.days.keys() {
            index.push_str(day);
            index.push('\n')
        }
        index
    }
    fn publish(&self, root: &Path, account: Option<&[u8]>) -> Result<()> {
        let data = serde_json::to_vec(self).map_err(|_| "could not serialize events")?;
        if data.len() > 16 * 1024 * 1024 {
            return Err("agenda exceeds the panel cache limit");
        }
        storage::publish(root, account, &data, self.index().as_bytes())
    }
}

pub const SYNC_PERIOD: Duration = Duration::from_secs(300);

// --login already fetched the first agenda. While holding the writer lock,
// verify both files still belong to the same publication after this login.
pub fn startup_delay(root: &Path, now: SystemTime) -> Option<Duration> {
    let auth = fs::metadata(root.join(storage::AUTH)).ok()?;
    if !auth.is_file() || auth.len() == 0 {
        return None;
    }
    let account_time = auth.modified().ok()?;
    let recent = |name: &str, limit: u64| {
        let path = root.join(name);
        let meta = fs::metadata(&path).ok()?;
        let written = meta.modified().ok()?;
        if !meta.is_file()
            || meta.len() > limit
            || written < account_time
            || now.duration_since(written).ok()? >= SYNC_PERIOD
        {
            return None;
        }
        fs::read(path).ok()
    };
    let index = recent("days.txt", 32768)?;
    let agenda: Agenda = serde_json::from_slice(&recent("events.json", 16 * 1024 * 1024)?).ok()?;
    if index != agenda.index().as_bytes() {
        return None;
    }
    let published = UNIX_EPOCH.checked_add(Duration::from_secs(agenda.updated.try_into().ok()?))?;
    let age = now.duration_since(published).ok()?;
    (age < SYNC_PERIOD).then(|| SYNC_PERIOD - age)
}

// The reader validates all dates against the timestamp's local calendar day.
// Use one instant even when fetching several pages spans midnight.
fn sync_window(started: DateTime<Utc>) -> Option<(NaiveDate, NaiveDate, i64)> {
    let today = zone::to_local(started)?.date();
    Some((
        today - Days::new(31),
        today + Days::new(93),
        started.timestamp(),
    ))
}

pub fn sync(
    client: &Client,
    bearer: &str,
    root: &Path,
    stopped: impl Fn() -> bool,
    account: Option<&[u8]>,
) -> Result<()> {
    let (from, until, updated) = sync_window(Utc::now()).ok_or("time zone unavailable")?;
    let stamp = |day: NaiveDate| {
        zone::to_utc(midnight(day))
            .map(|t| t.to_rfc3339_opts(SecondsFormat::Secs, true))
            .ok_or("time zone unavailable")
    };
    let (min, max) = (stamp(from)?, stamp(until)?);
    let mut agenda = Agenda::new();
    let mut token = None;
    loop {
        if stopped() {
            return Err("sync was cancelled");
        }
        let mut request = client.get(URL).bearer_auth(bearer).query(&[
            ("timeMin", min.as_str()),
            ("timeMax", max.as_str()),
            ("singleEvents", "true"),
            ("orderBy", "startTime"),
            ("showDeleted", "false"),
            ("maxResults", "2500"),
            (
                "fields",
                "nextPageToken,items(status,summary,start(date,dateTime),end(date,dateTime))",
            ),
        ]);
        if let Some(value) = token.as_ref() {
            request = request.query(&[("pageToken", value)]);
        }
        let response = request.send().map_err(|_| "calendar request failed")?;
        if !response.status().is_success() {
            return Err(match response.status().as_u16() {
                401 => "calendar authorization expired",
                403 => "calendar access denied (check API and scope)",
                429 => "calendar rate limit reached",
                _ => "calendar API error",
            });
        }
        let page = response
            .json::<Page>()
            .map_err(|_| "invalid Calendar API response")?;
        for event in &page.items {
            agenda.add(event, from, until)
        }
        if page.next_page_token.is_none() {
            break;
        }
        if page.next_page_token == token {
            return Err("repeated page token");
        }
        token = page.next_page_token;
    }
    if stopped() {
        return Err("sync was cancelled");
    }
    agenda.finish(updated);
    agenda.publish(root, account)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn fixture(items: serde_json::Value) -> Agenda {
        let list: Vec<Event> = serde_json::from_value(items).unwrap();
        let from = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let mut agenda = Agenda::new();
        for item in list {
            agenda.add(&item, from, from + Days::new(5));
        }
        agenda.finish(1800000000);
        agenda
    }
    #[test]
    fn repeated_hour_does_not_reverse_an_event() {
        let at = |t: &str| serde_json::from_value::<When>(json!({"dateTime": t})).unwrap();
        let start = at("2026-11-01T01:30:00-04:00");
        assert!(!reversed(&start, &at("2026-11-01T01:15:00-05:00")));
        assert!(reversed(&start, &at("2026-11-01T01:15:00-04:00")));
    }
    #[test]
    fn sync_window_at_midnight_keeps_the_first_and_last_day() {
        let start = DateTime::from_timestamp(1_797_865_199, 0).unwrap(); // Dec 21, 23:59:59 at UTC+9
        let (from, until, stamp) = sync_window(start).unwrap();
        let after_midnight = sync_window(start + chrono::Duration::seconds(2)).unwrap();
        assert_eq!(after_midnight.0, from + Days::new(1));
        let mut agenda = Agenda::new();
        for date in ["2026-11-20", "2026-12-21", "2027-03-23", "2027-03-24"] {
            let event = serde_json::from_value(json!({
                "start":{"dateTime": format!("{date}T12:00:00+09:00")},
                "end":{"dateTime": format!("{date}T12:30:00+09:00")}
            }))
            .unwrap();
            agenda.add(&event, from, until);
        }
        agenda.finish(stamp);
        assert_eq!(agenda.index(), "1797865199\n20261120\n20261221\n20270323\n");
    }
    #[test]
    fn timezone_overnight_and_midnight() {
        let a = fixture(json!([
          {"summary":"夜間","start":{"dateTime":"2026-12-21T14:00:00Z"},"end":{"dateTime":"2026-12-21T17:30:00Z"}},
          {"start":{"dateTime":"2026-12-22T21:00:00+09:00"},"end":{"dateTime":"2026-12-23T00:00:00+09:00"}}
        ]));
        assert_eq!(a.days["20261221"][0].time, "23:00–24:00");
        assert_eq!(a.days["20261222"][0].time, "00:00–02:30");
        assert_eq!(a.days["20261222"][1].title, "");
        assert_eq!(a.index(), "1800000000\n20261221\n20261222\n");
    }
    #[test]
    fn allday_exclusive_end_and_title_only() {
        let a = fixture(json!([
          {"summary":"会議","start":{"dateTime":"2026-12-22T13:00:00+09:00"},"end":{"dateTime":"2026-12-22T14:00:00+09:00"}},
          {"summary":"休み\n https://example.invalid/","description":"secret","start":{"date":"2026-12-20"},"end":{"date":"2026-12-23"}},
          {"status":"cancelled","start":{"date":"2026-12-23"},"end":{"date":"2026-12-24"}}
        ]));
        assert_eq!(a.days.len(), 2);
        assert!(a.days["20261222"][0].all_day);
        assert_eq!(a.days["20261222"][0].time, "");
        assert_eq!(a.days["20261222"][1].time, "13:00–14:00");
        let s = serde_json::to_string(&a).unwrap();
        assert!(s.contains(r#""allDay":true"#) && !s.contains("終日"));
        assert!(!s.contains("secret") && !s.contains("example.invalid"));
    }
    #[test]
    fn empty_calendar() {
        let a = fixture(json!([]));
        assert_eq!(a.index(), "1800000000\n");
    }
    #[test]
    fn startup_reuses_only_fresh_matching_files_after_login() {
        use std::io::Write;
        let root = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(format!("sync-delay-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let published = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let now = published + Duration::from_secs(12);
        let write = |name: &str, bytes: &[u8], when: SystemTime| {
            let mut f = fs::File::create(root.join(name)).unwrap();
            f.write_all(bytes).unwrap();
            f.set_modified(when).unwrap();
        };
        let agenda = fixture(json!([]));
        let json = serde_json::to_vec(&agenda).unwrap();
        write(storage::AUTH, b"fixture", published);
        write("events.json", &json, published);
        assert_eq!(startup_delay(&root, now), None);
        fs::remove_file(root.join(storage::AUTH)).unwrap();
        write("days.txt", agenda.index().as_bytes(), published);
        assert_eq!(startup_delay(&root, now), None);
        write(storage::AUTH, b"fixture", published);
        assert_eq!(startup_delay(&root, now), Some(Duration::from_secs(288)));
        assert_eq!(startup_delay(&root, published + SYNC_PERIOD), None);
        assert_eq!(
            startup_delay(&root, published - Duration::from_secs(1)),
            None
        );
        write("days.txt", b"1799999999\n", published);
        assert_eq!(startup_delay(&root, now), None);
        write("days.txt", b"1800000000\n20270101\n", published);
        assert_eq!(startup_delay(&root, now), None);
        write("days.txt", agenda.index().as_bytes(), published);
        write("events.json", b"{", published);
        assert_eq!(startup_delay(&root, now), None);
        write("events.json", &json, published);
        write(storage::AUTH, b"other", now);
        assert_eq!(startup_delay(&root, now), None);
        storage::clean(&root, true).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
