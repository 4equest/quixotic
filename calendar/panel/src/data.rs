//! Read the calendar selection and a local, read-only event cache. Neither
//! mapping data nor event details are logged or put in window titles.
use crate::{holidays, lang::Lang, zone};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant, SystemTime},
};
use time::{Date, Month, OffsetDateTime, PrimitiveDateTime};
use windows::{
    Win32::{Foundation::RECT, System::Memory::*},
    core::{Owned, PCWSTR, w},
};

const PENDING: &str = ".quixotic-pending";
const MAPPING_SIZE: usize = 512;
const INDEX_SIZE: usize = 32768;
// The SID identifies the ShellExperienceHost package and is the same on every
// PC. Some shells run in the normal user session instead. Use a matching pair.
const ENDPOINTS: [(PCWSTR, PCWSTR); 2] = [
    (
        w!(
            r"AppContainerNamedObjects\S-1-15-2-155514346-2573954481-755741238-1654018636-1233331829-3075935687-2861478708\QuixoticCalendar-v1"
        ),
        w!(
            r"AppContainerNamedObjects\S-1-15-2-155514346-2573954481-755741238-1654018636-1233331829-3075935687-2861478708\QuixoticCalendarDays-v1"
        ),
    ),
    (
        w!(r"Local\QuixoticCalendar-v1"),
        w!(r"Local\QuixoticCalendarDays-v1"),
    ),
];
const FILE_LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Selection {
    updated: i64,
    date: String,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    cell_left: Option<i32>,
    cell_top: Option<i32>,
    cell_right: Option<i32>,
    cell_bottom: Option<i32>,
    visible: bool,
    // The sender sets picked after a click or an intentional hover.
    #[serde(default)]
    picked: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    /// A range such as 13:00–14:00. Empty for all-day events.
    #[serde(default)]
    pub time: String,
    /// Empty when the event has no title.
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub all_day: bool,
}

impl Event {
    // Caches written before allDay existed hold Japanese display text.
    fn normalized(&self) -> Self {
        let (time, title) = (clean(&self.time), clean(&self.title));
        let all_day = self.all_day || time == "終日";
        Self {
            time: if all_day { String::new() } else { time },
            title: if title == "（タイトルなし）" {
                String::new()
            } else {
                title
            },
            all_day,
        }
    }
    pub fn time_text(&self, lang: Lang) -> &str {
        if self.all_day {
            lang.pick("終日", "All day")
        } else {
            &self.time
        }
    }
    pub fn title_text(&self, lang: Lang) -> &str {
        if self.title.is_empty() {
            lang.pick("（タイトルなし）", "(No title)")
        } else {
            &self.title
        }
    }
}

#[derive(Deserialize)]
struct Agenda {
    updated: i64,
    days: BTreeMap<String, Vec<Event>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Availability {
    Unlinked,
    AwaitingSync,
    Invalid,
    Outside,
    Synced,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Day {
    pub date: Date,
    pub holiday: Option<&'static str>,
    pub events: Vec<Event>,
    pub count: usize,
    pub availability: Availability,
    /// Local time of the last sync, only if it is too old.
    pub stale: Option<PrimitiveDateTime>,
}

impl Day {
    fn new(key: &str, date: Date, availability: Availability) -> Self {
        Self {
            date,
            holiday: holidays::name(key),
            events: Vec::new(),
            count: 0,
            availability,
            stale: None,
        }
    }

    pub fn heading(&self, lang: Lang) -> String {
        let (year, day) = (self.date.year(), self.date.day());
        let weekday = self.date.weekday().number_days_from_sunday() as usize;
        match lang {
            Lang::Ja => {
                let weekday = ["日", "月", "火", "水", "木", "金", "土"][weekday];
                let month = self.date.month() as u8;
                format!("{year}年{month}月{day}日（{weekday}）")
            }
            Lang::En => {
                let weekday = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][weekday];
                format!("{weekday}, {} {day}, {year}", self.date.month())
            }
        }
    }

    pub fn holiday_text(&self, lang: Lang) -> Option<&'static str> {
        self.holiday
            .map(|name| lang.pick(name, holidays::english(name)))
    }

