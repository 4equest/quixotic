//! Exact CUR validation shared by the tests and the read-only verifier.
use std::io;
#[cfg(test)]
use std::ptr::null_mut;
use windows_sys::Win32::{Graphics::Gdi::DeleteObject, UI::WindowsAndMessaging::*};

// NWPen has a saved role but no public LoadCursorW IDC_PEN identifier.
#[cfg(test)]
const POINTERS: [(SYSTEM_CURSOR_ID, &[u8]); 17] = [
    (OCR_NORMAL, include_bytes!("../assets/arrow.cur")),
    (OCR_HELP, include_bytes!("../assets/help.cur")),
    (OCR_APPSTARTING, include_bytes!("../assets/appstarting.cur")),
    (OCR_WAIT, include_bytes!("../assets/wait.cur")),
    (OCR_CROSS, include_bytes!("../assets/crosshair.cur")),
    (OCR_IBEAM, include_bytes!("../assets/text.cur")),
    (0, include_bytes!("../assets/pen.cur")),
    (OCR_NO, include_bytes!("../assets/no.cur")),
    (OCR_SIZENS, include_bytes!("../assets/sizens.cur")),
    (OCR_SIZEWE, include_bytes!("../assets/sizewe.cur")),
    (OCR_SIZENWSE, include_bytes!("../assets/sizenwse.cur")),
    (OCR_SIZENESW, include_bytes!("../assets/sizenesw.cur")),
    (OCR_SIZEALL, include_bytes!("../assets/move.cur")),
    (OCR_UP, include_bytes!("../assets/up.cur")),
    (OCR_HAND, include_bytes!("../assets/hand.cur")),
    (32671, include_bytes!("../assets/pin.cur")),
    (32672, include_bytes!("../assets/person.cur")),
];
const SIZES: [usize; 10] = [32, 40, 48, 56, 64, 72, 80, 96, 112, 128];

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid cursor resource")
}

pub struct Frame<'a> {
    size: usize,
    hotspot: [usize; 2],
    dib: &'a [u8],
}

pub struct Decoded(ICONINFO);

impl Decoded {
    pub fn info(&self) -> &ICONINFO {
        &self.0
    }
}

impl Drop for Decoded {
    fn drop(&mut self) {
        for bitmap in [self.0.hbmColor, self.0.hbmMask] {
            if !bitmap.is_null() {
                unsafe {
                    DeleteObject(bitmap);
                }
            }
        }
    }
}

impl Frame<'_> {
    fn alpha(&self, x: usize, y: usize) -> u8 {
        // A positive DIB height stores the XOR pixels bottom row first.
        self.dib[40 + 4 * ((self.size - 1 - y) * self.size + x) + 3]
    }

    pub fn size(&self) -> i32 {
        self.size as i32
    }

    /// Decode this entry's DIB in isolation. The returned bitmaps are
    /// independent copies and outlive the temporary private cursor.
    pub fn decode(&self) -> io::Result<Decoded> {
        // RT_CURSOR places two hotspot WORDs before the DWORD-aligned DIB.
        let [x, y] = self.hotspot;
        let mut data = Vec::with_capacity(1 + self.dib.len() / 4);
        data.push((x as u32) | ((y as u32) << 16));
        data.extend(
            self.dib
                .chunks_exact(4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap())),
        );
        unsafe {
            let cursor = CreateIconFromResourceEx(
                data.as_ptr().cast(),
                (data.len() * 4) as u32,
                0,
                0x0003_0000,
                self.size as i32,
                self.size as i32,
                LR_DEFAULTCOLOR,
            );
            if cursor.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut info = ICONINFO::default();
            let loaded = GetIconInfo(cursor, &mut info);
            let error = (loaded == 0).then(io::Error::last_os_error);
            DestroyCursor(cursor);
            let decoded = Decoded(info);
            if let Some(error) = error {
                return Err(error);
            }
            if info.fIcon != 0 || info.xHotspot != x as u32 || info.yHotspot != y as u32 {
                return Err(invalid());
            }
            Ok(decoded)
        }
    }
}

pub enum Artwork {
    Standard(SYSTEM_CURSOR_ID),
    Ime(SYSTEM_CURSOR_ID),
    Grab,
}

