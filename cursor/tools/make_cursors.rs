//! Draws the multi-resolution .cur files into assets\ below the current folder.
//! Optional arguments select glyphs. No external artwork or fonts are used.
use std::fs;
type Pt = (f64, f64);
// Windows picks the 32px frame on low-density displays, where the regular
// scale would look too small. The grab hands keep one scale at every size.
fn scale(name: &str, size: usize) -> f64 {
    if size == 32 && !matches!(name, "grab" | "grabbing") {
        0.82
    } else {
        0.65
    }
}
const GLYPHS: [(&str, usize, usize); 19] = [
    ("arrow", 2, 2),
    ("hand", 11, 3),
    ("no", 16, 16),
    ("text", 16, 16),
    ("help", 2, 2),
    ("appstarting", 2, 2),
    ("wait", 16, 16),
    ("crosshair", 16, 16),
    ("pen", 4, 28),
    ("sizens", 16, 16),
    ("sizewe", 16, 16),
    ("sizenwse", 16, 16),
    ("sizenesw", 16, 16),
    ("move", 16, 16),
    ("up", 16, 3),
    ("pin", 11, 3),
    ("person", 11, 3),
    ("grab", 16, 16),
    ("grabbing", 16, 16),
];
const INK: [u8; 3] = [16, 19, 19];
const PINK: [u8; 3] = [240, 118, 171];
const WHITE: [u8; 3] = [252, 253, 254];
const ARROW: &[Pt] = &[
    (2.4, 2.1),
    (21.3, 17.0),
    (13.8, 18.1),
    (18.25, 26.6),
    (13.2, 29.2),
    (8.8, 20.6),
    (3.0, 26.2),
];
const PALM: &[Pt] = &[
    (5.0, 15.3),
    (10.0, 17.5),
    (10.0, 10.5),
    (23.9, 12.0),
    (26.9, 14.5),
    (26.1, 22.8),
    (23.5, 28.7),
    (12.8, 28.7),
    (11.0, 25.6),
    (5.0, 18.2),
];

