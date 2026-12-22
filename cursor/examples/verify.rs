//! Read only: sample shared Windows cursors, without moving or replacing them.
//! NWPen has no published shared IDC_* handle. Only its local file is checked.
use cursor_artwork_tests::{Artwork, frames};
use std::{
    fs,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

const ROLES: &[(&str, *const u16)] = &[
    ("arrow", IDC_ARROW),
    ("help", IDC_HELP),
    ("appstarting", IDC_APPSTARTING),
    ("wait", IDC_WAIT),
    ("crosshair", IDC_CROSS),
    ("text", IDC_IBEAM),
    ("pen", null()),
    ("no", IDC_NO),
    ("sizens", IDC_SIZENS),
    ("sizewe", IDC_SIZEWE),
    ("sizenwse", IDC_SIZENWSE),
    ("sizenesw", IDC_SIZENESW),
    ("move", IDC_SIZEALL),
    ("up", IDC_UPARROW),
    ("hand", IDC_HAND),
    ("pin", IDC_PIN),
    ("person", IDC_PERSON),
];

struct Surface {
    width: i32,
    height: i32,
    hot: (u32, u32),
    pixels: Vec<u8>,
}
fn surface(handle: HCURSOR) -> Option<Surface> {
    if handle.is_null() {
        return None;
    }
    let mut info = ICONINFO::default();
    unsafe {
        if GetIconInfo(handle, &mut info) == 0 {
            return None;
        }
        let result = copy_surface(&info);
        for b in [info.hbmColor, info.hbmMask] {
            if !b.is_null() {
                DeleteObject(b);
            }
        }
        result
    }
}

fn copy_surface(info: &ICONINFO) -> Option<Surface> {
    unsafe {
        let mut bitmap = BITMAP::default();
        let mut result = None;
        if info.fIcon == 0
            && !info.hbmColor.is_null()
            && GetObjectW(
                info.hbmColor,
                size_of::<BITMAP>() as i32,
                (&mut bitmap as *mut BITMAP).cast(),
            ) != 0
            && bitmap.bmBitsPixel == 32
            && (1..=512).contains(&bitmap.bmWidth)
            && (1..=512).contains(&bitmap.bmHeight)
            && bitmap.bmWidthBytes == bitmap.bmWidth * 4
        {
            let bytes = bitmap.bmWidthBytes * bitmap.bmHeight;
            let mut pixels = vec![0; bytes as usize];
            if GetBitmapBits(info.hbmColor, bytes, pixels.as_mut_ptr().cast()) == bytes {
                result = Some(Surface {
                    width: bitmap.bmWidth,
                    height: bitmap.bmHeight,
                    hot: (info.xHotspot, info.yHotspot),
                    pixels,
                });
            }
        }
        result
    }
}

impl Surface {
    // Coordinates relative to the click point preserve hotspot differences
    // while ignoring only fully transparent padding. No image resampling,
    // alpha threshold or approximate color match is allowed.
    fn ink(&self) -> impl Iterator<Item = (i32, i32, &[u8])> {
        self.pixels
            .chunks_exact(4)
            .enumerate()
            .filter_map(|(i, bgra)| {
                (bgra[3] != 0).then_some((
                    i as i32 % self.width - self.hot.0 as i32,
                    i as i32 / self.width - self.hot.1 as i32,
                    bgra,
                ))
            })
    }

    fn matches(&self, candidate: &Self) -> bool {
        self.ink().next().is_some() && self.ink().eq(candidate.ink())
    }
}

fn scaled_ime(file: &[u16], size: i32) -> Option<Surface> {
    let h = unsafe {
        LoadImageW(
            null_mut(),
            file.as_ptr(),
            IMAGE_CURSOR,
            size,
            size,
            LR_LOADFROMFILE,
        )
    };
    let decoded = surface(h);
    if !h.is_null() {
        unsafe {
            DestroyCursor(h);
        }
    }
    decoded
}

// The library validates the entire directory before decoding each DIB once.
// LoadImageW alone could pick the same frame twice in a broken directory.
fn artwork(name: &str, kind: Artwork) -> Result<Vec<Surface>, String> {
    let path = format!("assets\\{name}.cur");
    let bytes = fs::read(&path).map_err(|err| format!("{path}: {err}"))?;
    frames(kind, &bytes)
        .map_err(|err| format!("{path}: {err}"))?
        .into_iter()
        .map(|frame| {
            let size = frame.size();
            let decoded = frame
                .decode()
                .map_err(|err| format!("{path}: {size}px: {err}"))?;
            copy_surface(decoded.info())
                .filter(|s| s.width == size && s.height == size && s.ink().next().is_some())
                .ok_or_else(|| format!("{path}: cannot verify {size}px bitmap"))
        })
        .collect()
}

fn check(name: &str, id: *const u16) -> Result<String, String> {
    let role = id as SYSTEM_CURSOR_ID;
    let base = artwork(name, Artwork::Standard(role))?;
    if id.is_null() {
        return Ok(format!(
            "file only (no public IDC), {} decoded frames with verified hotspots",
            base.len()
        ));
    }
    // The shared handle is borrowed. GetIconInfo returns private bitmaps
    // which surface() always deletes after copying their pixels.
    let real =
        surface(unsafe { LoadCursorW(null_mut(), id) }).ok_or("shared color cursor unavailable")?;
    let detail = format!("{}x{} hotspot {:?}", real.width, real.height, real.hot);
    if let Some(frame) = base.iter().find(|frame| real.matches(frame)) {
        return Ok(format!("base match, {detail}, source {}px", frame.width));
    }
    if matches!(name, "text" | "arrow" | "hand" | "no") {
        for mode in ["alpha", "hiragana", "katakana"] {
            let ime = artwork(&format!("ime\\{name}-{mode}"), Artwork::Ime(role))?;
            if let Some(frame) = ime.iter().find(|frame| real.matches(frame)) {
                return Ok(format!(
                    "IME {mode} override (base not observed), {detail}, source {}px",
                    frame.width
                ));
            }
            // A program that shows them computes its canvas from the DPI of the window and of
            // the display, which can give a size that has no frame of its own.
            // Reproduce its LoadImageW call for such sizes.
            if (64..=256).contains(&real.width)
                && real.width == real.height
                && !ime.iter().any(|frame| frame.width == real.width)
            {
                let file: Vec<u16> = format!("assets\\ime\\{name}-{mode}.cur\0")
                    .encode_utf16()
                    .collect();
                if scaled_ime(&file, real.width).is_some_and(|s| {
                    s.width == real.width
                        && s.height == real.height
                        && s.hot == real.hot
                        && real.matches(&s)
                }) {
                    return Ok(format!(
                        "IME {mode} override (base not observed), {detail}, Windows-scaled"
                    ));
                }
            }
        }
    }
    let closest = base
        .iter()
        .min_by_key(|s| s.width.abs_diff(real.width))
        .unwrap();
    Err(format!(
        "different, {detail}, expected {}px hotspot {:?}",
        closest.width, closest.hot
    ))
}

fn main() {
    if unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } == 0 {
        eprintln!("DPI awareness: {}", std::io::Error::last_os_error());
        std::process::exit(1);
    }
    let mut failures = 0;
    for &(name, id) in ROLES {
        match check(name, id) {
            Ok(status) => println!("{name}: {status}"),
            Err(error) => {
                failures += 1;
                println!("{name}: {error}");
            }
        }
    }
    if failures > 0 {
        eprintln!("{failures} failures");
        std::process::exit(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_transparent_margins_may_differ() {
        let base = Surface {
            width: 1,
            height: 1,
            hot: (0, 0),
            pixels: vec![5, 6, 7, 255],
        };
        let mut padded = Surface {
            width: 3,
            height: 3,
            hot: (1, 1),
            pixels: vec![0; 36],
        };
        padded.pixels[16..20].copy_from_slice(&base.pixels);
        assert!(base.matches(&padded));
        padded.hot = (1, 0);
        assert!(!base.matches(&padded));
        padded.hot = (1, 1);
        padded.pixels[16] += 1;
        assert!(!base.matches(&padded));
        padded.pixels[16] -= 1;
        padded.pixels[35] = 1;
        assert!(!base.matches(&padded));
    }
}
