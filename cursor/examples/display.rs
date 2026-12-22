use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

fn sample() -> Option<(u32, i32, i32, String)> {
    unsafe {
        let mut ci = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        if GetCursorInfo(&mut ci) == 0 || ci.flags != CURSOR_SHOWING {
            return None;
        }
        let mut dpi = 0;
        let mut dy = 0;
        if GetDpiForMonitor(
            MonitorFromPoint(ci.ptScreenPos, MONITOR_DEFAULTTONEAREST),
            MDT_EFFECTIVE_DPI,
            &mut dpi,
            &mut dy,
        ) < 0
        {
            return None;
        }
        if std::env::args().any(|s| s == "--arrow") {
            ci.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        }
        let mut icon = ICONINFO::default();
        if GetIconInfo(ci.hCursor, &mut icon) == 0 {
            return None;
        }
        let mut bm = BITMAP::default();
        let mut visible = 0;
        if !icon.hbmColor.is_null() {
            if GetObjectW(
                icon.hbmColor,
                size_of::<BITMAP>() as i32,
                (&mut bm as *mut BITMAP).cast(),
            ) != 0
                && bm.bmBitsPixel == 32
                && bm.bmWidthBytes > 0
            {
                let n = bm.bmHeight * bm.bmWidthBytes;
                let mut data = vec![0u8; n as usize];
                if GetBitmapBits(icon.hbmColor, n, data.as_mut_ptr().cast()) == n {
                    visible = data
                        .chunks_exact(bm.bmWidthBytes as usize)
                        .filter(|row| row.iter().skip(3).step_by(4).any(|&a| a >= 64))
                        .count() as i32;
                }
            }
            DeleteObject(icon.hbmColor);
        }
        if !icon.hbmMask.is_null() {
            if bm.bmHeight == 0
                && GetObjectW(
                    icon.hbmMask,
                    size_of::<BITMAP>() as i32,
                    (&mut bm as *mut BITMAP).cast(),
                ) != 0
            {
                bm.bmHeight /= 2;
                let n = bm.bmHeight * bm.bmWidthBytes;
                let mut data = vec![0u8; n as usize];
                if GetBitmapBits(icon.hbmMask, n, data.as_mut_ptr().cast()) == n {
                    visible = data
                        .chunks_exact(bm.bmWidthBytes as usize)
                        .filter(|row| row.iter().any(|&m| m != 255))
                        .count() as i32;
                }
            }
            DeleteObject(icon.hbmMask);
        }
        let kind = [
            (IDC_ARROW, "arrow"),
            (IDC_IBEAM, "text"),
            (IDC_HAND, "hand"),
            (IDC_NO, "no"),
            (IDC_SIZEWE, "resize"),
            (IDC_SIZENS, "resize"),
        ]
        .into_iter()
        .find(|(id, _)| LoadCursorW(std::ptr::null_mut(), *id) == ci.hCursor)
        .map(|(_, name)| name)
        .unwrap_or("app");
        Some((dpi, bm.bmHeight, visible, kind.to_owned()))
    }
}
fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let secs = std::env::args()
        .nth(1)
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(5);
    let until = Instant::now() + Duration::from_secs(secs);
    let mut old = None;
    while Instant::now() < until {
        if let Some(now) = sample()
            && old.as_ref() != Some(&now)
        {
            println!(
                "{} dpi, {} canvas {}px, visible height {}px",
                now.0, now.3, now.1, now.2
            );
            old = Some(now);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}
