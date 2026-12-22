#![windows_subsystem = "windows"]
mod card;
mod data;
mod holidays;
mod lang;
mod layout;
mod render;
mod zone;

use lang::Lang;

use std::{
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{
            HiDpi::*,
            Shell::{FOLDERID_LocalAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
            WindowsAndMessaging::*,
        },
    },
    core::{Error, Owned, PCWSTR, w},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const CLASS: PCWSTR = w!("QuixoticAgendaWindow");
const PREVIEW: PCWSTR = w!("QuixoticAgendaPreview");

// The UI thread owns the backing image. DWM manages the native frame and
// its corners, including when the user's Windows corner policy changes.
thread_local! {
    static FRAME: std::cell::RefCell<Option<render::Bitmap>> = const { std::cell::RefCell::new(None) };
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCCALCSIZE if l.0 != 0 => {
            // Retain a one-pixel non-client frame with no separate caption row.
            // The first member is RECT in both forms of WM_NCCALCSIZE.
            let outer = unsafe { &mut *(l.0 as *mut RECT) };
            if outer.right - outer.left > 2 && outer.bottom - outer.top > 2 {
                outer.left += 1;
                outer.top += 1;
                outer.right -= 1;
                outer.bottom -= 1;
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PRINTCLIENT if w.0 != 0 => {
            FRAME.with(|slot| {
                if let Ok(frame) = slot.try_borrow()
                    && let Some(bitmap) = frame.as_ref()
                {
                    let _ = bitmap.paint(HDC(w.0 as *mut _));
                }
            });
            LRESULT(0)
        }
        WM_PAINT => {
            unsafe {
                let mut paint = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut paint);
                FRAME.with(|slot| {
                    if let Ok(frame) = slot.try_borrow()
                        && let Some(bitmap) = frame.as_ref()
                    {
                        let _ = bitmap.paint(hdc);
                    }
                });
                let _ = EndPaint(hwnd, &paint);
            }
            LRESULT(0)
        }
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_CLOSE | WM_DESTROY => {
            unsafe {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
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
            let window = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class,
                w!("Quixotic Agenda"),
                WS_OVERLAPPED | WS_CAPTION | WS_THICKFRAME | WS_DISABLED,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )?;
            let dark = 1i32;
            let _ = DwmSetWindowAttribute(
                window,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark as *const i32).cast(),
                size_of::<i32>() as u32,
            );
            Ok(Self(window))
        }
    }
    fn timer(&self, ms: u32) -> Result<()> {
        if unsafe { SetTimer(Some(self.0), 1, ms, None) } == 0 {
            return Err("timer unavailable".into());
        }
        Ok(())
    }
    fn show(
        &self,
        renderer: &render::Renderer,
        day: &data::Day,
        layout: layout::Layout,
    ) -> Result<()> {
        let image = renderer.render(day, layout)?;
        self.present(image, layout.origin, true)
    }
    fn present(&self, image: render::Bitmap, point: POINT, show: bool) -> Result<()> {
        let size = image.size;
        FRAME.with(|slot| slot.replace(Some(image)));
        unsafe {
            let mut flags = SWP_NOACTIVATE | SWP_NOCOPYBITS;
            if show && !IsWindowVisible(self.0).as_bool() {
                flags |= SWP_SHOWWINDOW | SWP_FRAMECHANGED;
            }
            SetWindowPos(
                self.0,
                Some(HWND_TOPMOST),
                point.x,
                point.y,
                size.cx + 2,
                size.cy + 2,
                flags,
            )?;
            let _ = InvalidateRect(Some(self.0), None, false);
            let _ = UpdateWindow(self.0);
        }
        Ok(())
    }
    fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.0, SW_HIDE);
            FRAME.with(|slot| slot.replace(None));
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