    pub fn count_text(&self, lang: Lang) -> String {
        match (lang, self.count) {
            (Lang::Ja, n) => format!("{n} 件"),
            (Lang::En, 1) => "1 event".into(),
            (Lang::En, n) => format!("{n} events"),
        }
    }

    pub fn stale_text(&self, lang: Lang) -> Option<String> {
        self.stale.map(|t| {
            format!(
                "{}  {}/{}  {:02}:{:02}",
                lang.pick("最終更新", "Updated"),
                t.month() as u8,
                t.day(),
                t.hour(),
                t.minute()
            )
        })
    }

    pub fn empty_message(&self, lang: Lang) -> &'static str {
        match self.availability {
            Availability::Unlinked => lang.pick(
                "Google カレンダーは未連携です",
                "Google Calendar is not linked",
            ),
            Availability::AwaitingSync => lang.pick(
                "Google カレンダーは未同期です",
                "Google Calendar is not synced yet",
            ),
            Availability::Invalid => lang.pick("予定を読み込めません", "Could not load events"),
            Availability::Outside => {
                lang.pick("同期した期間の範囲外です", "Outside the synced dates")
            }
            Availability::Synced if self.stale.is_some() => {
                lang.pick("前回の同期時点では予定なし", "No events at the last sync")
            }
            Availability::Synced => lang.pick("この日の予定はありません", "No events"),
        }
    }
}

pub const MAX_ROWS: usize = 8;

pub fn now() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

fn parse_date(key: &str) -> Option<Date> {
    if key.len() != 8 || !key.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let year = key[..4].parse::<i32>().ok()?;
    if year == 0 {
        return None;
    }
    Date::from_calendar_date(
        year,
        Month::try_from(key[4..6].parse::<u8>().ok()?).ok()?,
        key[6..].parse().ok()?,
    )
    .ok()
}

fn parse_selection(data: &[u8], timestamp: i64) -> Option<Selection> {
    let length = data.iter().position(|&byte| byte == 0)?;
    let s: Selection = serde_json::from_slice(&data[..length]).ok()?;
    let age = timestamp.checked_sub(s.updated)?;
    if !s.visible
        || !(0..=2).contains(&age)
        || s.right <= s.left
        || s.bottom <= s.top
        || [s.top, s.bottom, s.left, s.right]
            .iter()
            .any(|v| v.unsigned_abs() > 1_000_000)
    {
        return None;
    }
    parse_date(&s.date)?;
    Some(s)
}

impl Selection {
    fn card(self) -> Option<(String, RECT)> {
        // The calendar bounds only validate the day cell. A hidden, missing or
        // recycled cell must never position the card against the whole flyout.
        let cell = RECT {
            left: self.cell_left?,
            top: self.cell_top?,
            right: self.cell_right?,
            bottom: self.cell_bottom?,
        };
        if !self.picked
            || cell.left >= cell.right
            || cell.top >= cell.bottom
            || cell.left >= self.right
            || cell.right <= self.left
            || cell.top >= self.bottom
            || cell.bottom <= self.top
            || [cell.left, cell.top, cell.right, cell.bottom]
                .iter()
                .any(|v| v.unsigned_abs() > 1_000_000)
        {
            return None;
        }
        Some((self.date, cell))
    }
}

fn read_selection(name: PCWSTR, timestamp: i64) -> Option<Selection> {
    unsafe {
        let handle = Owned::new(OpenFileMappingW(FILE_MAP_READ.0, false, name).ok()?);
        let view = MapViewOfFile(*handle, FILE_MAP_READ, 0, 0, MAPPING_SIZE);
        if view.Value.is_null() {
            return None;
        }
        // An update can race the reader. Drop a torn sample and wait for the next tick.
        let source = view.Value.cast::<[u8; MAPPING_SIZE]>();
        let first = source.read_volatile();
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
        let second = source.read_volatile();
        let _ = UnmapViewOfFile(view);
        if first != second {
            return None;
        }
        parse_selection(&first, timestamp)
    }
}

