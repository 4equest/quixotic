#![windows_subsystem = "windows"]
mod audio;
mod lang;
mod render;
mod twinkle;

use audio::{Audio, Volume};
use lang::Lang;
use render::Renderer;
use std::{
    process::ExitCode,
    time::{Duration, Instant},
};
use twinkle::{Display, DisplayChange, Metric, Pipe, Watcher};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
            LibraryLoader::GetModuleHandleW,
            Threading::{CreateEventW, CreateMutexW, ResetEvent},
        },
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::{Error, Owned, PCWSTR, w},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const CLASS: PCWSTR = w!("QuixoticOsdWindow");
const DEMO: PCWSTR = w!("QuixoticOsdPreview");
const READY: PCWSTR = w!(r"Local\QuixoticOsdReady");
const WM_AUDIO: u32 = WM_APP + 1;
const WM_DEVICE: u32 = WM_APP + 2;
const WM_DISPLAYS: u32 = WM_APP + 3;
const WM_EXIT: u32 = WM_APP + 4;
const WM_RESCAN: u32 = WM_APP + 5;
const HEALTH: usize = 1;
const VISIBLE: usize = 2;
const DURATION: Duration = Duration::from_millis(1500);
const SAMPLES: [&str; 5] = ["volume", "mute", "brightness", "contrast", "monitors"];

enum Card {
    Volume(Volume),
    Screens(DisplayChange),
}
// Made-up devices for previews, self-tests and the README images.
fn sample(mode: &str, lang: Lang) -> Result<Card> {
    Ok(match mode {
        "volume" | "mute" => Card::Volume(Volume {
            level: 42,
            muted: mode == "mute",
            name: lang
                .pick(
                    "スピーカー (High Definition Audio)",
                    "Speakers (High Definition Audio)",
                )
                .into(),
        }),
        "brightness" | "contrast" | "monitors" => Card::Screens(DisplayChange {
            displays: vec![
                Display {
                    x: 0,
                    y: 0,
                    name: "Display A".into(),
                    brightness: Some(72),
                    contrast: Some(60),
                },
                Display {
                    x: 2560,
                    y: 173,
                    name: "Display B".into(),
                    brightness: Some(0),
                    contrast: Some(80),
                },
            ],
            metric: match mode {
                "brightness" => Metric::Brightness,
                "contrast" => Metric::Contrast,
                _ => Metric::Both,
            },
        }),
        _ => return Err("expected volume, mute, brightness, contrast or monitors".into()),
    })
}

struct Ready(Owned<HANDLE>);
impl Ready {
    fn new() -> Result<Self> {
        unsafe {
            let event = Owned::new(CreateEventW(None, true, true, READY)?);
            // A reader may already hold the event open in its nonsignaled state.
            windows::Win32::System::Threading::SetEvent(*event)?;
            Ok(Self(event))
        }
    }
}
impl Drop for Ready {
    fn drop(&mut self) {
        unsafe {
            let _ = ResetEvent(*self.0);
        }
    }
}