// Validate the exact ten-frame BGRA format produced by tools/make_cursors.rs
// before passing any bytes to the Windows resource loader.
pub fn frames(art: Artwork, bytes: &[u8]) -> io::Result<Vec<Frame<'_>>> {
    let ime = matches!(art, Artwork::Ime(_));
    let anchor = match art {
        Artwork::Standard(OCR_NORMAL | OCR_HELP | OCR_APPSTARTING) | Artwork::Ime(OCR_NORMAL) => {
            [2, 2]
        }
        Artwork::Standard(OCR_HAND | 32671 | 32672) | Artwork::Ime(OCR_HAND) => [11, 3],
        Artwork::Standard(0) => [4, 28], // NWPen
        Artwork::Standard(OCR_UP) => [16, 3],
        Artwork::Standard(
            OCR_WAIT | OCR_CROSS | OCR_IBEAM | OCR_NO | OCR_SIZENS | OCR_SIZEWE | OCR_SIZENWSE
            | OCR_SIZENESW | OCR_SIZEALL,
        )
        | Artwork::Ime(OCR_IBEAM | OCR_NO)
        | Artwork::Grab => [16, 16],
        _ => return Err(invalid()),
    };
    let mut offset = 6 + SIZES.len() * 16;
    if bytes.len() < offset || bytes[..6] != [0, 0, 2, 0, SIZES.len() as u8, 0] {
        return Err(invalid());
    }
    let mut frames = Vec::with_capacity(SIZES.len());
    for (base, entry) in SIZES.into_iter().zip(bytes[6..offset].chunks_exact(16)) {
        // IME adds transparent space for the badge without moving the original
        // hotspot. The 256px canvas is encoded as zero in a CUR directory.
        let size = if ime { base * 2 } else { base };
        let x = u16::from_le_bytes([entry[4], entry[5]]) as usize;
        let y = u16::from_le_bytes([entry[6], entry[7]]) as usize;
        let length = 40 + size * (4 * size + size.div_ceil(32) * 4);
        if entry[..4] != [size as u8, size as u8, 0, 0]
            || x >= size
            || y >= size
            || [x, y] != anchor.map(|v| (v * base + 16) / 32)
            || entry[8..12] != (length as u32).to_le_bytes()
            || entry[12..16] != (offset as u32).to_le_bytes()
        {
            return Err(invalid());
        }
        let dib = bytes.get(offset..offset + length).ok_or_else(invalid)?;
        if dib[..4] != 40u32.to_le_bytes()
            || dib[4..8] != (size as u32).to_le_bytes()
            || dib[8..12] != (2 * size as u32).to_le_bytes()
            || dib[12..20] != [1, 0, 32, 0, 0, 0, 0, 0]
            || dib[20..24] != ((size * size * 4) as u32).to_le_bytes()
        {
            return Err(invalid());
        }
        let frame = Frame {
            size,
            hotspot: [x, y],
            dib,
        };
        // The optical centre of the wait ring is intentionally transparent.
        let expected_alpha = if matches!(art, Artwork::Standard(OCR_WAIT)) {
            0
        } else {
            255
        };
        if frame.alpha(x, y) != expected_alpha {
            return Err(invalid());
        }
        frames.push(frame);
        offset += length;
    }
    if offset != bytes.len() {
        return Err(invalid());
    }
    Ok(frames)
}

