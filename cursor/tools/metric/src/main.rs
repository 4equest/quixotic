//! Read-only DXGI pointer diagnostics. The mandatory desktop resource handle
//! is discarded immediately. Never map, copy, query, or render its pixels.
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::HMODULE,
        Graphics::{Direct3D::D3D_DRIVER_TYPE_UNKNOWN, Direct3D11::*, Dxgi::*},
        System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
        UI::HiDpi::*,
    },
    core::{Interface, Result},
};

fn box_size(
    s: &DXGI_OUTDUPL_POINTER_SHAPE_INFO,
    bytes: &[u8],
    threshold: u8,
) -> Option<(usize, usize)> {
    let (w, h, p) = (s.Width as usize, s.Height as usize, s.Pitch as usize);
    if h.checked_mul(p)? > bytes.len() || w == 0 || h == 0 {
        return None;
    }
    let mono = s.Type == 1;
    if mono && (!h.is_multiple_of(2) || w.div_ceil(8) > p) || !mono && w * 4 > p {
        return None;
    }
    let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
    for y in 0..if mono { h / 2 } else { h } {
        for x in 0..w {
            let i = y * p + x * 4;
            let visible = match s.Type {
                1 => {
                    let mask = 0x80 >> (x % 8);
                    let pos = y * p + x / 8;
                    bytes[pos] & mask == 0 || bytes[pos + p * h / 2] & mask != 0
                }
                2 => bytes[i + 3] >= threshold,
                4 => bytes[i + 3] == 0 || bytes[i..i + 3] != [0; 3],
                _ => return None,
            };
            if visible {
                l = l.min(x);
                t = t.min(y);
                r = r.max(x + 1);
                b = b.max(y + 1);
            }
        }
    }
    Some((r.saturating_sub(l), b.saturating_sub(t)))
}
fn size(pair: Option<(usize, usize)>) -> String {
    pair.map_or_else(|| "?".into(), |(w, h)| format!("{w}x{h}"))
}
fn pointer(dup: &IDXGIOutputDuplication, n: u32) -> Result<String> {
    let mut bytes = vec![0; n as usize];
    let mut shape = DXGI_OUTDUPL_POINTER_SHAPE_INFO::default();
    let mut actual = 0;
    unsafe {
        dup.GetFramePointerShape(n, bytes.as_mut_ptr().cast(), &mut actual, &mut shape)?;
    }
    bytes.truncate(actual as usize);
    let h = if shape.Type == 1 {
        shape.Height / 2
    } else {
        shape.Height
    };
    Ok(format!(
        "type={} canvas={}x{} visible={} alpha128={} hotspot={},{}",
        shape.Type,
        shape.Width,
        h,
        size(box_size(&shape, &bytes, 1)),
        size(box_size(&shape, &bytes, 128)),
        shape.HotSpot.x,
        shape.HotSpot.y
    ))
}
// DXGI timestamps come from QPC. A first frame may predate measurement.
struct Clock {
    start: i64,
    hz: i64,
}
impl Clock {
    fn new() -> Result<Self> {
        let (mut start, mut hz) = (0, 0);
        unsafe {
            QueryPerformanceFrequency(&mut hz)?;
            QueryPerformanceCounter(&mut start)?;
        }
        Ok(Self { start, hz })
    }
    fn ms(&self, tick: i64) -> u64 {
        let ticks = tick.saturating_sub(self.start).max(0);
        (ticks as u128 * 1000 / self.hz as u128) as u64
    }
}
#[derive(Default)]
struct Trace {
    since: Option<u64>,
    previous: u64,
    current: String,
    sampled: bool,
}
impl Trace {
    fn event(&mut self, ms: u64, visible: bool, shape: Option<String>) -> Option<String> {
        let cached = shape.is_none();
        let changed = shape.as_ref().is_some_and(|s| *s != self.current);
        if let Some(value) = shape {
            self.current = value;
        }
        if !visible {
            let since = self.since.take()?;
            return Some(format!(
                "hidden shown_ms={} previous_ms={}",
                ms.saturating_sub(since),
                ms.saturating_sub(self.previous)
            ));
        }
        let (age, previous) = if let Some(since) = self.since {
            if !changed {
                return None;
            }
            (ms.saturating_sub(since), ms.saturating_sub(self.previous))
        } else {
            self.since = Some(ms);
            (0, 0)
        };
        self.previous = ms;
        let shape = if self.current.is_empty() {
            "shape=pending"
        } else {
            self.sampled = true;
            self.current.as_str()
        };
        Some(format!(
            "shown {shape} shown_ms={age} previous_ms={previous} cached={cached}"
        ))
    }
}
struct Display {
    id: String,
    dup: IDXGIOutputDuplication,
    trace: Trace,
}
impl Display {
    fn check(&mut self, clock: &Clock, start: Instant) -> Result<()> {
        let mut f = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut unused = None;
        let result = unsafe { self.dup.AcquireNextFrame(1, &mut f, &mut unused) };
        drop(unused);
        if let Err(e) = result {
            if e.code() == DXGI_ERROR_WAIT_TIMEOUT {
                return Ok(());
            }
            return Err(e);
        }
        let received = start.elapsed().as_millis();
        let shape = if f.PointerShapeBufferSize > 0 && f.PointerShapeBufferSize <= 16 * 1024 * 1024
        {
            Some(pointer(&self.dup, f.PointerShapeBufferSize))
        } else {
            None
        };
        unsafe {
            self.dup.ReleaseFrame()?;
        }
        if f.LastMouseUpdateTime != 0 {
            let tick = clock.ms(f.LastMouseUpdateTime);
            if let Some(line) = self.trace.event(
                tick,
                f.PointerPosition.Visible.as_bool(),
                shape.transpose()?,
            ) {
                println!("+{tick:06}ms {} {line} received_ms={received}", self.id);
            }
        }
        Ok(())
    }
}
fn outputs() -> Result<Vec<Display>> {
    let mut all = vec![];
    unsafe {
        let fac: IDXGIFactory1 = CreateDXGIFactory1()?;
        for i in 0..16 {
            let Ok(adapter) = fac.EnumAdapters1(i) else {
                break;
            };
            for j in 0..16 {
                let Ok(output) = adapter.EnumOutputs(j) else {
                    break;
                };
                let desc = output.GetDesc()?;
                if !desc.AttachedToDesktop.as_bool() {
                    continue;
                }
                let id = format!("output[{i},{j}]");
                let r = desc.DesktopCoordinates;
                let (mut dx, mut dy) = (0, 0);
                let _ = GetDpiForMonitor(desc.Monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                println!(
                    "{id} {}x{} effective_dpi={dx}",
                    r.right - r.left,
                    r.bottom - r.top
                );
                let mut dev = None;
                D3D11CreateDevice(
                    &adapter,
                    D3D_DRIVER_TYPE_UNKNOWN,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_FLAG(0),
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut dev),
                    None,
                    None,
                )?;
                let output: IDXGIOutput1 = output.cast()?;
                let dup = match output.DuplicateOutput(dev.as_ref().unwrap()) {
                    Ok(v) => v,
                    Err(e) => {
                        eprintln!("{id} duplication unavailable {:?}", e.code());
                        continue;
                    }
                };
                all.push(Display {
                    id,
                    dup,
                    trace: Trace::default(),
                });
            }
        }
    }
    Ok(all)
}
fn main() -> Result<()> {
    let limit = std::env::args()
        .nth(1)
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(8)
        .clamp(1, 180);
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let mut all = outputs()?;
    let clock = Clock::new()?;
    let start = Instant::now();
    while !all.is_empty() && start.elapsed() < Duration::from_secs(limit) {
        if let Err(e) = all.iter_mut().try_for_each(|d| d.check(&clock, start)) {
            if e.code() != DXGI_ERROR_ACCESS_LOST {
                return Err(e);
            }
            // Secure-desktop and display transitions invalidate duplications.
            // Drop everything before attempting another normal desktop session.
            eprintln!("+{:06}ms DXGI reset", start.elapsed().as_millis());
            drop(all);
            std::thread::sleep(Duration::from_millis(900));
            all = outputs()?;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    for d in all {
        if !d.trace.sampled {
            println!(
                "+{:06}ms {} no visible separate pointer sample",
                start.elapsed().as_millis(),
                d.id
            )
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn event_clock_clamps_initial_timestamp() {
        let c = Clock {
            start: 10_000_000,
            hz: 10_000_000,
        };
        assert_eq!(c.ms(9_900_000), 0);
        assert_eq!(c.ms(10_450_000), 45);
    }
    #[test]
    fn rapid_shape_change_and_reentry() {
        let mut trace = Trace::default();
        assert!(
            trace
                .event(55, true, Some("small".into()))
                .unwrap()
                .contains("shown_ms=0")
        );
        assert_eq!(trace.event(56, true, None), None);
        assert_eq!(trace.event(57, true, Some("small".into())), None);
        let event = trace.event(62, true, Some("large".into())).unwrap();
        assert_eq!(event, "shown large shown_ms=7 previous_ms=7 cached=false");
        assert_eq!(
            trace.event(75, false, None).unwrap(),
            "hidden shown_ms=20 previous_ms=13"
        );
        assert_eq!(trace.event(80, false, None), None);
        assert_eq!(
            trace.event(95, true, None).unwrap(),
            "shown large shown_ms=0 previous_ms=0 cached=true"
        );
    }
    #[test]
    fn visible_before_first_measurement() {
        let mut trace = Trace::default();
        assert!(
            trace
                .event(1, true, None)
                .unwrap()
                .contains("shape=pending")
        );
        assert!(!trace.sampled);
        assert!(
            trace
                .event(8, true, Some("arrow".into()))
                .unwrap()
                .contains("shown_ms=7")
        );
        assert!(trace.sampled);
    }
    #[test]
    fn color_alpha() {
        let mut s = DXGI_OUTDUPL_POINTER_SHAPE_INFO {
            Width: 4,
            Height: 3,
            Pitch: 20,
            Type: 2,
            ..Default::default()
        };
        let mut bytes = [0; 60];
        bytes[7] = 1;
        bytes[51] = 128;
        assert_eq!(box_size(&s, &bytes, 1), Some((2, 3)));
        assert_eq!(box_size(&s, &bytes, 128), Some((1, 1)));
        s.Type = 4;
        assert_eq!(box_size(&s, &bytes, 1), Some((4, 3)));
        assert_eq!(box_size(&s, &bytes[..20], 1), None);
    }
    #[test]
    fn bw_masks() {
        let s = DXGI_OUTDUPL_POINTER_SHAPE_INFO {
            Width: 8,
            Height: 4,
            Pitch: 1,
            Type: 1,
            ..Default::default()
        };
        assert_eq!(box_size(&s, &[0x7f, 255, 0, 1], 1), Some((8, 2)));
        assert_eq!(box_size(&s, &[255, 255, 0, 0], 1), Some((0, 0)));
    }
}
