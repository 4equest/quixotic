//! One visible date card for the shell's XAML Popup. Only its rendered BGRA
//! pixels and placement cross this boundary, never the account or event files.
use crate::layout::Layout;
use std::{
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{HANDLE, RECT},
        System::Memory::*,
    },
    core::{Owned, w},
};

const BYTES: usize = 16 * 1024 * 1024;
const HEADER: usize = 64;

pub fn fits(width: i32, height: i32) -> bool {
    (1..=4096).contains(&width)
        && (1..=4096).contains(&height)
        && HEADER + width as usize * height as usize * 4 <= BYTES
}

pub struct Card {
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    seq: u32,
    used: usize,
    refreshed: Instant,
}

impl Card {
    pub fn open() -> Option<Self> {
        // The ShellExperienceHost module creates the mapping. Never create
        // another mapping or send pixels to a Local\ fallback.
        let handle = unsafe {
            Owned::new(OpenFileMappingW(
            FILE_MAP_WRITE.0, false,
            w!(r"AppContainerNamedObjects\S-1-15-2-155514346-2573954481-755741238-1654018636-1233331829-3075935687-2861478708\QuixoticCalendarCard-v1")
        ).ok()?)
        };
        Self::map(*handle)
    }

    fn map(handle: HANDLE) -> Option<Self> {
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, BYTES) };
        if view.Value.is_null() {
            return None;
        }
        Some(Self {
            view,
            seq: 0,
            used: 0,
            refreshed: Instant::now(),
        })
    }

    fn sequence(&self) -> &AtomicU32 {
        // Windows maps on a page boundary. Header words 0 and 6 are aligned.
        unsafe { AtomicU32::from_ptr(self.view.Value.cast()) }
    }

    fn heartbeat(&self) -> &AtomicU32 {
        unsafe { AtomicU32::from_ptr(self.view.Value.cast::<u32>().add(6)) }
    }

    pub fn refresh(&mut self, now: u32) -> bool {
        if self.seq == 0 || self.sequence().load(Ordering::Acquire) != self.seq {
            return false;
        }
        if self.refreshed.elapsed() >= Duration::from_millis(500) {
            self.heartbeat().store(now, Ordering::Release);
            self.refreshed = Instant::now();
        }
        true
    }

    pub fn publish(
        &mut self,
        date: u32,
        cell: RECT,
        layout: Layout,
        pixels: &[u8],
        now: u32,
    ) -> bool {
        let (width, height) = (layout.size.cx, layout.size.cy);
        if !fits(width, height) || pixels.len() != width as usize * height as usize * 4 {
            return false;
        }
        let previous = self.sequence().load(Ordering::Acquire);
        let next = (self.seq.max(previous).wrapping_add(2) & !1).max(2);
        let head = [
            date,
            width as u32,
            height as u32,
            layout.origin.x as u32,
            layout.origin.y as u32,
        ];
        let tail = [
            0,
            cell.left as u32,
            cell.top as u32,
            cell.right as u32,
            cell.bottom as u32,
            0,
            0,
            0,
            0,
        ];
        // A single producer publishes odd while replacing the entire frame.
        // The reader checks for an unchanged, nonzero even value on both sides.
        self.sequence().swap(next - 1, Ordering::AcqRel);
        unsafe {
            let base = self.view.Value.cast::<u32>();
            std::ptr::copy_nonoverlapping(head.as_ptr(), base.add(1), head.len());
            self.heartbeat().store(now, Ordering::Relaxed);
            std::ptr::copy_nonoverlapping(tail.as_ptr(), base.add(7), tail.len());
            let body = base.cast::<u8>().add(HEADER);
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), body, pixels.len());
            if self.used > pixels.len() {
                body.add(pixels.len())
                    .write_bytes(0, self.used - pixels.len());
            }
        }
        self.used = pixels.len();
        self.refreshed = Instant::now();
        self.seq = next;
        self.sequence().store(next, Ordering::Release);
        true
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        self.sequence().swap(0, Ordering::AcqRel);
        unsafe {
            // Invalidate first, then scrub the date, coordinates and image.
            self.view
                .Value
                .cast::<u8>()
                .add(4)
                .write_bytes(0, HEADER - 4 + self.used);
            let _ = UnmapViewOfFile(self.view);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{INVALID_HANDLE_VALUE, POINT, SIZE};

    #[test]
    fn limits_card_dimensions_before_copying() {
        assert!(fits(608, 792));
        assert!(!fits(2048, 2048));
        assert!(!fits(4097, 1));
        assert!(!fits(0, 1));
        assert!(!fits(i32::MAX, i32::MIN));
    }

    #[test]
    fn publish_heartbeat_replace_and_clear_an_anonymous_test_frame() {
        let file = unsafe {
            Owned::new(
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    None,
                    PAGE_READWRITE,
                    0,
                    BYTES as u32,
                    None,
                )
                .unwrap(),
            )
        };
        let mut frame = Card::map(*file).unwrap();
        let reader = unsafe { MapViewOfFile(*file, FILE_MAP_READ, 0, 0, BYTES) };
        assert!(!reader.Value.is_null());
        let word = |index: usize| unsafe { reader.Value.cast::<u32>().add(index).read_volatile() };
        let cell = RECT {
            left: -144,
            top: 320,
            right: -96,
            bottom: 368,
        };
        let mut layout = Layout {
            size: SIZE { cx: 2, cy: 1 },
            origin: POINT { x: -270, y: 210 },
            dpi: 120,
            rows: 0,
        };
        assert!(!frame.refresh(1797908400));
        assert!(frame.publish(
            20270111,
            cell,
            layout,
            &[1, 2, 3, 255, 4, 5, 6, 255],
            1797908400
        ));
        assert_eq!(word(0), 2);
        assert_eq!(word(1), 20270111);
        assert_eq!(word(2), 2);
        assert_eq!(word(3), 1);
        assert_eq!(word(4) as i32, -270);
        assert_eq!(word(5), 210);
        assert_eq!(word(8) as i32, -144);
        assert_eq!(word(11), 368);
        assert_eq!(word(16), 0xff030201);
        assert_eq!(word(17), 0xff060504);
        frame.refreshed -= Duration::from_secs(1);
        assert!(frame.refresh(1797908401));
        assert_eq!(word(0), 2);
        assert_eq!(word(6), 1797908401);
        layout.size.cx = 1;
        assert!(frame.publish(20270112, cell, layout, &[4, 5, 6, 255], 1797908402));
        assert_eq!(word(0), 4);
        assert_eq!(word(1), 20270112);
        assert_eq!(word(17), 0);
        drop(frame);
        assert!((0..18).all(|i| word(i) == 0));
        unsafe {
            UnmapViewOfFile(reader).unwrap();
        }
    }
}