#[cfg(test)]
fn check() -> io::Result<()> {
    for (id, bytes) in POINTERS {
        // Shared Windows handles are borrowed; only our temporary images are destroyed.
        if id != 0 && unsafe { LoadCursorW(null_mut(), id as _).is_null() } {
            return Err(io::Error::last_os_error());
        }
        for frame in frames(Artwork::Standard(id), bytes)? {
            frame.decode()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_artwork_loads_without_changing_system_state() {
        check().unwrap();
    }

    fn visible(frame: &Frame<'_>) -> (usize, usize) {
        let range = 0..frame.size;
        let width = range
            .clone()
            .filter(|&x| range.clone().any(|y| frame.alpha(x, y) >= 128))
            .count();
        let height = range
            .clone()
            .filter(|&y| range.clone().any(|x| frame.alpha(x, y) >= 128))
            .count();
        (width, height)
    }

    #[test]
    fn lower_dpi_frames_follow_physical_size() {
        for (id, bytes) in POINTERS {
            let entries = frames(Artwork::Standard(id), bytes).unwrap();
            let (width, height) = visible(&entries[2]);
            if id == OCR_NORMAL {
                assert!((24..=25).contains(&visible(&entries[0]).1));
                assert_eq!(height, 29);
            }
            for small in &entries[..2] {
                let (w, h) = visible(small);
                assert!(
                    (width * 92).abs_diff(w * 108) <= 2 * 108
                        && (height * 92).abs_diff(h * 108) <= 2 * 108,
                    "cursor {id}, frame {}: {w}x{h} vs {width}x{height}",
                    small.size
                );
            }
            for frame in &entries[2..] {
                let h = (0..frame.size)
                    .filter(|&y| (0..frame.size).any(|x| frame.alpha(x, y) >= 64))
                    .count();
                if !matches!(id, OCR_IBEAM | OCR_NORMAL | OCR_HAND | OCR_NO) {
                    let (w, hh) = visible(frame);
                    assert!(
                        w.abs_diff((width * frame.size + 24) / 48) <= 3
                            && hh.abs_diff((height * frame.size + 24) / 48) <= 3,
                        "cursor {id} scale mismatch at {}",
                        frame.size
                    );
                    continue;
                }
                let expected = if id == OCR_IBEAM { 183 } else { 200 };
                assert!(h.abs_diff((expected * frame.size + 160) / 320) <= 1);
            }
        }
    }

    #[test]
    fn role_hotspots_are_stable_and_images_are_distinct() {
        for (i, (id, bytes)) in POINTERS.into_iter().enumerate() {
            assert!(!POINTERS[..i].iter().any(|(_, b)| *b == bytes));
            frames(Artwork::Standard(id), bytes).unwrap();
        }
    }

    #[test]
    fn grab_and_grabbing_keep_their_original_scale_and_centre() {
        for bytes in [
            include_bytes!("../assets/grab.cur"),
            include_bytes!("../assets/grabbing.cur"),
        ] {
            for frame in frames(Artwork::Grab, bytes).unwrap() {
                assert_eq!(frame.hotspot, [frame.size / 2; 2]);
                let (width, height) = visible(&frame);
                assert!(width * 3 <= frame.size * 2 && height * 3 <= frame.size * 2);
            }
        }
    }

    #[test]
    fn pen_rejects_reused_entries_and_substituted_hotspots() {
        let pen = include_bytes!("../assets/pen.cur");
        let parse = |bytes: &[u8]| frames(Artwork::Standard(0), bytes).is_ok();
        assert!(parse(pen));
        let last = 6 + 9 * 16;
        let mut duplicate = pen.to_vec();
        duplicate.copy_within(last - 16..last, last);
        assert!(!parse(&duplicate), "112px repeated instead of 128px");
        for offset in [0u32, u32::MAX] {
            let mut bad = pen.to_vec();
            bad[last + 12..last + 16].copy_from_slice(&offset.to_le_bytes());
            assert!(!parse(&bad), "accepted a DIB offset outside the payload");
        }
        let mut moved = pen.to_vec();
        // Both (4,28) and (5,28) are opaque and inside this frame. Only
        // the former is the pen's prescribed click point at 32px.
        assert_eq!(
            frames(Artwork::Standard(0), pen).unwrap()[0].alpha(5, 28),
            255
        );
        moved[6 + 4] = 5;
        assert!(!parse(&moved), "accepted a different opaque click point");
    }

    #[test]
    fn ime_uses_double_canvas_but_original_hotspot() {
        let bytes = include_bytes!("../assets/ime/text-alpha.cur");
        let ime = frames(Artwork::Ime(OCR_IBEAM), bytes).unwrap();
        assert_eq!(ime[9].size, 256);
        assert_eq!(ime[9].hotspot, [64, 64]);
        assert!(frames(Artwork::Standard(OCR_IBEAM), bytes).is_err());
        assert!(frames(Artwork::Ime(OCR_HAND), bytes).is_err());
        for frame in ime {
            frame.decode().unwrap();
        }
    }

    #[test]
    fn reject_truncation_and_invalid_directory_or_bitmap_fields() {
        let bytes = POINTERS[0].1;
        for end in [0, 60, 166, bytes.len() - 1] {
            assert!(frames(Artwork::Standard(OCR_NORMAL), &bytes[..end]).is_err());
        }
        for byte in [2, 4, 6, 10, 14, 18, 166, 170, 174, 178, 182, 186] {
            let mut bad = bytes.to_vec();
            bad[byte] = 255;
            assert!(
                frames(Artwork::Standard(OCR_NORMAL), &bad).is_err(),
                "accepted corrupted byte {byte}"
            );
        }
    }
}
