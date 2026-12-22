//! Read Twinkle Tray's cached values. Never issue monitor commands or claim
//! hotkeys. Pipe replies have no terminator, so a complete JSON value ends one.
use crate::WM_DISPLAYS;
use serde_json::Value;
use std::{
    io::{self, ErrorKind},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{
            ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, HWND, LPARAM, POINT, RECT,
        },
        Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR},
        Storage::FileSystem::*,
        System::{
            IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED},
            Pipes::GetNamedPipeServerProcessId,
            Threading::CreateEventW,
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_F7, VK_F9, VK_F10, VK_LBUTTON},
            WindowsAndMessaging::{
                GetCursorPos, GetWindowThreadProcessId, PostMessageW, WindowFromPoint,
            },
        },
    },
    core::{BOOL, Owned, w},
};

const LIST: &[u8] = br#"{"type":"list"}"#;
const TIMEOUT: Duration = Duration::from_millis(650);

pub struct Pipe(Owned<HANDLE>);
impl Pipe {
    fn server_pid(&self) -> u32 {
        let mut pid = 0;
        unsafe {
            let _ = GetNamedPipeServerProcessId(*self.0, &mut pid);
        }
        pid
    }
    pub fn connect() -> io::Result<Self> {
        unsafe {
            let h = CreateFileW(
                w!(r"\\.\pipe\twinkle-tray\cmds"),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                None,
            )?;
            Ok(Self(Owned::new(h)))
        }
    }

    fn transfer(&self, data: Option<&mut [u8]>, deadline: Instant) -> io::Result<usize> {
        let pipe = *self.0;
        unsafe {
            let done = Owned::new(CreateEventW(None, true, false, None)?);
            let mut op = OVERLAPPED {
                hEvent: *done,
                ..Default::default()
            };
            let mut n = 0;
            let result = match data {
                Some(buf) => ReadFile(pipe, Some(buf), Some(&mut n), Some(&mut op)),
                None => WriteFile(pipe, Some(LIST), Some(&mut n), Some(&mut op)),
            };
            if let Err(e) = result {
                if e.code() != ERROR_IO_PENDING.to_hresult() {
                    return Err(e.into());
                }
                let wait = deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis() as u32;
                if let Err(e) = GetOverlappedResultEx(pipe, &op, &mut n, wait, false) {
                    // A pending operation still owns its buffer until cancellation completes.
                    let _ = CancelIoEx(pipe, Some(&op));
                    let _ = GetOverlappedResult(pipe, &op, &mut n, true);
                    return Err(e.into());
                }
            }
            Ok(n as usize)
        }
    }

