//! Rainmeter plugin that supplies file transfer progress, the current media
//! session and disk usage changes to the Activity and Drives skins.
#![allow(non_snake_case)]
mod drives;
use std::{
    ffi::c_void,
    ptr::null,
    sync::{Arc, Mutex, OnceLock, mpsc},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
};
type Ptr = *mut c_void;
#[link(name = "Rainmeter", kind = "raw-dylib")]
unsafe extern "system" {
    fn RmReadString(rm: Ptr, key: *const u16, def: *const u16, replace: i32) -> *const u16;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn get_option(rm: Ptr, key: &str) -> String {
    unsafe {
        let ptr = RmReadString(rm, wide(key).as_ptr(), wide("").as_ptr(), 1);
        if ptr.is_null() {
            return String::new();
        }
        let mut n = 0;
        while n < 128 && *ptr.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, n))
    }
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenMutexW(access: u32, inherit: i32, name: *const u16) -> Ptr;
    fn WaitForSingleObject(h: Ptr, millis: u32) -> u32;
    fn ReleaseMutex(h: Ptr) -> i32;
    fn OpenFileMappingW(access: u32, inherit: i32, name: *const u16) -> Ptr;
    fn MapViewOfFile(h: Ptr, access: u32, hi: u32, lo: u32, len: usize) -> *const u8;
    fn UnmapViewOfFile(p: *const u8) -> i32;
    fn CloseHandle(h: Ptr) -> i32;
    fn GetUserDefaultUILanguage() -> u16;
}
struct Text {
    running: &'static str,
    paused: &'static str,
    error: &'static str,
    inner: &'static str,
    items: &'static str,
    remaining: &'static str,
}
static JAPANESE: Text = Text {
    running: "転送中",
    paused: "一時停止",
    error: "エラー",
    inner: "内側",
    items: "{} 件",
    remaining: "残り {}",
};
static ENGLISH: Text = Text {
    running: "Copying",
    paused: "Paused",
    error: "Error",
    inner: "Inner",
    items: "{} jobs",
    remaining: "{} left",
};
fn text() -> &'static Text {
    static CURRENT: OnceLock<&Text> = OnceLock::new();
    CURRENT.get_or_init(|| {
        const LANG_JAPANESE: u16 = 0x11;
        // Fixed at build time for the images in the README.
        let japanese = match option_env!("QUIXOTIC_LANGUAGE") {
            Some(language) => language == "ja",
            None => (unsafe { GetUserDefaultUILanguage() } & 0x3ff) == LANG_JAPANESE,
        };
        if japanese { &JAPANESE } else { &ENGLISH }
    })
}
#[derive(Default, Clone)]
struct Second {
    percent: f64,
    kind: u8,
    caption: String,
}
fn transfer_state(state: &str, text: &Text) -> Option<(&'static str, u8)> {
    match state {
        "running" => Some((text.running, 1)),
        "paused" => Some((text.paused, 2)),
        "error" => Some((text.error, 3)),
        _ => None,
    }
}
fn second_progress(v: &serde_json::Value, text: &Text) -> Option<Second> {
    if v["count"].as_i64()? < 2 {
        return None;
    }
    let second = &v["second"];
    let percent = second["percent"].as_f64()?;
    if !(0.0..=100.0).contains(&percent) {
        return None;
    }
    let (label, kind) = transfer_state(second["state"].as_str()?, text)?;
    Some(Second {
        percent,
        // Unknown fields fall back to the primary percentage (0..100). The skin
        // accepts only 101..103 so it can never mirror the outer ring.
        kind: 100 + kind,
        caption: format!("{}  {percent:.0}%  {label}", text.inner),
    })
}
#[derive(Default, Clone)]
struct Info {
    active: bool,
    caption: String,
    sub: String,
    percent: f64,
    kind: u8,
    second: Second,
}
fn progress(data: &[u8], now: i64, text: &Text) -> Option<Info> {
    let v: serde_json::Value = serde_json::from_slice(data).ok()?;
    if !v["active"].as_bool()? || (v["updated"].as_i64()?.abs_diff(now) > 3) {
        return None;
    }
    let p = v["percent"].as_f64().unwrap_or(-1.).clamp(-1., 100.);
    let (label, kind) = v["state"]
        .as_str()
        .and_then(|state| transfer_state(state, text))
        .unwrap_or((text.running, 1));
    let n = v["count"].as_i64().unwrap_or(1);
    let secs = v["remainingSec"].as_i64().unwrap_or(-1);
    let speed = v["speedBps"].as_f64().unwrap_or(-1.);
    let mut sub = vec![];
    if n > 1 {
        sub.push(text.items.replace("{}", &n.to_string()));
    }
    if speed > 0. && secs < 0 && n <= 1 {
        sub.push(format!("{:.1} MB/s", speed / 1e6));
    }
    if secs >= 0 {
        let time = format!("{}:{:02}", secs / 60, secs % 60);
        sub.push(text.remaining.replace("{}", &time));
    }
    Some(Info {
        active: true,
        caption: if p >= 0. {
            format!("{p:.0}%")
        } else {
            "…".into()
        },
        sub: if sub.is_empty() {
            label.into()
        } else {
            format!("{label}  {}", sub.join("  "))
        },
        percent: p.max(0.),
        kind,
        second: second_progress(&v, text).unwrap_or_default(),
    })
}
// Capture.ps1 builds with another name so that sample data stays private to it.
const PROGRESS: &str = match option_env!("QUIXOTIC_PROGRESS_NAME") {
    Some(name) => name,
    None => r"Local\QuixoticProgress-v1",
};