struct Window(HWND);
impl Window {
    fn new(class: PCWSTR) -> Result<Self> {
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None)?.0);
            let wc = WNDCLASSW {
                hInstance: instance,
                lpszClassName: class,
                lpfnWndProc: Some(window_proc),
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 {
                return Err(Error::from_thread().into());
            }
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                class,
                w!("Quixotic OSD"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )?;
            Ok(Self(hwnd))
        }
    }
    fn timer(&self, id: usize, ms: u32) -> Result<()> {
        if unsafe { SetTimer(Some(self.0), id, ms, None) } == 0 {
            return Err("SetTimer failed".into());
        }
        Ok(())
    }
    fn hide(&self) {
        unsafe {
            let _ = KillTimer(Some(self.0), VISIBLE);
            let _ = ShowWindow(self.0, SW_HIDE);
        }
    }
    fn show(&self, renderer: &Renderer, card: &Card) -> Result<Option<(Screen, Instant)>> {
        let screen = Screen::active()?;
        if screen.fullscreen {
            self.hide();
            return Ok(None);
        }
        let image = renderer.render(
            card,
            screen.card_dpi(card),
            (screen.bounds.left, screen.bounds.top),
        )?;
        image.upload(self.0, screen.position(image.size))?;
        unsafe {
            SetWindowPos(
                self.0,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
        }
        self.timer(VISIBLE, 75)?;
        Ok(Some((screen, Instant::now() + DURATION)))
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_DISPLAYCHANGE => {
                let _ = PostMessageW(Some(hwnd), WM_RESCAN, WPARAM(0), LPARAM(0));
                LRESULT(0)
            }
            WM_CLOSE | WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

#[derive(PartialEq, Debug)]
struct Screen {
    bounds: RECT,
    work: RECT,
    dpi: u32,
    fullscreen: bool,
}
impl Screen {
    fn active() -> Result<Self> {
        unsafe {
            let foreground = GetForegroundWindow();
            let monitor = if foreground.is_invalid() {
                let mut cursor = POINT::default();
                let _ = GetCursorPos(&mut cursor);
                MonitorFromPoint(cursor, MONITOR_DEFAULTTOPRIMARY)
            } else {
                MonitorFromWindow(foreground, MONITOR_DEFAULTTONEAREST)
            };
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(monitor, &mut info).ok()?;
            let mut dpi = 0;
            let mut y = 0;
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut y)?;
            let mut cls = [0; 96];
            let n = GetClassNameW(foreground, &mut cls);
            let class = String::from_utf16_lossy(&cls[..n as usize]);
            let mut rect = RECT::default();
            let fullscreen = !matches!(
                class.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) && GetWindowRect(foreground, &mut rect).is_ok()
                && covers_screen(rect, info.rcMonitor, IsZoomed(foreground).as_bool());
            Ok(Self {
                bounds: info.rcMonitor,
                work: info.rcWork,
                dpi,
                fullscreen,
            })
        }
    }

    fn card_dpi(&self, card: &Card) -> u32 {
        let (width, height) = render::dimensions(card);
        let available_x = (self.work.right - self.work.left - 16).max(1) as f32;
        let available_y =
            (self.work.bottom - self.work.top - 8).max(1) as f32 - self.dpi as f32 * 28. / 96.;
        let fit = (available_x / width).min(available_y / height);
        self.dpi.min((96. * fit).floor().max(1.) as u32)
    }

    fn position(&self, size: SIZE) -> POINT {
        POINT {
            x: self.work.left + (self.work.right - self.work.left - size.cx) / 2,
            y: (self.work.bottom - size.cy - ((self.dpi * 28 + 48) / 96) as i32).max(self.work.top),
        }
    }
}
fn covers_screen(window: RECT, screen: RECT, zoomed: bool) -> bool {
    window == screen
        || (!zoomed
            && window.left <= screen.left
            && window.right >= screen.right
            && window.top <= screen.top
            && window.bottom >= screen.bottom)
}

fn next_message() -> Result<Option<MSG>> {
    unsafe {
        let mut msg = MSG::default();
        match GetMessageW(&mut msg, None, 0, 0).0 {
            -1 => Err(Error::from_thread().into()),
            0 => Ok(None),
            _ => Ok(Some(msg)),
        }
    }
}

// The list has placeholders for connected monitors that report no values, so a
// nonempty list does not prove that this OSD can replace Twinkle Tray's own.
fn require_reading(displays: &[Display]) -> Result<()> {
    if !displays
        .iter()
        .any(|d| d.brightness.is_some() || d.contrast.is_some())
    {
        return Err("no readable brightness or contrast on connected displays".into());
    }
    Ok(())
}

fn probe(window: &Window, renderer: &Renderer) -> Result<()> {
    let audio = Audio::new(window.0)?;
    audio.read()?;
    // Twinkle Tray is optional. If it is running, it must return usable values.
    let monitors = match Pipe::connect() {
        Ok(pipe) => {
            let monitors = pipe.list()?;
            require_reading(&monitors)?;
            let contrast = monitors.iter().filter(|m| m.contrast.is_some()).count();
            format!("{} display(s), {contrast} with contrast", monitors.len())
        }
        Err(_) => "not running".into(),
    };
    let screen = Screen::active()?;
    for dpi in [96, 120, 144, 192] {
        for mode in SAMPLES {
            let image = renderer.render(&sample(mode, Lang::system())?, dpi, (0, 0))?;
            if !image.has_ink() {
                return Err("empty rendering".into());
            }
            image.upload(window.0, screen.position(image.size))?;
        }
    }
    println!("Core Audio: OK\nTwinkle Tray: {monitors}\nRendering: OK");
    Ok(())
}

fn preview(card: &Card, window: &Window, renderer: &Renderer) -> Result<()> {
    let Some((screen, deadline)) = window.show(renderer, card)? else {
        return Ok(());
    };
    while let Some(msg) = next_message()? {
        if msg.message == WM_TIMER && (Instant::now() >= deadline || Screen::active()? != screen) {
            break;
        }
        unsafe {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn listen(window: &Window, renderer: &Renderer, audio_only: bool) -> Result<()> {
    // Validate the actual layered window before advertising readiness.
    let screen = Screen::active()?;
    let image = renderer.render(&sample("volume", Lang::system())?, screen.dpi, (0, 0))?;
    if !image.has_ink() {
        return Err("empty rendering".into());
    }
    image.upload(window.0, screen.position(image.size))?;
    drop(image);
    let watcher = if audio_only {
        None
    } else {
        Some(Watcher::start(window.0)?)
    };
    let mut audio = None;
    let mut previous = None;
    let mut ready = None;
    let mut visible: Option<(Screen, Instant)> = None;
    window.timer(HEALTH, 3500)?;
    unsafe {
        PostMessageW(Some(window.0), WM_DEVICE, WPARAM(0), LPARAM(0))?;
    }

    while let Some(msg) = next_message()? {
        let mut card = None;
        match msg.message {
            WM_EXIT => break,
            WM_RESCAN => {
                if let Some(watcher) = watcher.as_ref() {
                    watcher.rescan();
                }
                window.hide();
                visible = None;
            }
            WM_TIMER if msg.wParam.0 == VISIBLE => {
                if let Some((screen, deadline)) = &visible
                    && (Instant::now() >= *deadline || Screen::active()? != *screen)
                {
                    window.hide();
                    visible = None;
                }
            }
            WM_DISPLAYS => {
                if let Some(latest) = watcher.as_ref().and_then(|w| w.updates.try_iter().last()) {
                    card = Some(Card::Screens(latest));
                }
            }
            WM_AUDIO | WM_DEVICE | WM_TIMER => {
                if msg.message == WM_DEVICE || audio.is_none() {
                    audio = Audio::new(window.0).ok();
                }
                if let Some(reading) = audio.as_ref().and_then(|a| a.read().ok()) {
                    if ready.is_none() {
                        ready = Some(Ready::new()?);
                    }
                    if previous.as_ref().is_some_and(|last| last != &reading) {
                        card = Some(Card::Volume(reading.clone()));
                    }
                    previous = Some(reading);
                } else {
                    ready = None;
                    audio = None;
                }
            }
            _ => unsafe {
                DispatchMessageW(&msg);
            },
        }
        if let Some(next) = card {
            visible = window.show(renderer, &next)?;
        }
    }
    Ok(())
}

fn export(renderer: &Renderer, lang: Lang, dir: &std::path::Path) -> Result<()> {
    let save = |name: String, card: &Card| -> Result<()> {
        let image = renderer.render(card, 192, (0, 0))?;
        Ok(std::fs::write(
            dir.join(name).with_extension("pam"),
            image.to_pam(),
        )?)
    };
    for mode in SAMPLES {
        save(mode.into(), &sample(mode, lang)?)?;
    }
    for (frame, level) in (20..=80).step_by(4).enumerate() {
        let Card::Volume(mut volume) = sample("volume", lang)? else {
            unreachable!()
        };
        volume.level = level;
        save(format!("level-{frame:02}"), &Card::Volume(volume))?;
    }
    Ok(())
}

const USAGE: &str = "usage: quixotic-osd [--lang ja|en] [--audio-only | --exit | --probe \
    | --export DIR | --preview [volume|mute|brightness|contrast|monitors]]";

fn run() -> Result<()> {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    let mut lang = Lang::system();
    if let Some(at) = args.iter().position(|a| a == "--lang") {
        lang = args
            .get(at + 1)
            .and_then(|tag| Lang::from_tag(tag))
            .ok_or("--lang expects ja or en")?;
        args.drain(at..at + 2);
    }
    if args.as_slice() == ["--exit"] {
        unsafe {
            if let Ok(hwnd) = FindWindowW(CLASS, None) {
                PostMessageW(Some(hwnd), WM_EXIT, WPARAM(0), LPARAM(0))?;
            }
        }
        return Ok(());
    }
    let _instance = if args.is_empty() || args.as_slice() == ["--audio-only"] {
        unsafe {
            let guard = Owned::new(CreateMutexW(None, false, w!(r"Local\QuixoticOsdInstance"))?);
            if GetLastError() == ERROR_ALREADY_EXISTS {
                return Ok(());
            }
            Some(guard)
        }
    } else {
        None
    };
    let window = Window::new(if _instance.is_some() { CLASS } else { DEMO })?;
    let renderer = Renderer::new(lang)?;
    match args.as_slice() {
        [] => listen(&window, &renderer, false),
        [flag] if flag == "--audio-only" => listen(&window, &renderer, true),
        [arg] if arg == "--probe" => probe(&window, &renderer),
        [arg] if arg == "--preview" => {
            let displays = Pipe::connect()?.list()?;
            require_reading(&displays)?;
            preview(
                &Card::Screens(DisplayChange {
                    displays,
                    metric: Metric::Both,
                }),
                &window,
                &renderer,
            )
        }
        [arg, dir] if arg == "--export" => export(&renderer, lang, dir.as_ref()),
        [arg, mode] if arg == "--preview" => preview(&sample(mode, lang)?, &window, &renderer),
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    unsafe {
        if let Err(e) = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
            .and_then(|_| CoInitializeEx(None, COINIT_MULTITHREADED).ok())
        {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    }
    let result = run();
    unsafe {
        CoUninitialize();
    }
    if let Err(e) = result {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_empty_or_placeholder_only_monitor_snapshots_but_allow_zero() {
        let Card::Screens(mut sample) = sample("monitors", Lang::En).unwrap() else {
            unreachable!()
        };
        assert!(require_reading(&[]).is_err());
        for display in &mut sample.displays {
            display.brightness = None;
            display.contrast = None;
        }
        assert!(require_reading(&sample.displays).is_err());
        sample.displays[1].contrast = Some(0);
        assert!(require_reading(&sample.displays).is_ok());
        sample.displays[1].contrast = None;
        sample.displays[0].brightness = Some(0);
        assert!(require_reading(&sample.displays).is_ok());
    }

    #[test]
    fn draw_mock_cards_with_multiple_monitors_and_mixed_dpi() {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
        {
            for lang in [Lang::Ja, Lang::En] {
                let renderer = Renderer::new(lang).unwrap();
                for dpi in [96, 120, 144, 192] {
                    for name in SAMPLES {
                        let mut card = sample(name, lang).unwrap();
                        if let Card::Screens(change) = &mut card {
                            change.displays[1].contrast = None;
                        }
                        let image = renderer.render(&card, dpi, (0, 0)).unwrap();
                        assert!(image.has_ink());
                        let (width, height) = render::dimensions(&card);
                        assert_eq!(image.size.cx, (width * dpi as f32 / 96.).round() as i32);
                        assert_eq!(image.size.cy, (height * dpi as f32 / 96.).round() as i32);
                    }
                }
            }
        }
        unsafe { CoUninitialize() };
    }
    #[test]
    fn many_monitors_scale_to_fit_the_work_area() {
        let mut card = sample("monitors", Lang::En).unwrap();
        if let Card::Screens(change) = &mut card {
            change.displays = change.displays.iter().cycle().take(16).cloned().collect();
        }
        let screen = Screen {
            bounds: RECT::default(),
            work: RECT {
                left: -650,
                top: 0,
                right: 0,
                bottom: 480,
            },
            dpi: 192,
            fullscreen: false,
        };
        let fit = screen.card_dpi(&card) as f32 / 96.;
        let (width, height) = render::dimensions(&card);
        assert!(width * fit <= 650. && height * fit + 56. <= 480.);
    }
    #[test]
    fn physical_coordinates_on_both_displays() {
        let mut screen = Screen {
            bounds: RECT::default(),
            work: RECT {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1380,
            },
            dpi: 144,
            fullscreen: false,
        };
        assert_eq!(
            screen.position(SIZE { cx: 468, cy: 126 }),
            POINT { x: 1046, y: 1212 }
        );
        screen.work = RECT {
            left: 2560,
            top: 173,
            right: 4480,
            bottom: 1203,
        };
        screen.dpi = 120;
        assert_eq!(
            screen.position(SIZE { cx: 390, cy: 105 }),
            POINT { x: 3325, y: 1063 }
        );
    }
    #[test]
    fn fullscreen_and_maximized_are_distinct() {
        let screen = RECT {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1440,
        };
        assert!(covers_screen(screen, screen, true));
        assert!(!covers_screen(
            RECT {
                bottom: 1380,
                ..screen
            },
            screen,
            true
        ));
        assert!(!covers_screen(
            RECT {
                top: -8,
                bottom: 1448,
                ..screen
            },
            screen,
            true
        ));
    }
}