    pub fn list(&self) -> io::Result<Vec<Display>> {
        let deadline = Instant::now() + TIMEOUT;
        if self.transfer(None, deadline)? != LIST.len() {
            return Err(ErrorKind::WriteZero.into());
        }
        let mut reply = Vec::with_capacity(8192);
        let mut buf = [0; 8192];
        while reply.len() < 256 * 1024 && Instant::now() < deadline {
            let n = self.transfer(Some(&mut buf), deadline)?;
            if n == 0 {
                return Err(ErrorKind::UnexpectedEof.into());
            }
            reply.extend_from_slice(&buf[..n]);
            match serde_json::from_slice::<Value>(&reply) {
                Ok(value) => return Ok(on_desktop(parse(&value)?, desktop_positions())),
                Err(e) if e.is_eof() => continue,
                Err(_) => return Err(ErrorKind::InvalidData.into()),
            }
        }
        Err(ErrorKind::TimedOut.into())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Display {
    pub x: i32,
    pub y: i32,
    pub name: String,
    pub brightness: Option<u8>,
    pub contrast: Option<u8>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metric {
    Brightness,
    Contrast,
    Both,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayChange {
    pub displays: Vec<Display>,
    pub metric: Metric,
}

fn percent(v: &Value) -> Option<u8> {
    let level = if v.is_array() {
        let max = v[1].as_f64().unwrap_or(100.);
        if max <= 0. || v[0].as_f64()? > max {
            return None;
        }
        v[0].as_f64()? * 100. / max
    } else {
        v.as_f64()?
    };
    (0.0..=100.).contains(&level).then(|| level.round() as u8)
}

// Use coordinates for ordering, never persist hardware identifiers. Windows
// also lists connected displays for which Twinkle has no DDC/CI support.
fn desktop_positions() -> Vec<(i32, i32)> {
    unsafe extern "system" fn collect(
        _: HMONITOR,
        _: HDC,
        bounds: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        unsafe {
            if let Some(rect) = bounds.as_ref() {
                let list = &mut *(data.0 as *mut Vec<(i32, i32)>);
                list.push((rect.left, rect.top));
            }
        }
        BOOL(1)
    }
    let mut list = Vec::new();
    unsafe {
        if !EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM((&mut list as *mut Vec<(i32, i32)>) as isize),
        )
        .as_bool()
        {
            list.clear();
        }
    }
    list
}

fn on_desktop(mut rows: Vec<Display>, connected: Vec<(i32, i32)>) -> Vec<Display> {
    if !connected.is_empty() {
        rows.retain(|row| connected.contains(&(row.x, row.y)));
        for (x, y) in connected {
            if !rows.iter().any(|row| (row.x, row.y) == (x, y)) {
                rows.push(Display {
                    x,
                    y,
                    name: String::new(),
                    brightness: None,
                    contrast: None,
                });
            }
        }
    }
    rows.sort_by_key(|d| ((d.x, d.y) != (0, 0), d.x, d.y));
    rows.dedup_by_key(|d| (d.x, d.y));
    rows
}

fn display_name(d: &Value) -> String {
    let name = d["name"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .trim_end_matches(['-', ' '])
        .chars()
        .filter(|c| !c.is_control())
        .take(96)
        .collect::<String>();
    let vendor = d["hwid"][1].as_str().and_then(|v| v.get(..3)).unwrap_or("");
    match brand(vendor) {
        Some(brand)
            if !name.is_empty()
                && !name
                    .to_ascii_uppercase()
                    .starts_with(&brand.to_ascii_uppercase()) =>
        {
            format!("{brand} {name}")
        }
        _ => name,
    }
}

// Many monitors report only a model number. Add the brand from the three-letter
// PNP vendor ID when the name does not already start with it.
fn brand(vendor: &str) -> Option<&'static str> {
    Some(match vendor {
        "ACI" | "AUS" => "ASUS",
        "ACR" => "Acer",
        "AOC" => "AOC",
        "BNQ" => "BenQ",
        "DEL" => "Dell",
        "ENC" => "EIZO",
        "GSM" => "LG",
        "HWP" | "HPN" => "HP",
        "IVM" => "iiyama",
        "LEN" => "Lenovo",
        "PHL" => "Philips",
        "SAM" => "Samsung",
        "VSC" => "ViewSonic",
        _ => return None,
    })
}

fn parse(v: &Value) -> io::Result<Vec<Display>> {
    let mut rows: Vec<_> = v
        .as_object()
        .ok_or(ErrorKind::InvalidData)?
        .values()
        .filter_map(|d| {
            if !matches!(
                d["type"].as_str(),
                Some("ddcci" | "wmi" | "studio-display" | "software")
            ) {
                return None;
            }
            let pos = &d["bounds"]["position"];
            Some(Display {
                x: pos["x"].as_i64()?.try_into().ok()?,
                y: pos["y"].as_i64()?.try_into().ok()?,
                name: display_name(d),
                brightness: percent(&d["brightness"]),
                contrast: percent(&d["features"]["0x12"])
                    .or_else(|| percent(&d["features"]["contrast"])),
            })
        })
        .collect();
    // Twinkle IDs can change at reconnect. Number the primary first, then in desktop order.
    rows.sort_by_key(|d| ((d.x, d.y) != (0, 0), d.x, d.y));
    Ok(rows)
}

fn change(previous: &[Display], next: &[Display]) -> Option<DisplayChange> {
    if previous.len() != next.len()
        || previous
            .iter()
            .zip(next)
            .any(|(a, b)| (a.x, a.y, &a.name) != (b.x, b.y, &b.name))
    {
        return None;
    }
    let brightness = previous
        .iter()
        .zip(next)
        .any(|(a, b)| matches!((a.brightness, b.brightness), (Some(x),Some(y)) if x != y));
    let contrast = previous
        .iter()
        .zip(next)
        .any(|(a, b)| matches!((a.contrast, b.contrast), (Some(x), Some(y)) if x != y));
    let metric = match (brightness, contrast) {
        (true, true) => Metric::Both,
        (true, false) => Metric::Brightness,
        (false, true) => Metric::Contrast,
        _ => return None,
    };
    Some(DisplayChange {
        displays: next.to_vec(),
        metric,
    })
}

// A short series of reads catches a deferred DDC result in Twinkle's cache.
// No timer keeps issuing list requests after the interaction ends.
#[derive(Default)]
struct Burst {
    held: bool,
    due: Option<Instant>,
    step: usize,
}

impl Burst {
    fn sample(&mut self, now: Instant, held: bool) -> bool {
        if held != self.held {
            self.held = held;
            self.step = 0;
            if held || self.due.is_none() {
                self.due = Some(now + Duration::from_millis(65));
            }
        }
        if self.due.is_none_or(|due| now < due) {
            return false;
        }
        self.due = if held {
            Some(now + Duration::from_millis(140))
        } else {
            let delay = [150, 350, 800].get(self.step).copied();
            self.step += 1;
            delay.map(|ms| now + Duration::from_millis(ms))
        };
        true
    }
}

fn interacting(pid: u32, dragging: &mut bool) -> bool {
    // Check only the state of three function keys. No input hooks, hotkey
    // registration, text input or keyboard history.
    unsafe {
        if GetAsyncKeyState(VK_LBUTTON.0.into()) >= 0 {
            *dragging = false;
        } else if !*dragging && pid != 0 {
            let mut point = POINT::default();
            if GetCursorPos(&mut point).is_ok() {
                let mut owner = 0;
                GetWindowThreadProcessId(WindowFromPoint(point), Some(&mut owner));
                *dragging = owner == pid;
            }
        }
        *dragging
            || [VK_F7, VK_F9, VK_F10]
                .iter()
                .any(|key| GetAsyncKeyState(key.0.into()) < 0)
    }
}

enum Control {
    Stop,
    Rescan,
}
pub struct Watcher {
    control: Sender<Control>,
    pub updates: Receiver<DisplayChange>,
    worker: Option<JoinHandle<()>>,
}

impl Watcher {
    pub fn rescan(&self) {
        let _ = self.control.send(Control::Rescan);
    }

    pub fn start(hwnd: HWND) -> io::Result<Self> {
        let hwnd = hwnd.0 as isize;
        let (control, commands) = mpsc::channel();
        let (tx, updates) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("twinkle".into())
            .spawn(move || {
                let mut pipe = None;
                let mut previous = Vec::new();
                let mut pid = 0;
                let mut dragging = false;
                let mut burst = Burst::default();
                let mut reconnect = Instant::now();
                let mut rescan = None;
                // A file timestamp covers tray-wheel and external changes.
                // Never read values here, as this file includes unplugged displays.
                let cache = std::env::var_os("APPDATA")
                    .map(|p| std::path::PathBuf::from(p).join(r"twinkle-tray\known-displays.json"));
                let stamp = || cache.as_ref()?.metadata().ok()?.modified().ok();
                let mut saved = stamp();
                let mut check_file = Instant::now();
                loop {
                    let now = Instant::now();
                    let mut read = burst.sample(now, interacting(pid, &mut dragging));
                    if now >= check_file {
                        check_file = now + Duration::from_secs(1);
                        let next = stamp();
                        read |= next.is_some() && next != saved;
                        saved = next;
                    }
                    if rescan.is_some_and(|due| now >= due) {
                        previous.clear();
                        rescan = None;
                        read = true;
                    }
                    if pipe.is_none() && (read || now >= reconnect) {
                        reconnect = now + Duration::from_secs(3);
                        pipe = Pipe::connect().ok();
                        pid = pipe.as_ref().map_or(0, Pipe::server_pid);
                        read = pipe.is_some();
                    }
                    if read && let Some(active) = pipe.as_ref() {
                        match active.list().ok() {
                            Some(rows) => {
                                if let Some(delta) = change(&previous, &rows) {
                                    if tx.send(delta).is_err() {
                                        break;
                                    }
                                    unsafe {
                                        if PostMessageW(
                                            Some(HWND(hwnd as _)),
                                            WM_DISPLAYS,
                                            Default::default(),
                                            Default::default(),
                                        )
                                        .is_err()
                                        {
                                            break;
                                        }
                                    }
                                }
                                previous = rows;
                            }
                            None => {
                                pipe = None;
                                pid = 0;
                                reconnect = now + Duration::from_millis(120);
                            }
                        }
                    }
                    match commands.recv_timeout(Duration::from_millis(30)) {
                        Ok(Control::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                        Ok(Control::Rescan) => {
                            rescan = Some(Instant::now() + Duration::from_millis(700))
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                }
            })?;
        Ok(Self {
            control,
            updates,
            worker: Some(worker),
        })
    }
}
impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.control.send(Control::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn both_twinkle_formats_and_order() {
        let rows = parse(&json!({
            "a":{"type":"ddcci","brightness":7,"features":{"0x12":80},"bounds":{"position":{"x":2560,"y":173}}},
            "z":{"type":"ddcci","brightness":13,"features":{"0x12":[120,200]},"bounds":{"position":{"x":0,"y":0}}},
            "old":{"type":"none"}
        })).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].x, rows[0].contrast, rows[1].contrast),
            (0, Some(60), Some(80))
        );
        assert_eq!(percent(&json!(-1)), None);
        assert_eq!(percent(&json!([10, 0])), None);
        assert_eq!(percent(&json!(109)), None);
        assert_eq!(percent(&json!(0)), Some(0));
        assert_eq!(percent(&json!([0, 100])), Some(0));
    }
    #[test]
    fn ignore_baseline_and_hotplug_and_combine_simultaneous_changes() {
        let old = [Display {
            x: 0,
            y: 0,
            name: "Display A".into(),
            brightness: Some(70),
            contrast: Some(65),
        }];
        assert!(change(&[], &old).is_none());
        assert!(change(&old, &old).is_none());
        let mut new = old.clone();
        new[0].contrast = Some(0);
        assert_eq!(change(&old, &new).unwrap().metric, Metric::Contrast);
        new[0].brightness = Some(0);
        assert_eq!(change(&old, &new).unwrap().metric, Metric::Both);
        new[0].contrast = Some(65);
        assert_eq!(change(&old, &new).unwrap().metric, Metric::Brightness);
        new[0].x = -1920;
        assert!(change(&old, &new).is_none());
    }

    #[test]
    fn labels_and_values_survive_a_missing_metric_and_disconnected_rows_are_excluded() {
        let rows = parse(&json!({
            "a":{"name":"X100-","hwid":["DISPLAY","AOC0001"],"type":"ddcci","brightness":0,"bounds":{"position":{"x":2560,"y":183}}},
            "b":{"name":"LG X200","hwid":["DISPLAY","GSM0001"],"type":"ddcci","brightness":10,"features":{"0x12":[60,100]},"bounds":{"position":{"x":0,"y":0}}},
            "c":{"name":"removed","type":"wmi","brightness":99,"bounds":{"position":{"x":1920,"y":0}}}
        })).unwrap();
        let mut rows = on_desktop(rows, vec![(2560, 183), (0, 0)]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "LG X200");
        assert_eq!(rows[1].name, "AOC X100");
        assert_eq!(rows[1].brightness, Some(0));
        assert_eq!(rows[1].contrast, None);
        let old = rows.clone();
        rows[1].contrast = Some(75);
        assert!(change(&old, &rows).is_none());
        rows[0].contrast = Some(70);
        let update = change(&old, &rows).unwrap();
        assert_eq!(update.displays.len(), 2);
        assert_eq!(update.metric, Metric::Contrast);
        let extra = on_desktop(rows, vec![(0, 0), (-1920, 0), (2560, 183)]);
        assert_eq!(extra[1].brightness, None);
    }
    #[test]
    fn burst_ends_without_background_queries() {
        let mut burst = Burst::default();
        let start = Instant::now();
        let mut query = |ms, held| burst.sample(start + Duration::from_millis(ms), held);
        assert!(!query(0, false));
        assert!(!query(30, true));
        assert!(!query(60, false));
        assert!(query(100, false));
        assert!(!query(110, false));
        assert!(query(250, false));
        assert!(query(600, false));
        assert!(query(1400, false));
        assert!(!query(60_000, false));
        assert!(!query(61_000, true));
        assert!(query(61_100, true));
        assert!(!query(61_190, true));
        assert!(query(61_250, true));
    }
}