// Only replace the snapshot when the publisher isn't writing. A timeout
// reuses the last bytes, still subject to the original timestamp check.
fn copy_snapshot(name: &str, data: &mut [u8; 1024]) {
    const SYNC_AND_RELEASE: u32 = 0x0010_0001;
    const WAIT_ABANDONED: u32 = 0x80;
    const WAIT_TIMEOUT: u32 = 258;
    unsafe {
        let mutex = OpenMutexW(
            SYNC_AND_RELEASE,
            0,
            wide(&format!("{name}-Writers")).as_ptr(),
        );
        if mutex.is_null() {
            data[0] = 0;
            return;
        }
        let result = WaitForSingleObject(mutex, 2);
        match result {
            0 => {
                let h = OpenFileMappingW(4, 0, wide(name).as_ptr());
                data[0] = 0;
                if !h.is_null() {
                    let p = MapViewOfFile(h, 4, 0, 0, data.len());
                    CloseHandle(h);
                    if !p.is_null() {
                        std::ptr::copy_nonoverlapping(p, data.as_mut_ptr(), data.len());
                        UnmapViewOfFile(p);
                    }
                }
                ReleaseMutex(mutex);
            }
            WAIT_ABANDONED => {
                data[0] = 0;
                ReleaseMutex(mutex);
            }
            WAIT_TIMEOUT => {}
            _ => data[0] = 0,
        }
        CloseHandle(mutex);
    }
}