fn validated_index(raw: &str, timestamp: i64) -> Option<String> {
    // Reconstruct the protocol from numbers. Never forward free-form text,
    // titles, or credentials from files to the shell.
    let mut rows = raw.lines();
    let first = rows.next()?;
    let updated = first.parse::<i64>().ok()?;
    if first.len() != 10
        || !first.bytes().all(|b| b.is_ascii_digit())
        || updated <= 0
        || updated > timestamp.saturating_add(60)
    {
        return None;
    }
    let origin = zone::local(updated)?.date();
    let mut previous = None;
    let mut clean = format!("{updated}\n");
    for key in rows {
        let date = parse_date(key)?;
        if !(-31..=92).contains(&(date - origin).whole_days())
            || previous.is_some_and(|d| d >= date)
        {
            return None;
        }
        clean.push_str(key);
        clean.push('\n');
        previous = Some(date);
    }
    Some(clean)
}

fn read_index(path: &Path, timestamp: i64) -> Option<String> {
    if path.with_file_name(PENDING).try_exists().unwrap_or(true) {
        return None;
    }
    let mut raw = String::new();
    File::open(path)
        .ok()?
        .take(INDEX_SIZE as u64)
        .read_to_string(&mut raw)
        .ok()?;
    if raw.len() >= INDEX_SIZE {
        return None;
    }
    validated_index(&raw, timestamp)
}

fn share_index(name: PCWSTR, index: &str) -> Option<()> {
    if index.len() >= INDEX_SIZE {
        return None;
    }
    unsafe {
        let handle = Owned::new(OpenFileMappingW(FILE_MAP_WRITE.0, false, name).ok()?);
        let view = MapViewOfFile(*handle, FILE_MAP_WRITE, 0, 0, INDEX_SIZE);
        let dst = view.Value.cast::<u8>();
        if dst.is_null() {
            return None;
        }
        // Publish the leading byte last so a concurrent reader sees either an
        // empty index or the complete NUL-terminated, canonical date list.
        dst.write_volatile(0);
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
        dst.add(1).write_bytes(0, INDEX_SIZE - 1);
        if let Some((&first, rest)) = index.as_bytes().split_first() {
            std::ptr::copy_nonoverlapping(rest.as_ptr(), dst.add(1), rest.len());
            std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
            dst.write_volatile(first);
        }
        let _ = UnmapViewOfFile(view);
        Some(())
    }
}

pub struct CalendarBridge {
    index_path: PathBuf,
    sent: Option<(Instant, PCWSTR)>,
    // A missed or torn selection changes the polling interval. It does not
    // mean that the shell has closed or discarded our previously shared dates.
    published_to: Option<PCWSTR>,
}

impl CalendarBridge {
    pub fn new(events: &Path) -> Self {
        Self {
            index_path: events.with_file_name("days.txt"),
            sent: None,
            published_to: None,
        }
    }

    pub fn poll_ms(&self) -> u32 {
        // The day index is active for the entire visible calendar, even before
        // a day is picked. Idle polling is still shorter than the first hover.
        if self.sent.is_some() { 50 } else { 150 }
    }

    fn clear_index(&mut self) {
        if let Some(name) = self.published_to.take() {
            let _ = share_index(name, "");
        }
    }

    fn publish_index(&mut self, output: PCWSTR, index: &str) {
        if self.published_to.is_some_and(|name| name != output) {
            self.clear_index();
        }
        if share_index(output, index).is_some() {
            self.published_to = (!index.is_empty()).then_some(output);
        }
        self.sent = Some((Instant::now(), output));
    }

    pub fn selection(&mut self, timestamp: i64) -> Option<(String, RECT)> {
        for (input, output) in ENDPOINTS {
            if let Some(s) = read_selection(input, timestamp) {
                if self
                    .sent
                    .is_none_or(|(when, name)| name != output || when.elapsed().as_secs() >= 3)
                {
                    let index = read_index(&self.index_path, timestamp).unwrap_or_default();
                    self.publish_index(output, &index);
                }
                // The card may contain private event titles. Only the shell's
                // package namespace is eligible for image publication.
                return if input == ENDPOINTS[0].0 {
                    s.card()
                } else {
                    None
                };
            }
        }
        self.sent = None;
        None
    }
}

