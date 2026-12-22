//! Each FreeDiskSpace pair is the only source of measurements. A private
//! Rainmeter environment entry preserves a ratio across DLL / skin reloads.
use super::{Ptr, get_option};
use std::sync::OnceLock;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> Ptr;
    fn GetProcessTimes(
        process: Ptr,
        created: *mut u64,
        exited: *mut u64,
        kernel: *mut u64,
        user: *mut u64,
    ) -> i32;
}
fn session() -> Option<&'static str> {
    static KEY: OnceLock<Option<String>> = OnceLock::new();
    KEY.get_or_init(|| {
        let (mut birth, mut exit, mut kernel, mut user) = (0, 0, 0, 0);
        // FILETIME is two u32 words in little-endian order.
        let ok = unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut birth,
                &mut exit,
                &mut kernel,
                &mut user,
            )
        };
        (ok != 0 && birth != 0).then(|| format!("{}-{birth}", std::process::id()))
    })
    .as_deref()
}
fn read_saved(value: &str, owner: &str) -> Option<f64> {
    let (stored, ratio) = value.split_once(':')?;
    let ratio = ratio.parse::<f64>().ok()?;
    (stored == owner && (0.0..=1.0).contains(&ratio)).then_some(ratio)
}
fn origin(key: &str, ratio: f64) -> f64 {
    let Some(owner) = session() else { return ratio };
    if let Ok(value) = std::env::var(key)
        && let Some(saved) = read_saved(&value, owner)
    {
        return saved;
    }
    // Windows synchronizes process environment changes. The key is fixed and
    // the value numeric. A child cannot use it as its own starting point.
    #[cfg(windows)]
    unsafe {
        std::env::set_var(key, format!("{owner}:{ratio}"))
    }
    ratio
}
fn ratio(total: &str, used: &str) -> Option<f64> {
    let total = total.parse::<f64>().ok()?;
    let used = used.parse::<f64>().ok()?;
    (total.is_finite() && total > 0.0 && used.is_finite() && (0.0..=total).contains(&used))
        .then(|| used / total)
}
const EMPTY: &str = "Rectangle 0,0,1,1 | Fill Color 0,0,0,0 | StrokeWidth 0";
const GROWTH: &str = "255,165,166";
fn color(text: &str) -> Option<&str> {
    let mut parts = text.split(',');
    (parts
        .by_ref()
        .take(3)
        .filter(|p| p.trim().parse::<u8>().is_ok())
        .count()
        == 3
        && parts.next().is_none())
    .then_some(text)
}
pub struct Gauge {
    key: String,
    color: String,
    start: Option<f64>,
}
impl Gauge {
    /// `growth` is an R,G,B color for space used since Rainmeter started.
    pub fn new(drive: &str, growth: &str) -> Option<Self> {
        let &[letter] = drive.as_bytes() else {
            return None;
        };
        if !letter.is_ascii_alphabetic() {
            return None;
        }
        Some(Self {
            key: format!("QUIXOTIC_DRIVE_START_{}", drive.to_ascii_uppercase()),
            color: color(growth).unwrap_or(GROWTH).to_string(),
            start: None,
        })
    }
    pub fn update(&mut self, rm: Ptr) -> (f64, String) {
        let total = get_option(rm, "TotalValue");
        let used = get_option(rm, "UsedValue");
        let Some(current) = ratio(&total, &used) else {
            return (-20., EMPTY.to_string());
        };
        let start = *self.start.get_or_insert_with(|| origin(&self.key, current));
        let scale = get_option(rm, "Scale")
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .unwrap_or(1.)
            .clamp(0.52, 1.8);
        visual(start, current, scale, &self.color)
    }
}
// Numeric result = x position of the white marker. String result = overlay.
// Keep the original Bar meter responsible for the exact level. Only the accent
// is widened for small differences, capped at either end of the original track.
fn visual(start: f64, current: f64, s: f64, growth: &str) -> (f64, String) {
    let width = (270. * s).floor();
    let height = (5. * s).floor().max(1.);
    let pos = start * width;
    let marker = (pos - (1.35 * s).max(1.) / 2.).clamp(0., width - (1.35 * s).max(1.));
    let gap = (current - start) * width;
    // Suppress filesystem bookkeeping noise below 0.01 percentage point.
    if (current - start).abs() + f64::EPSILON < 0.0001 {
        return (marker, EMPTY.to_string());
    }
    let span = gap.abs().max(2.75 * s.max(1.));
    let (left, right, color) = if gap > 0. {
        (pos, (pos + span).min(width), growth)
    } else {
        ((pos - span).max(0.), pos, "246,217,226,95")
    };
    let y = (3. * s).floor();
    let shape = format!(
        "Rectangle {left:.3},{y:.3},{:.3},{height:.3} | Fill Color {color} | StrokeWidth 0",
        right - left
    );
    (marker, shape)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_invalid_totals_and_missing_drives() {
        for (a, b) in [
            ("0", "0"),
            ("", "2"),
            ("10", "-1"),
            ("5", "6"),
            ("inf", "1"),
            ("NaN", "0"),
            ("5", "NaN"),
            ("[CTotal]", "33"),
        ] {
            assert_eq!(ratio(a, b), None);
        }
        assert_eq!(ratio("1024", "0"), Some(0.));
        assert_eq!(ratio("100", "100"), Some(1.));
        assert_eq!(ratio("400", "100"), Some(0.25));
        for bad in ["", "CD", "1", "é", "C:"] {
            assert!(Gauge::new(bad, "").is_none());
        }
        assert_eq!(Gauge::new("z", "").unwrap().color, GROWTH);
        assert_eq!(Gauge::new("C", "1, 2,3").unwrap().color, "1, 2,3");
        for bad in ["1,2", "1,2,3,4", "1,2,256", "0 | Fill"] {
            assert_eq!(Gauge::new("C", bad).unwrap().color, GROWTH);
        }
    }
    #[test]
    fn reload_uses_process_origin_only() {
        let key = format!("QUIXOTIC_TEST_{}", std::process::id());
        assert_eq!(origin(&key, 0.32), 0.32);
        assert_eq!(origin(&key, 0.81), 0.32);
        let old = std::env::var(&key).unwrap();
        assert_eq!(read_saved(&old, "other-process"), None);
        assert_eq!(read_saved("abc:NaN", "abc"), None);
        assert_eq!(read_saved("abc:1.01", "abc"), None);
        unsafe { std::env::remove_var(key) };
    }
    #[test]
    fn preserve_level_and_show_delta_direction() {
        assert_eq!(visual(0.4, 0.4, 1., GROWTH), (107.325, EMPTY.to_string()));
        assert_eq!(visual(0.4, 0.400001, 1., GROWTH).1, EMPTY);
        assert!(
            visual(0.4, 0.4001, 1., GROWTH)
                .1
                .contains("108.000,3.000,2.750,5.000")
        );
        assert!(
            visual(0.4, 0.2, 1., GROWTH)
                .1
                .contains("54.000,3.000,54.000,5.000")
        );
        assert!(
            visual(0.4, 0.6, 1., GROWTH)
                .1
                .contains("108.000,3.000,54.000,5.000")
        );
        for s in [0.52_f64, 1., 1.25, 1.8] {
            for a in [0., 0.0001, 0.5, 0.9999, 1.] {
                for b in [0., 0.5, 1.] {
                    let (x, shape) = visual(a, b, s, GROWTH);
                    assert!(x >= 0. && x + 1.35 * s <= (270. * s).floor() + 1e-8);
                    let nums: Vec<f64> = shape
                        .split_whitespace()
                        .nth(1)
                        .unwrap()
                        .split(',')
                        .map(|v| v.parse().unwrap())
                        .collect();
                    assert!(
                        nums[0] >= 0.
                            && nums[2] >= 0.
                            && nums[0] + nums[2] <= (270. * s).floor() + 0.002
                    );
                }
            }
        }
    }
}