fn line((x, y): Pt, (a, b): Pt, (c, d): Pt) -> f64 {
    let (dx, dy) = (c - a, d - b);
    let t = (((x - a) * dx + (y - b) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
    ((x - a - dx * t).powi(2) + (y - b - dy * t).powi(2)).sqrt()
}

fn polygon(p: Pt, vertices: &[Pt]) -> f64 {
    let mut a = *vertices.last().unwrap();
    let mut inside = false;
    let mut distance = f64::INFINITY;
    for &b in vertices {
        distance = distance.min(line(p, a, b));
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        a = b;
    }
    if inside { -distance } else { distance }
}

// Both poses use a fixed palm hotspot. The cuff stays in place while the
// fingertips spread or curl, so pressing the button doesn't displace the hand.
fn grasp(p: Pt, closed: bool) -> (f64, bool) {
    const BASE: &[Pt] = &[
        (7.6, 14.1),
        (25.8, 14.1),
        (26.0, 19.8),
        (22.9, 25.5),
        (22.9, 28.4),
        (11.5, 28.4),
        (11.5, 25.6),
        (7.1, 21.0),
    ];
    let mut d = polygon(p, BASE);
    if closed {
        // Four knuckles, with a partly overlapping thumb.
        for (x, y, radius) in [
            (9.4, 10.3, 2.7),
            (14.2, 8.8, 2.7),
            (19.3, 9.2, 2.65),
            (24.0, 10.9, 2.45),
        ] {
            d = d.min(line(p, (x, y), (x, 17.8)) - radius);
        }
        for (x, y) in [(11.8, 13.0), (16.8, 12.7), (21.7, 13.8)] {
            d = d.max(0.76 - line(p, (x, 6.0), (x, y)));
        }
        d = d.min(line(p, (7.4, 16.0), (12.0, 21.5)) - 3.25);
        d = d.max(0.83 - line(p, (5.8, 13.5), (11.5, 17.1)));
    } else {
        // Individual rounded fingertips splay away from the palm.
        for (tip, base, radius) in [
            ((7.1, 7.0), (10.0, 17.0), 2.0),
            ((14.0, 4.2), (15.0, 17.0), 2.05),
            ((21.2, 5.8), (19.9, 17.0), 2.0),
            ((27.4, 9.9), (23.6, 18.9), 1.9),
            ((3.7, 15.4), (11.5, 22.8), 2.15),
        ] {
            d = d.min(line(p, tip, base) - radius);
        }
    }
    (d, line(p, (14.7, 24.2), (19.7, 24.2)) <= 1.15)
}

fn glyph(name: &str, p @ (x, y): Pt) -> (f64, bool) {
    match name {
        "grab" => grasp(p, false),
        "grabbing" => grasp(p, true),
        "arrow" => (
            polygon(p, ARROW),
            line(p, (11.5, 20.), (14.8, 26.4)) <= 1.04,
        ),
        "hand" => {
            let mut d = polygon(p, PALM).min(line(p, (5.7, 16.), (12.7, 24.6)) - 2.17);
            for (cx, top, bottom, radius) in [
                (11.2, 4.4, 19., 2.37),
                (15.95, 10.8, 19., 2.33),
                (20.45, 12., 19., 2.2),
                (24.7, 14., 19., 2.17),
            ] {
                d = d.min(line(p, (cx, top), (cx, bottom)) - radius);
            }
            (d, line(p, (16.4, 22.8), (20.5, 22.8)) <= 1.2)
        }
        "no" => {
            let radius = ((x - 16.).powi(2) + (y - 16.).powi(2)).sqrt();
            let slash = line(p, (8.0, 8.0), (24., 24.));
            (
                ((radius - 11.6).abs() - 1.78).min(slash - 2.05),
                slash <= 1.03,
            )
        }
        "text" => {
            let column = line(p, (16., 5.), (16., 27.)) - 1.15;
            let cap = line((x, y.min(32. - y)), (11.9, 4.8), (20.1, 4.8)) - 1.27;
            (column.min(cap), y < 6.25)
        }
        _ => extra(name, p),
    }
}

// All points are in the same 32-unit system as the original artwork.
// The wait ring is stationary. The working arrow keeps its tip.
fn ring(x: f64, y: f64, r: f64, t: f64) -> (f64, bool) {
    let band = ((x * x + y * y).sqrt() - r).abs();
    (band - t, band < t * 0.62 && (x >= 0. || y < 0.5 * x))
}

fn resize((x, y): Pt, extent: f64, head: f64) -> (f64, bool) {
    let u = x.abs();
    let v = y.abs();
    let shaft = line((u, v), (0., 0.), (extent - 2.5, 0.)) - 1.37;
    let tip = line((u, v), (extent - head, head), (extent, 0.)) - 1.46;
    (shaft.min(tip), u <= 2.15 && v <= 1.34)
}

fn extra(name: &str, p @ (x, y): Pt) -> (f64, bool) {
    let (u, v) = (x - 16., y - 16.);
    match name {
        "wait" => ring(u, v, 9.6, 2.35),
        "appstarting" | "help" => {
            let base = glyph("arrow", p);
            // Keep the badge outline inside the 32 px canvas without moving the tip.
            let p @ (x, y) = (x + 1.3, y - 2.55);
            let (d, pink) = if name == "appstarting" {
                ring(x - 25.2, y - 6.8, 4.8, 1.7)
            } else {
                // The hook and its dot stay clear of the pointer tip and edge.
                let q = (x - 24., y - 5.8);
                let arc = if q.1 <= 0. || q.0 > 0. {
                    ((q.0 * q.0 + q.1 * q.1).sqrt() - 4.).abs()
                } else {
                    f64::INFINITY
                };
                let hook = arc
                    .min(line(p, (20., 5.8), (20., 5.9)))
                    .min(line(p, (27.25, 8.15), (24., 10.6)))
                    .min(line(p, (24., 10.6), (24., 11.3)))
                    - 1.47;
                let dot = (q.0 * q.0 + (y - 15.25).powi(2)).sqrt() - 1.44;
                (hook.min(dot), dot <= 0. || y < 4.6)
            };
            if d < base.0 { (d, pink) } else { base }
        }
        "crosshair" => {
            let (a, b) = (u.abs(), v.abs());
            let d = line((a.max(b), a.min(b)), (3.7, 0.), (12.5, 0.)) - 0.94;
            let dot = (u * u + v * v).sqrt() - 1.22;
            (d.min(dot), dot < 0.)
        }
        "pen" => {
            const NIB: &[Pt] = &[
                (2.8, 29.2),
                (5.15, 21.1),
                (22.8, 3.45),
                (28.55, 9.2),
                (10.9, 26.85),
            ];
            (
                polygon(p, NIB),
                x - y < -14.0 || ((9.4..=12.05).contains(&(x - y))),
            )
        }
        "sizens" => resize((v, u), 11.98, 4.6),
        "sizewe" => resize((u, v), 11.98, 4.6),
        "sizenwse" => resize(
            (
                (u + v) * std::f64::consts::FRAC_1_SQRT_2,
                (v - u) * std::f64::consts::FRAC_1_SQRT_2,
            ),
            14.0,
            4.6,
        ),
        "sizenesw" => resize(
            (
                (u - v) * std::f64::consts::FRAC_1_SQRT_2,
                (u + v) * std::f64::consts::FRAC_1_SQRT_2,
            ),
            14.0,
            4.6,
        ),
        "move" => {
            let horiz = resize((u, v), 12.25, 3.05);
            let vert = resize((v, u), 12.25, 3.05);
            (horiz.0.min(vert.0), u * u + v * v < 4.5)
        }
        "up" => {
            let d = polygon(
                (u, y),
                &[
                    (0., 2.),
                    (9.25, 13.6),
                    (3.1, 13.6),
                    (3.1, 28.),
                    (-3.1, 28.),
                    (-3.1, 13.6),
                    (-9.25, 13.6),
                ],
            );
            (d, y > 22. && y < 25.5)
        }
        "pin" | "person" => {
            let hand = glyph("hand", p);
            let a = x - 28.3;
            let y = y - 2.9;
            let badge = if name == "pin" {
                let r = (a * a + (y - 4.6).powi(2)).sqrt();
                let d = (r - 4.9).min(polygon((a, y), &[(-4.4, 6.6), (4.4, 6.6), (0., 12.2)]));
                (d, r < 2.18)
            } else {
                let head = (a * a + (y - 2.45).powi(2)).sqrt() - 2.8;
                let shoulders = ((a * a + (y - 11.55).powi(2)).sqrt() - 5.22).max(y - 10.7);
                (head.min(shoulders), head < 0.)
            };
            if badge.0 < hand.0 { badge } else { hand }
        }
        _ => unreachable!(),
    }
}

fn sample(name: &str, anchor: Pt, scale: f64, size: usize, x: usize, y: usize) -> [u8; 4] {
    const N: usize = 8;
    let mut sum = [0u32; 4];
    for row in 0..N {
        for col in 0..N {
            let unit = 32. / (N * size) as f64;
            let p = (
                (x * N + col) as f64 * unit + unit / 2.,
                (y * N + row) as f64 * unit + unit / 2.,
            );
            let point = (
                anchor.0 + (p.0 - anchor.0) / scale,
                anchor.1 + (p.1 - anchor.1) / scale,
            );
            let (d, accent) = glyph(name, point);
            let outline = if name == "text" { 1.0 } else { 1.31 };
            let (color, alpha) = if d < 0. {
                (if accent { PINK } else { INK }, 255)
            } else if d < outline {
                (WHITE, 255)
            } else if d < outline + 0.57 {
                (INK, 130)
            } else {
                continue;
            };
            for i in 0..3 {
                sum[i] += color[2 - i] as u32 * alpha;
            }
            sum[3] += alpha;
        }
    }
    let mut bgra = [0; 4];
    if sum[3] > 0 {
        for i in 0..3 {
            bgra[i] = ((sum[i] + sum[3] / 2) / sum[3]) as u8;
        }
        bgra[3] = ((sum[3] + 32) / 64) as u8;
    }
    bgra
}

fn dib(name: &str, anchor: Pt, scale: f64, size: usize) -> Vec<u8> {
    let stride = size.div_ceil(32) * 4;
    let mut mask = vec![0; stride * size];
    let mut bytes = Vec::new();
    for field in [
        40u32,
        size as u32,
        size as u32 * 2,
        0x00200001,
        0,
        (size * size * 4) as u32,
        0,
        0,
        0,
        0,
    ] {
        bytes.extend(field.to_le_bytes());
    }
    for row in 0..size {
        for x in 0..size {
            let pixel = sample(name, anchor, scale, size, x, size - 1 - row);
            if pixel[3] == 0 {
                mask[row * stride + x / 8] |= 0x80 >> (x % 8);
            }
            bytes.extend(pixel);
        }
    }
    bytes.extend(mask);
    bytes
}

const SIZES: [usize; 10] = [32, 40, 48, 56, 64, 72, 80, 96, 112, 128];
fn main() -> std::io::Result<()> {
    let requested: Vec<_> = std::env::args().skip(1).collect();
    fs::create_dir_all("assets")?;
    for (name, x, y) in GLYPHS {
        if !requested.is_empty() && !requested.iter().any(|s| s == name) {
            continue;
        }
        let mut dir = vec![0, 0, 2, 0, SIZES.len() as u8, 0];
        let mut data = vec![];
        for size in SIZES {
            let bitmap = dib(name, (x as f64, y as f64), scale(name, size), size);
            dir.extend([size as u8, size as u8, 0, 0]);
            for c in [x, y] {
                dir.extend((((c * size + 16) / 32) as u16).to_le_bytes());
            }
            dir.extend((bitmap.len() as u32).to_le_bytes());
            dir.extend(((6 + SIZES.len() * 16 + data.len()) as u32).to_le_bytes());
            data.extend(bitmap);
        }
        dir.extend(data);
        fs::write(format!("assets/{name}.cur"), dir)?;
    }
    Ok(())
}

#[test]
fn frames_match_their_roles() {
    // A width/height or diagonal swap passes a generic hotspot check.
    // Match every DIB to the drawing for that role and nominal DPI.
    for (name, x, y) in GLYPHS {
        let asset = fs::read(format!("assets/{name}.cur")).unwrap();
        for (index, size) in SIZES.into_iter().enumerate() {
            let record = &asset[6 + 16 * index..][..16];
            let begin = u32::from_le_bytes(record[12..16].try_into().unwrap()) as usize;
            let length = u32::from_le_bytes(record[8..12].try_into().unwrap()) as usize;
            let expected = dib(name, (x as f64, y as f64), scale(name, size), size);
            assert!(
                &asset[begin..begin + length] == expected,
                "wrong drawing for {name} at {size}px"
            );
            if matches!(name, "appstarting" | "help" | "pin" | "person") {
                // DIB rows are bottom-up. Check the badge area away from the tip.
                let last = 40 + (size - 1) * size * 4;
                assert!(
                    (size / 2..size).all(|col| expected[last + col * 4 + 3] == 0),
                    "cropped {name} at {size}px"
                );
            }
        }
    }
}