impl Drop for CalendarBridge {
    fn drop(&mut self) {
        // The open calendar flyout keeps its own mapping alive after this
        // process exits, so clear the dates explicitly.
        self.clear_index();
    }
}

fn clean(line: &str) -> String {
    line.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(512)
        .collect()
}

impl Agenda {
    fn day(&self, key: &str, timestamp: i64) -> Option<Day> {
        let date = parse_date(key)?;
        if self.updated <= 0 || self.updated > timestamp.saturating_add(60) {
            return None;
        }
        let updated = zone::local(self.updated)?;
        let delta = (date - updated.date()).whole_days();
        let outside = !(-31..=92).contains(&delta);
        let items = self.days.get(key).map_or(&[][..], Vec::as_slice);
        let events = items.iter().take(MAX_ROWS).map(Event::normalized).collect();
        let availability = if outside && items.is_empty() {
            Availability::Outside
        } else {
            Availability::Synced
        };
        Some(Day {
            events,
            count: items.len(),
            stale: (timestamp.saturating_sub(self.updated) > 900).then_some(updated),
            ..Day::new(key, date, availability)
        })
    }
}

#[derive(Default)]
pub struct Cache {
    data: Option<(SystemTime, u64, Agenda)>,
    recent: Option<(String, Instant, Rc<Day>)>,
}

impl Cache {
    /// Cell positions, popup validity and the shell heartbeat can change much
    /// faster than the local agenda. Only reuse the same selected day's data.
    pub fn current_day(
        &mut self,
        path: &Path,
        key: &str,
        timestamp: i64,
        now: Instant,
    ) -> Option<Rc<Day>> {
        if let Some((last_key, checked, day)) = &self.recent
            && last_key == key
            && now.duration_since(*checked) < Duration::from_secs(1)
        {
            return Some(Rc::clone(day));
        }
        let day = Rc::new(self.load_day(path, key, timestamp)?);
        self.recent = Some((key.to_owned(), now, Rc::clone(&day)));
        Some(day)
    }

    fn load_day(&mut self, path: &Path, key: &str, timestamp: i64) -> Option<Day> {
        if let Some(day) = self.synced_day(path, key, timestamp) {
            return Some(day);
        }
        // Never keep events from the last account or a removed cache visible.
        self.data = None;
        let availability = match path.try_exists() {
            Ok(false) if path.with_file_name("account.dpapi").is_file() => {
                Availability::AwaitingSync
            }
            Ok(false) => Availability::Unlinked,
            _ => Availability::Invalid,
        };
        Some(Day::new(key, parse_date(key)?, availability))
    }

    fn synced_day(&mut self, path: &Path, key: &str, timestamp: i64) -> Option<Day> {
        if path.with_file_name(PENDING).try_exists().unwrap_or(true) {
            return None;
        }
        let file = File::open(path).ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() > FILE_LIMIT {
            return None;
        }
        let modified = meta.modified().ok()?;
        if self
            .data
            .as_ref()
            .is_none_or(|(time, len, _)| *time != modified || *len != meta.len())
        {
            let mut bytes = Vec::with_capacity(meta.len() as usize);
            file.take(FILE_LIMIT + 1).read_to_end(&mut bytes).ok()?;
            if bytes.len() as u64 != meta.len() {
                return None;
            }
            let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
            self.data = Some((modified, meta.len(), serde_json::from_slice(json).ok()?));
        }
        self.data.as_ref()?.2.day(key, timestamp)
    }
}

