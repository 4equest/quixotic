//! Draws the cursors into a contact sheet without setting a system cursor.
//! Usage: preview <file.png> [en|ja]
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};
const ROWS: &[(&str, &str, &str)] = &[
    ("arrow", "Normal select", "通常の選択"),
    ("help", "Help select", "ヘルプ"),
    (
        "appstarting",
        "Working in background",
        "バックグラウンドで作業中",
    ),
    ("wait", "Busy", "待ち状態"),
    ("crosshair", "Precision select", "領域選択"),
    ("text", "Text select", "テキスト選択"),
    ("pen", "Handwriting", "手書き"),
    ("no", "Unavailable", "利用不可"),
    ("sizens", "Vertical resize", "上下に拡大・縮小"),
    ("sizewe", "Horizontal resize", "左右に拡大・縮小"),
    ("sizenwse", "Diagonal resize 1", "斜めに拡大・縮小 1"),
    ("sizenesw", "Diagonal resize 2", "斜めに拡大・縮小 2"),
    ("move", "Move", "移動"),
    ("up", "Alternate select", "代替選択"),
    ("hand", "Link select", "リンクの選択"),
    ("pin", "Location select", "場所の選択"),
    ("person", "Person select", "人の選択"),
];
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
#[repr(C)]
struct Startup {
    version: u32,
    callback: usize,
    background: i32,
    codecs: i32,
}
#[link(name = "gdiplus")]
unsafe extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const Startup, out: *mut c_void) -> i32;
    fn GdiplusShutdown(token: usize);
    fn GdipCreateBitmapFromHBITMAP(bmp: HBITMAP, palette: HPALETTE, out: *mut *mut c_void) -> i32;
    fn GdipSaveImageToFile(
        img: *mut c_void,
        path: *const u16,
        clsid: *const u32,
        params: *const c_void,
    ) -> i32;
    fn GdipDisposeImage(img: *mut c_void) -> i32;
}
fn rect(dc: HDC, left: i32, top: i32, right: i32, bottom: i32, color: u32) {
    unsafe {
        let b = CreateSolidBrush(color);
        let r = windows_sys::Win32::Foundation::RECT {
            left,
            top,
            right,
            bottom,
        };
        FillRect(dc, &r, b);
        DeleteObject(b);
    }
}
fn label(dc: HDC, x: i32, y: i32, c: u32, s: &str) {
    let text = wide(s);
    unsafe {
        SetTextColor(dc, c);
        TextOutW(dc, x, y, text.as_ptr(), (text.len() - 1) as i32);
    }
}
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let path = args.first().expect("usage: preview <file.png> [en|ja]");
    let japanese = args.get(1).is_some_and(|s| s == "ja");
    unsafe {
        let mut token = 0;
        let config = Startup {
            version: 1,
            callback: 0,
            background: 0,
            codecs: 0,
        };
        assert_eq!(GdiplusStartup(&mut token, &config, null_mut()), 0);
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, 1020, 894);
        let old = SelectObject(dc, bmp);
        ReleaseDC(null_mut(), screen);
        rect(dc, 0, 0, 1020, 894, 0x131310);
        let font = CreateFontW(
            -16,
            0,
            0,
            0,
            500,
            0,
            0,
            0,
            1,
            0,
            0,
            4,
            0,
            wide("Yu Gothic UI").as_ptr(),
        );
        let prev = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        label(
            dc,
            26,
            19,
            0xab76f0,
            if japanese {
                "QUIXOTIC     /     Windows ポインター 17 種"
            } else {
                "QUIXOTIC     /     17 Windows pointers"
            },
        );
        label(
            dc,
            735,
            19,
            0xb2b975,
            "32   /   48   /   96 px       ·       48 px",
        );
        for (i, (name, english, title)) in ROWS.iter().enumerate() {
            let x = 20 + (i as i32 % 2) * 500;
            let y = 57 + (i as i32 / 2) * 92;
            let title = if japanese { title } else { english };
            rect(dc, x, y, x + 480, y + 86, 0x1c1c19);
            rect(dc, x + 403, y, x + 480, y + 86, 0xf7f5f3);
            label(dc, x + 14, y + 16, 0xf7f5f3, title);
            label(dc, x + 14, y + 45, 0xb2b975, &format!("{name}.cur"));
            let file = wide(&format!("assets\\{name}.cur"));
            for (at, size) in [(213, 32), (268, 48), (353, 96), (441, 48)] {
                let image = LoadImageW(
                    null_mut(),
                    file.as_ptr(),
                    IMAGE_CURSOR,
                    size,
                    size,
                    LR_LOADFROMFILE,
                );
                assert!(!image.is_null(), "{name}");
                let mut info = ICONINFO::default();
                assert_ne!(GetIconInfo(image, &mut info), 0);
                let mut bm = BITMAP::default();
                GetObjectW(
                    info.hbmColor,
                    std::mem::size_of::<BITMAP>() as i32,
                    (&mut bm as *mut BITMAP).cast(),
                );
                assert_eq!((bm.bmWidth, bm.bmHeight), (size, size), "{name}");
                assert_ne!(
                    DrawIconEx(
                        dc,
                        x + at - info.xHotspot as i32 / 2 - size / 4,
                        y + 43 - info.yHotspot as i32 / 2 - size / 4,
                        image,
                        size,
                        size,
                        0,
                        null_mut(),
                        DI_NORMAL
                    ),
                    0
                );
                DeleteObject(info.hbmColor);
                DeleteObject(info.hbmMask);
                DestroyCursor(image);
            }
        }
        SelectObject(dc, prev);
        DeleteObject(font);
        SelectObject(dc, old);
        DeleteDC(dc);
        let mut img = null_mut();
        assert_eq!(GdipCreateBitmapFromHBITMAP(bmp, null_mut(), &mut img), 0);
        let png = [0x557cf406u32, 0x11d31a04, 0x0000739a, 0x2ef31ef8];
        assert_eq!(
            GdipSaveImageToFile(img, wide(path).as_ptr(), png.as_ptr(), null()),
            0
        );
        GdipDisposeImage(img);
        DeleteObject(bmp);
        GdiplusShutdown(token);
    }
}