fn tick() -> Result<bool> {
    unsafe {
        let mut msg = MSG::default();
        loop {
            match GetMessageW(&mut msg, None, 0, 0).0 {
                -1 => return Err(Error::from_thread().into()),
                0 => return Ok(false),
                _ if msg.message == WM_TIMER => return Ok(true),
                _ => {
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

// calendar-sync writes to the same folder.
fn cache_file() -> Result<PathBuf> {
    unsafe {
        let raw = SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None)?;
        let text = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(PathBuf::from(text?).join(r"Quixotic\Calendar\events.json"))
    }
}

fn run_panel(window: &Window, renderer: &render::Renderer) -> Result<()> {
    // The window only receives the timer and --exit. The calendar flyout shows
    // the rendered card in its own XAML visual tree.
    window.hide();
    let path = cache_file()?;
    let mut bridge = data::CalendarBridge::new(&path);
    let mut cache = data::Cache::default();
    let mut channel: Option<card::Card> = None;
    let mut display = None;
    let mut missed = false;
    let mut interval = bridge.poll_ms();
    window.timer(interval)?;
    while tick()? {
        let time = data::now();
        let current = bridge.selection(time).and_then(|(key, cell)| {
            let day = cache.current_day(&path, &key, time, Instant::now())?;
            let position = layout::at_cell(cell, &day)?;
            Some((key.parse::<u32>().ok()?, cell, day, position))
        });
        // A single read can overlap publication of a new cell.
        if current.is_none() && display.is_some() && !missed {
            missed = true;
            continue;
        }
        missed = false;
        let next_interval = bridge.poll_ms();
        if interval != next_interval {
            window.timer(next_interval)?;
            interval = next_interval;
        }
        if let Some((date, cell, day, position)) = &current {
            if channel.is_none() {
                channel = card::Card::open();
            }
            let Some(output) = channel.as_mut() else {
                continue;
            };
            if display == current && output.refresh(time as u32) {
                continue;
            }
            // Keep the prior image valid until its replacement is ready.
            let image = renderer.render(day, *position)?;
            if !output.publish(*date, *cell, *position, image.bgra(), time as u32) {
                channel = None;
                display = None;
                continue;
            }
        } else {
            channel = None;
            cache = data::Cache::default();
        }
        display = current;
    }
    Ok(())
}

fn probe(window: &Window, renderer: &render::Renderer) -> Result<()> {
    // No mapping or calendar file is opened by the probe or preview modes.
    for dpi in [96, 120, 144, 192] {
        for (count, stale) in [(0, false), (4, false), (17, true)] {
            let sample = data::sample("20270111", count, stale, Lang::system());
            let position = layout::simulated(dpi, &sample);
            let image = renderer.render(&sample, position)?;
            if !image.has_ink() {
                return Err("empty agenda rendering".into());
            }
            if !image.bgra().chunks_exact(4).all(|pixel| pixel[3] == 255) {
                return Err("agenda bitmap must be opaque".into());
            }
            window.present(image, position.origin, false)?;
            if unsafe { IsWindowVisible(window.0).as_bool() } {
                return Err("probe unexpectedly visible".into());
            }
        }
    }
    println!("Rendering: OK");
    Ok(())
}

fn export(renderer: &render::Renderer, lang: Lang, dir: &Path) -> Result<()> {
    let days = [
        ("agenda", "20270111", 4, false),
        ("more", "20270112", 17, true),
        ("holiday", "20270211", 0, false),
        ("day-0", "20270108", 2, false),
        ("day-1", "20270109", 0, false),
        ("day-2", "20270110", 3, false),
        ("day-3", "20270111", 4, false),
        ("day-4", "20270112", 1, false),
    ];
    for (name, date, count, stale) in days {
        let day = data::sample(date, count, stale, lang);
        let image = renderer.render(&day, layout::simulated(192, &day))?;
        std::fs::write(dir.join(name).with_extension("pam"), image.to_pam())?;
    }
    Ok(())
}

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
                PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            }
        }
        return Ok(());
    }
    let _guard = if args.is_empty() {
        unsafe {
            let mutex = Owned::new(CreateMutexW(
                None,
                false,
                w!("Local\\QuixoticAgendaInstance"),
            )?);
            if GetLastError() == ERROR_ALREADY_EXISTS {
                return Ok(());
            }
            Some(mutex)
        }
    } else {
        None
    };
    let window = Window::new(if args.is_empty() { CLASS } else { PREVIEW })?;
    let renderer = render::Renderer::new(lang)?;
    match args.as_slice() {
        [] => run_panel(&window, &renderer),
        [a] if a == "--probe" => probe(&window, &renderer),
        [a, dir] if a == "--export" => export(&renderer, lang, dir.as_ref()),
        [a] if a == "--preview" => {
            let day = data::sample("20270111", 4, false, lang);
            let position = layout::preview(&day).ok_or("insufficient work area")?;
            window.show(&renderer, &day, position)?;
            window.timer(100)?;
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(5) && tick()? {}
            Ok(())
        }
        _ => Err(
            "usage: quixotic-agenda [--lang ja|en] [--preview | --probe | --exit | --export DIR]"
                .into(),
        ),
    }
}

fn main() -> ExitCode {
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_err()
            || CoInitializeEx(None, COINIT_MULTITHREADED).is_err()
        {
            return ExitCode::FAILURE;
        }
    }
    let result = run();
    unsafe {
        CoUninitialize();
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