/// Made-up appointments for previews, self-tests and the README images.
pub fn sample(key: &str, count: usize, stale: bool, lang: Lang) -> Day {
    let seed = [
        ("", lang.pick("冬の写真展", "Winter photo exhibition")),
        (
            "10:00–10:30",
            lang.pick("駅前で待ち合わせ", "Meet at the station"),
        ),
        (
            "13:00–14:00",
            lang.pick("家族写真の撮影", "Family photo session"),
        ),
        ("18:30–19:30", lang.pick("夕食の予約", "Dinner reservation")),
    ];
    let events = seed
        .iter()
        .cycle()
        .take(count.min(MAX_ROWS))
        .map(|&(time, title)| Event {
            time: time.into(),
            title: title.into(),
            all_day: time.is_empty(),
        })
        .collect();
    let date = parse_date(key).unwrap();
    Day {
        events,
        count,
        stale: stale.then(|| date.with_hms(8, 30, 0).unwrap()),
        ..Day::new(key, date, Availability::Synced)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bridge_exit_scrubs_the_last_index_even_after_a_missed_selection() {
        use windows::Win32::Foundation::{
            ERROR_ALREADY_EXISTS, GetLastError, INVALID_HANDLE_VALUE,
        };
        // A unique private mapping stands in for an open calendar in this test.
        let fixture = format!(
            "Local\\QuixoticTestDays-{}-{}\0",
            std::process::id(),
            OffsetDateTime::now_utc().unix_timestamp_nanos()
        )
        .encode_utf16()
        .collect::<Vec<_>>();
        let output = PCWSTR(fixture.as_ptr());
        unsafe {
            let file = Owned::new(
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    None,
                    PAGE_READWRITE,
                    0,
                    INDEX_SIZE as u32,
                    output,
                )
                .unwrap(),
            );
            assert_ne!(GetLastError(), ERROR_ALREADY_EXISTS);
            let view = MapViewOfFile(*file, FILE_MAP_READ, 0, 0, INDEX_SIZE);
            assert!(!view.Value.is_null());
            let sample = || std::slice::from_raw_parts(view.Value.cast::<u8>(), INDEX_SIZE);
            for missed in [false, true] {
                let mut bridge = CalendarBridge::new(Path::new("events.json"));
                let index = "1797865199\n20261120\n20261221\n20270323\n";
                bridge.publish_index(output, index);
                assert!(sample().starts_with(index.as_bytes()));
                if missed {
                    bridge.sent = None;
                }
                drop(bridge);
                assert!(sample().iter().all(|&b| b == 0));
            }
            UnmapViewOfFile(view).unwrap();
        }
    }

    #[test]
    fn midnight_during_sync_preserves_the_whole_date_range() {
        // Published after midnight with a Dec 21, 23:59:59 local query timestamp.
        let index = "1797865199\n20261120\n20261221\n20270323\n";
        assert_eq!(
            validated_index(index, 1_797_865_201).as_deref(),
            Some(index)
        );
        let shifted = index.replace("1797865199", "1797865201");
        assert!(validated_index(&shifted, 1_797_865_201).is_none());
    }

    #[test]
    fn idle_polling_only_while_calendar_is_closed() {
        let mut bridge = CalendarBridge::new(Path::new("events.json"));
        assert_eq!(bridge.poll_ms(), 150);
        bridge.sent = Some((Instant::now(), ENDPOINTS[0].1));
        assert_eq!(bridge.poll_ms(), 50);
        bridge.sent = None;
        assert_eq!(bridge.poll_ms(), 150);
    }
    #[test]
    fn cache_rechecks_each_second_but_switches_days_immediately() {
        let path = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(format!(
                "quixotic-poll-{}-{}.json",
                std::process::id(),
                OffsetDateTime::now_utc().unix_timestamp_nanos()
            ));
        let mut cache = Cache::default();
        let start = Instant::now();
        let stamp = 1797908400;
        let first = cache.current_day(&path, "20270101", stamp, start).unwrap();
        std::fs::write(
            &path,
            br#"{"updated":1797908400,"days":{"20270101":[{"time":"10:00","title":"A"}]}}"#,
        )
        .unwrap();
        let held = cache
            .current_day(&path, "20270101", stamp, start + Duration::from_millis(999))
            .unwrap();
        assert!(Rc::ptr_eq(&first, &held));
        assert!(held.events.is_empty());
        let next = start + Duration::from_secs(1);
        let synced = cache
            .current_day(&path, "20270101", stamp + 1, next)
            .unwrap();
        assert_eq!(synced.events[0].title, "A");
        std::fs::remove_file(&path).unwrap();
        let changed = cache
            .current_day(&path, "20270111", stamp + 1, next)
            .unwrap();
        assert_eq!(changed.holiday, Some("成人の日"));
        assert!(changed.events.is_empty());
        let returned = cache
            .current_day(&path, "20270101", stamp + 1, next)
            .unwrap();
        assert!(returned.events.is_empty());
    }

    #[test]
    fn missing_invalid_and_replaced_cache_do_not_leave_an_old_day_visible() {
        let root = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(format!(
                "quixotic-agenda-test-{}-{}",
                std::process::id(),
                OffsetDateTime::now_utc().unix_timestamp_nanos()
            ));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("events.json");
        let mut cache = Cache::default();
        let holiday = cache.load_day(&path, "20270101", 1797908400).unwrap();
        assert_eq!(holiday.holiday, Some("元日"));
        assert_eq!(holiday.availability, Availability::Unlinked);
        std::fs::write(root.join("account.dpapi"), b"fixture").unwrap();
        assert_eq!(
            cache
                .load_day(&path, "20261222", 1797908400)
                .unwrap()
                .availability,
            Availability::AwaitingSync
        );
        let fixture = "\u{feff}".to_owned()
            + r#"{"updated":1797908400,"days":{"20261222":[{"time":"終日","title":"予定"}]}}"#;
        std::fs::write(&path, fixture).unwrap();
        let first = cache.load_day(&path, "20261222", 1797908400).unwrap();
        assert_eq!(first.events[0].title, "予定");
        let index = root.join("days.txt");
        std::fs::write(&index, b"1797908400\n20261222\n").unwrap();
        let pending = root.join(".quixotic-pending");
        std::fs::create_dir(&pending).unwrap();
        assert!(read_index(&index, 1797908400).is_none());
        assert_eq!(
            cache.load_day(&path, "20261222", 1797908400).unwrap().count,
            0
        );
        std::fs::remove_dir(pending).unwrap();
        assert!(read_index(&index, 1797908400).is_some());
        assert_eq!(
            cache.load_day(&path, "20261222", 1797908400).unwrap().count,
            1
        );
        std::fs::remove_file(index).unwrap();
        std::fs::write(&path, b"{}").unwrap();
        let invalid = cache.load_day(&path, "20270111", 1797908400).unwrap();
        assert_eq!(invalid.holiday, Some("成人の日"));
        assert_eq!(invalid.availability, Availability::Invalid);
        assert_eq!(invalid.count, 0);
        std::fs::write(&path, br#"{"updated":1797908400,"days":{}}"#).unwrap();
        assert_eq!(
            cache.load_day(&path, "20261222", 1797908400).unwrap().count,
            0
        );
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_file(root.join("account.dpapi")).unwrap();
        let gone = cache.load_day(&path, "20261222", 1797908400).unwrap();
        assert!(gone.events.is_empty());
        assert_eq!(gone.availability, Availability::Unlinked);
        std::fs::remove_dir(&root).unwrap();
    }
    #[test]
    fn heartbeat_must_be_visible_and_fresh() {
        let feed = |visible| {
            format!(
                r#"{{"updated":100,"date":"20261221","left":-455,"top":10,"right":-12,"bottom":532,"visible":{visible}}}{}"#,
                '\0'
            )
        };
        let selected = |flags: &str| {
            let payload = feed(true).replace("\"visible\":true", flags);
            parse_selection(payload.as_bytes(), 102).and_then(Selection::card)
        };
        assert!(selected(r#""visible":true"#).is_none());
        assert!(selected(r#""visible":true,"picked":false"#).is_none());
        assert!(selected(r#""visible":true,"picked":true"#).is_none());
        let cell = r#""visible":true,"picked":true,"cellLeft":-380,"cellTop":168,"cellRight":-320,"cellBottom":222"#;
        let expected = RECT {
            left: -380,
            top: 168,
            right: -320,
            bottom: 222,
        };
        assert_eq!(selected(cell).unwrap().1, expected);
        assert_eq!(
            selected(&format!(r#"{cell},"hover":true"#)).unwrap().1,
            expected
        );
        assert!(selected(&cell.replace("\"picked\":true", "\"picked\":false")).is_none());
        assert!(selected(&cell.replace("-380", "-320")).is_none());
        assert!(selected(&cell.replace("168", "100").replace("222", "90")).is_none());
        assert!(selected(&cell.replace("168", "600").replace("222", "650")).is_none());
        assert!(selected(&cell.replace("cellBottom", "missing")).is_none());
        assert!(selected(r#""visible":false,"picked":true"#).is_none());
        assert!(parse_selection(feed(false).as_bytes(), 100).is_none());
        assert!(parse_selection(feed(true).as_bytes(), 103).is_none());
        assert!(parse_selection(feed(true).as_bytes(), 99).is_none());
        assert!(parse_selection(feed(true).trim_end_matches('\0').as_bytes(), 100).is_none());
        assert!(parse_selection(&[0; 512], 100).is_none());
    }
    #[test]
    fn impossible_dates_are_never_rendered() {
        for d in ["", "20260229", "２０２６", "20251301", "00000101"] {
            assert!(parse_date(d).is_none());
        }
        assert!(parse_date("20240229").is_some());
    }
    #[test]
    fn distinguish_empty_from_outside_range_and_stale() {
        let feed: Agenda = serde_json::from_str(r#"{"updated":1797908400,"days":{"20261222":[{"time":"終日","title":"A\nB"},{"time":"13:00–14:00","title":""}]}}"#).unwrap();
        let day = feed.day("20261222", feed.updated + 901).unwrap();
        assert_eq!(day.heading(Lang::Ja), "2026年12月22日（火）");
        assert_eq!(day.heading(Lang::En), "Tue, December 22, 2026");
        assert_eq!(day.events[0].title, "A B");
        assert_eq!(day.events[1].title_text(Lang::Ja), "（タイトルなし）");
        assert_eq!(day.events[1].title_text(Lang::En), "(No title)");
        assert_eq!(day.stale_text(Lang::En).unwrap(), "Updated  12/22  12:00");
        let empty = feed.day("20261223", feed.updated).unwrap();
        assert_eq!(empty.availability, Availability::Synced);
        assert!(empty.events.is_empty());
        assert_ne!(
            empty.empty_message(Lang::En),
            feed.day("20261223", feed.updated + 901)
                .unwrap()
                .empty_message(Lang::En)
        );
        assert_eq!(
            feed.day("20270601", feed.updated).unwrap().availability,
            Availability::Outside
        );
    }
    #[test]
    fn holiday_and_google_appointments_have_separate_rows() {
        let feed: Agenda = serde_json::from_str(r#"{"updated":1797908400,"days":{"20270111":[{"time":"13:00–14:00","title":"家族写真の撮影"}]}}"#).unwrap();
        let day = feed.day("20270111", feed.updated + 900).unwrap();
        assert_eq!(day.holiday, Some("成人の日"));
        assert_eq!(day.holiday_text(Lang::En), Some("Coming of Age Day"));
        assert_eq!(day.heading(Lang::Ja), "2027年1月11日（月）");
        assert_eq!(day.count_text(Lang::En), "1 event");
        assert_eq!(day.count, 1);
        assert_eq!(day.events[0].title, "家族写真の撮影");
        assert!(day.stale.is_none());
    }
    #[test]
    fn old_and_new_cache_entries_show_the_same_text() {
        let old = r#"{"time":"終日","title":"（タイトルなし）"}"#;
        let new = r#"{"time":"","title":"","allDay":true}"#;
        for json in [old, new] {
            let event = serde_json::from_str::<Event>(json).unwrap().normalized();
            assert_eq!(event.time_text(Lang::Ja), "終日");
            assert_eq!(event.time_text(Lang::En), "All day");
            assert_eq!(event.title_text(Lang::Ja), "（タイトルなし）");
            assert_eq!(event.title_text(Lang::En), "(No title)");
        }
    }
    #[test]
    fn only_valid_index_dates_leave_the_panel() {
        let good = "1797908400\n20261221\n20270111\n";
        assert_eq!(validated_index(good, 1797908400).as_deref(), Some(good));
        assert!(validated_index(good, 1797908300).is_none());
        for bad in [
            "title",
            "20261221 foo",
            "20270230",
            "20270101\0",
            "20260101",
            "20270101\n20261221",
            "20261221\n20261221",
        ] {
            assert!(validated_index(&format!("1797908400\n{bad}\n"), 1797908400).is_none());
        }
    }
}
