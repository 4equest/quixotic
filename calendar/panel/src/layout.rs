use crate::data::Day;
use windows::Win32::{
    Foundation::{POINT, RECT, SIZE},
    Graphics::Gdi::*,
    UI::{HiDpi::*, WindowsAndMessaging::GetCursorPos},
};

pub const HEADER: f32 = 44.;
pub const ROW: f32 = 36.;
const FOOT: f32 = 28.;
const WIDTH: f32 = 304.;
const COMPACT_WIDTH: f32 = 240.;

pub fn agenda_top(day: &Day) -> f32 {
    HEADER + if day.holiday.is_some() { ROW } else { 0. }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub size: SIZE,
    pub origin: POINT,
    pub dpi: u32,
    pub rows: usize,
}

fn placement(cell: RECT, work: RECT, dpi: u32, day: &Day) -> Option<Layout> {
    if !(72..=768).contains(&dpi)
        || cell.left >= cell.right
        || cell.top >= cell.bottom
        || cell.left >= work.right
        || cell.right <= work.left
        || cell.bottom <= work.top
        || cell.top >= work.bottom
    {
        return None;
    }
    let px = |dip: f32| (dip * dpi as f32 / 96.).round() as i32;
    let gap = px(6.);
    let inset = px(8.);
    let left = work.left + inset;
    let right = work.right - inset;
    let top = work.top + inset;
    let bottom = work.bottom - inset;
    let desired = if day.count == 0 { COMPACT_WIDTH } else { WIDTH };
    let width = px(desired).min(right - left);
    if width < px(COMPACT_WIDTH) {
        return None;
    }
    let center = cell.left + (cell.right - cell.left) / 2;
    let x = (center - width / 2).clamp(left, right - width);
    // The card follows the date even over the calendar grid. Keep the selected
    // cell exposed and prefer above whenever both directions fit the same rows.
    for rows in (0..=day.events.len()).rev() {
        if rows == 0 && day.count > 0 {
            break;
        }
        let footer = if day.stale.is_some() || day.count > rows {
            FOOT
        } else {
            0.
        };
        let height = px(agenda_top(day) + ROW * rows.max(1) as f32 + footer);
        if !crate::card::fits(width, height) {
            continue;
        }
        let y = if cell.top - gap - height >= top {
            cell.top - gap - height
        } else if cell.bottom + gap + height <= bottom {
            cell.bottom + gap
        } else {
            continue;
        };
        return Some(Layout {
            size: SIZE {
                cx: width,
                cy: height,
            },
            origin: POINT { x, y },
            dpi,
            rows,
        });
    }
    None
}

fn work_area(monitor: HMONITOR) -> Option<(RECT, u32)> {
    unsafe {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(monitor, &mut info).ok().ok()?;
        let (mut x, mut y) = (0, 0);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y).ok()?;
        Some((info.rcWork, x))
    }
}

pub fn at_cell(cell: RECT, day: &Day) -> Option<Layout> {
    let monitor = unsafe { MonitorFromRect(&cell, MONITOR_DEFAULTTONULL) };
    let (work, dpi) = work_area(monitor)?;
    placement(cell, work, dpi, day)
}

pub fn preview(day: &Day) -> Option<Layout> {
    let mut pointer = POINT::default();
    unsafe {
        GetCursorPos(&mut pointer).ok()?;
    }
    let monitor = unsafe { MonitorFromPoint(pointer, MONITOR_DEFAULTTOPRIMARY) };
    let (work, dpi) = work_area(monitor)?;
    let mut layout = placement(
        RECT {
            left: work.right - 1,
            top: work.bottom - 1,
            right: work.right,
            bottom: work.bottom,
        },
        work,
        dpi,
        day,
    )?;
    layout.origin.x = work.left + (work.right - work.left - layout.size.cx) / 2;
    layout.origin.y = work.top + (work.bottom - work.top - layout.size.cy) / 2;
    Some(layout)
}

pub fn simulated(dpi: u32, day: &Day) -> Layout {
    let work = RECT {
        left: -2560,
        top: 0,
        right: 0,
        bottom: 1380,
    };
    let cell = RECT {
        left: -434,
        top: 1112,
        right: -366,
        bottom: 1172,
    };
    placement(cell, work, dpi, day).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::Lang;
    fn sample(count: usize, stale: bool) -> Day {
        crate::data::sample("20270111", count, stale, Lang::En)
    }
    #[test]
    fn holiday_has_its_own_row_even_on_empty_days() {
        let mut day = sample(0, false);
        let holiday = simulated(120, &day);
        day.holiday = None;
        let normal = simulated(120, &day);
        assert_eq!(holiday.size.cx, 300);
        assert_eq!(holiday.size.cy, 145);
        assert_eq!(normal.size.cy, 100);
        assert_eq!(holiday.rows, 0);
    }
    #[test]
    fn centered_over_the_cell_on_negative_coordinate_monitors() {
        for dpi in [96, 120, 144, 192] {
            let l = simulated(dpi, &sample(20, true));
            let gap = (6. * dpi as f32 / 96.).round() as i32;
            assert_eq!(l.size.cx, 304 * dpi as i32 / 96);
            assert_eq!(l.origin.x + l.size.cx / 2, -400);
            assert_eq!(l.origin.y + l.size.cy, 1112 - gap);
            assert!(l.origin.y >= 0);
            assert_eq!(l.rows, 8);
        }
    }
    #[test]
    fn near_top_left_flips_below_and_limits_rows() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 355,
        };
        let anchor = RECT {
            left: 10,
            top: 10,
            right: 62,
            bottom: 60,
        };
        let l = placement(anchor, work, 120, &sample(20, false)).unwrap();
        assert_eq!(l.origin.x, 10);
        assert_eq!(l.origin.y, anchor.bottom + 8);
        assert!(l.rows > 0 && l.rows < 8);
        assert!(l.origin.y + l.size.cy < work.bottom);
    }
    #[test]
    fn near_right_edge_clamps_to_work_area_and_follows_day() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1000,
        };
        let cell = RECT {
            left: 1852,
            right: 1912,
            top: 800,
            bottom: 858,
        };
        let a = placement(cell, work, 144, &sample(0, false)).unwrap();
        assert_eq!(a.origin.x + a.size.cx, work.right - 12);
        assert_eq!(a.origin.y + a.size.cy, cell.top - 9);
        let cell = RECT {
            left: 1300,
            right: 1360,
            ..cell
        };
        let b = placement(cell, work, 144, &sample(0, false)).unwrap();
        assert_eq!(b.origin.x + b.size.cx / 2, 1330);
        assert_eq!(a.origin.y, b.origin.y);
    }
    #[test]
    fn hide_when_neither_vertical_direction_fits() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 640,
            bottom: 208,
        };
        let cell = RECT {
            left: 300,
            right: 340,
            top: 80,
            bottom: 125,
        };
        assert!(placement(cell, work, 144, &sample(0, false)).is_none());
        assert!(placement(RECT::default(), work, 96, &sample(0, false)).is_none());
        assert!(
            placement(
                RECT {
                    top: 220,
                    bottom: 260,
                    ..cell
                },
                work,
                96,
                &sample(0, false)
            )
            .is_none()
        );
    }
}