fn copy_info(data: &mut [u8; 1024]) -> Option<Info> {
    copy_snapshot(PROGRESS, data);
    progress(
        &data[..data.iter().position(|b| *b == 0)?],
        SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64,
        text(),
    )
}
fn now_playing(m: &Manager) -> windows::core::Result<Info> {
    let s = m.GetCurrentSession()?;
    if s.GetPlaybackInfo()?.PlaybackStatus()? != Playback::Playing {
        return Ok(Info::default());
    }
    let meta = s.TryGetMediaPropertiesAsync()?.join()?;
    let title = meta.Title()?.to_string_lossy();
    if title.trim().is_empty() {
        return Ok(Info::default());
    }
    let artist = meta
        .Artist()
        .map(|a| a.to_string_lossy())
        .unwrap_or_default();
    let mut ratio = 0.;
    let mut time = String::new();
    if let Ok(t) = s.GetTimelineProperties() {
        let start = t.StartTime()?.Duration;
        let len = t.EndTime()?.Duration - start;
        let pos = (t.Position()?.Duration - start).max(0);
        if len > 0 {
            ratio = (100. * pos as f64 / len as f64).clamp(0., 100.);
            time = format!("  {}:{:02}", pos / 600000000, pos / 10000000 % 60);
        }
    }
    let safe = |text: String| {
        text.chars()
            .filter(|c| !c.is_control())
            .take(80)
            .collect::<String>()
    };
    Ok(Info {
        active: true,
        caption: safe(title),
        sub: format!("{}{}", safe(artist), time),
        percent: ratio,
        kind: 4,
        second: Second::default(),
    })
}
struct Feed {
    data: Arc<Mutex<Info>>,
    frame: Info,
    tx: mpsc::Sender<()>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Feed {
    // Rainmeter updates Activity.ini in declaration order. Capture both rings
    // and all text at the first measure; the worker may publish at any time.
    fn frame_for(&mut self, field: &str) -> &Info {
        if field == "Percent" {
            self.frame = self.data.lock().map(|s| s.clone()).unwrap_or_default();
        }
        &self.frame
    }
    fn new() -> Self {
        let data = Arc::new(Mutex::new(Info::default()));
        let copy = data.clone();
        let (tx, rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            let initialized = unsafe {
                windows::Win32::System::WinRT::RoInitialize(
                    windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
                )
            }
            .is_ok();
            {
                let mut media = None;
                let mut next = std::time::Instant::now();
                let mut music = Info::default();
                let mut snapshot = [0; 1024];
                loop {
                    let value = if let Some(v) = copy_info(&mut snapshot) {
                        v
                    } else {
                        if std::time::Instant::now() >= next {
                            if initialized && media.is_none() {
                                media = Manager::RequestAsync().and_then(|r| r.join()).ok();
                            }
                            music = media
                                .as_ref()
                                .and_then(|m| now_playing(m).ok())
                                .unwrap_or_default();
                            next = std::time::Instant::now()
                                + Duration::from_millis(if media.is_some() { 1200 } else { 15000 });
                        }
                        music.clone()
                    };
                    if let Ok(mut guard) = copy.lock() {
                        *guard = value
                    }
                    if !matches!(
                        rx.recv_timeout(Duration::from_millis(500)),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
            }
            if initialized {
                unsafe { windows::Win32::System::WinRT::RoUninitialize() }
            }
        });
        Self {
            data,
            frame: Info::default(),
            tx,
            worker: Some(worker),
        }
    }
}
impl Drop for Feed {
    fn drop(&mut self) {
        let _ = self.tx.send(());
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
// Rainmeter calls measure callbacks on its UI thread. The last listener closes
// the media worker before the plugin DLL can be unloaded.
thread_local! {static FEED:std::cell::RefCell<Option<(usize,Feed)>>=const{std::cell::RefCell::new(None)};}
struct Measure {
    key: String,
    rm: Ptr,
    drive: Option<drives::Gauge>,
    text: Vec<u16>,
}
/// # Safety
/// Rainmeter supplies a writable pointer for one instance and a valid measure
/// context which stays alive through Finalize. Callbacks run on its UI thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Initialize(data: *mut Ptr, rm: Ptr) {
    let key = get_option(rm, "Field");
    let drive = if key == "DriveDelta" {
        drives::Gauge::new(
            &get_option(rm, "DriveLetter"),
            &get_option(rm, "GrowthColor"),
        )
    } else {
        None
    };
    if key != "DriveDelta" {
        FEED.with(|f| f.borrow_mut().get_or_insert_with(|| (0, Feed::new())).0 += 1);
    }
    let m = Measure {
        key,
        rm,
        drive,
        text: vec![0],
    };
    unsafe { *data = Box::into_raw(Box::new(m)).cast() }
}
#[unsafe(no_mangle)]
pub extern "C" fn Reload(_: Ptr, _: Ptr, _: *mut f64) {}
/// # Safety
/// The caller must exclusively own a live instance returned by Initialize.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Update(data: Ptr) -> f64 {
    let m = unsafe { &mut *data.cast::<Measure>() };
    if m.key == "DriveDelta" {
        let Some(gauge) = &mut m.drive else {
            return -20.;
        };
        let (tick, shape) = gauge.update(m.rm);
        m.text = wide(&shape);
        return tick;
    }
    FEED.with(|f| {
        let mut slot = f.borrow_mut();
        let Some((_, feed)) = slot.as_mut() else {
            return 0.;
        };
        let s = feed.frame_for(&m.key);
        match m.key.as_str() {
            "Caption" => m.text = wide(&s.caption),
            "Sub" => m.text = wide(&s.sub),
            "Kind" => return s.kind as f64,
            "SecondPercent" => return s.second.percent,
            "SecondKind" => return s.second.kind as f64,
            "SecondCaption" => m.text = wide(&s.second.caption),
            "Visible" => return s.active as u8 as f64,
            _ => return s.percent,
        }
        0.
    })
}
/// # Safety
/// Use a live instance on the UI thread. The returned UTF-16 string, if any,
/// is borrowed until the next Update or Finalize of this measure.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn GetString(data: Ptr) -> *const u16 {
    let m = unsafe { &*data.cast::<Measure>() };
    if matches!(
        m.key.as_str(),
        "Caption" | "Sub" | "SecondCaption" | "DriveDelta"
    ) {
        m.text.as_ptr()
    } else {
        null()
    }
}
/// # Safety
/// Pass the instance allocated by Initialize exactly once, after the final use
/// of its data, on the same thread that ran Initialize.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Finalize(data: Ptr) {
    let m = unsafe { Box::from_raw(data.cast::<Measure>()) };
    if m.key != "DriveDelta" {
        FEED.with(|f| {
            let mut v = f.borrow_mut();
            if let Some((refcount, _)) = v.as_mut() {
                *refcount -= 1;
                if *refcount == 0 {
                    v.take();
                }
            }
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;
    #[test]
    fn writer_contention_keeps_only_fresh_snapshots() {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateMutexW(sa: Ptr, owned: i32, name: *const u16) -> Ptr;
            fn CreateFileMappingW(
                h: Ptr,
                sa: Ptr,
                protect: u32,
                hi: u32,
                size: u32,
                name: *const u16,
            ) -> Ptr;
        }
        let name = format!(
            r"Local\Quixotic-Test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let current = br#"{"active":true,"percent":42,"updated":100,"count":2,"second":{"percent":80,"state":"paused"}}"#;
        let mut data = [0; 1024];
        unsafe {
            let mutex = CreateMutexW(null_mut(), 0, wide(&format!("{name}-Writers")).as_ptr());
            assert!(!mutex.is_null());
            let h =
                CreateFileMappingW(-1isize as Ptr, null_mut(), 4, 0, 1024, wide(&name).as_ptr());
            assert!(!h.is_null());
            let p = MapViewOfFile(h, 2, 0, 0, 1024).cast_mut();
            assert!(!p.is_null());
            std::ptr::copy_nonoverlapping(current.as_ptr(), p, current.len());
            copy_snapshot(&name, &mut data);
            assert_eq!(
                progress(&data[..current.len()], 100, &ENGLISH)
                    .unwrap()
                    .second
                    .kind,
                102
            );
            assert_eq!(WaitForSingleObject(mutex, 100), 0);
            *p = 0;
            thread::scope(|s| {
                s.spawn(|| copy_snapshot(&name, &mut data));
            });
            assert_eq!(&data[..current.len()], current);
            assert!(progress(&data[..current.len()], 104, &ENGLISH).is_none());
            ReleaseMutex(mutex);
            copy_snapshot(&name, &mut data);
            assert_eq!(data[0], 0);
            UnmapViewOfFile(p);
            CloseHandle(h);
            CloseHandle(mutex);
            data[0] = b'{';
            copy_snapshot(&name, &mut data);
            assert_eq!(data[0], 0);
        }
    }
    #[test]
    fn visibility() {
        let data=br#"{"active":true,"percent":54.6,"count":2,"state":"paused","updated":60,"remainingSec":140}"#;
        let p = progress(data, 61, &JAPANESE).unwrap();
        assert_eq!(p.caption, "55%");
        assert_eq!(p.kind, 2);
        assert!(p.sub.contains("2:20"));
        assert_eq!(p.second.kind, 0); // no details for the second transfer
        assert!(progress(data, 64, &JAPANESE).is_none());
        assert!(progress(b"{}", 0, &JAPANESE).is_none());
    }
    #[test]
    fn activity_reads_one_snapshot_per_update() {
        let bytes = include_bytes!("../Skins/Quixotic/Activity/Activity.ini");
        assert!(bytes.starts_with(&[0xff, 0xfe]));
        let units: Vec<_> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        let skin = String::from_utf16(&units).unwrap();
        let fields: Vec<_> = skin
            .lines()
            .filter_map(|line| line.strip_prefix("Field="))
            .collect();
        assert_eq!(fields.first(), Some(&"Percent"));
        assert!(fields.contains(&"SecondKind"));
        let both = br#"{"active":true,"updated":60,"percent":80,"count":2,"state":"running","second":{"state":"paused","percent":42}}"#;
        let data = Arc::new(Mutex::new(progress(both, 60, &JAPANESE).unwrap()));
        let mut feed = Feed {
            data: data.clone(),
            frame: Info::default(),
            tx: mpsc::channel().0,
            worker: None,
        };
        assert_eq!(feed.frame_for(fields[0]).percent, 80.);
        // Simulate the worker switching to music between two Rainmeter calls.
        *data.lock().unwrap() = Info {
            active: true,
            kind: 4,
            caption: "Title".into(),
            percent: 10.,
            ..Info::default()
        };
        for field in &fields[1..] {
            let same = feed.frame_for(field);
            assert_eq!(same.caption, "80%");
            assert_eq!(same.second.kind, 102);
            assert_eq!(same.second.percent, 42.);
        }
        let next = feed.frame_for(fields[0]);
        assert_eq!((next.kind, next.percent, next.second.kind), (4, 10., 0));
        assert_eq!(feed.frame_for("Caption").caption, "Title");
    }
    #[test]
    fn transfers_keep_individual_progress_and_state() {
        for (outer, outer_kind, inner, inner_kind, label) in [
            ("running", 1, "running", 101, "転送中"),
            ("running", 1, "paused", 102, "一時停止"),
            ("running", 1, "error", 103, "エラー"),
            ("paused", 2, "running", 101, "転送中"),
            ("error", 3, "paused", 102, "一時停止"),
        ] {
            let data = serde_json::json!({
                "updated": 100, "active": true, "count": 3,
                "state": outer, "percent": 80,
                "second": {"percent": 42, "state": inner}
            });
            let body = data.to_string();
            let p = progress(body.as_bytes(), 103, &JAPANESE).unwrap();
            assert_eq!(p.caption, "80%");
            assert_eq!(p.kind, outer_kind);
            assert!(p.sub.contains("3 件"));
            assert_eq!(p.second.percent, 42.);
            assert_eq!(p.second.kind, inner_kind);
            assert_eq!(p.second.caption, format!("内側  42%  {label}"));
            assert!(progress(body.as_bytes(), 104, &JAPANESE).is_none());
        }
    }
    #[test]
    fn malformed_or_inactive_second_cannot_hide_the_primary() {
        let mut data = serde_json::json!({
            "updated": 100, "active": true, "count": 2,
            "state": "running", "percent": 12, "remainingSec": 60,
        });
        for second in [
            serde_json::json!(null),
            serde_json::json!({"percent": 90}),
            serde_json::json!({"state": "paused"}),
            serde_json::json!({"percent": -1, "state": "running"}),
            serde_json::json!({"percent": 101, "state": "running"}),
            serde_json::json!({"percent": 99, "state": "unexpected"}),
        ] {
            data["second"] = second;
            let p = progress(data.to_string().as_bytes(), 100, &JAPANESE).unwrap();
            assert_eq!(p.sub, "転送中  2 件  残り 1:00");
            assert_eq!(p.second.kind, 0);
            assert!(p.second.caption.is_empty());
        }
        data["second"] = serde_json::json!({"percent": 0, "state": "running"});
        let read = |v: &serde_json::Value| progress(v.to_string().as_bytes(), 100, &JAPANESE);
        assert_eq!(read(&data).unwrap().second.kind, 101);
        data["count"] = 1.into();
        assert_eq!(read(&data).unwrap().second.kind, 0);
        data["active"] = false.into();
        assert!(read(&data).is_none());
    }
    #[test]
    fn captions_follow_the_language() {
        let data = br#"{"active":true,"updated":9,"percent":5,"count":2,"state":"running","remainingSec":65,"second":{"state":"paused","percent":42}}"#;
        let p = progress(data, 9, &ENGLISH).unwrap();
        assert_eq!(p.sub, "Copying  2 jobs  1:05 left");
        assert_eq!(p.second.caption, "Inner  42%  Paused");
        let p = progress(data, 9, &JAPANESE).unwrap();
        assert_eq!(p.sub, "転送中  2 件  残り 1:05");
    }
}
