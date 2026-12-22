//! Builds the .ico files from svg\ and checks them with the Windows icon loaders.
//! Build.ps1 runs this from the output folder. Requires ImageMagick with librsvg.
use std::ffi::c_void;
use std::fs;
use std::process::Command;
use std::ptr::null_mut;

const SIZES: [u16; 17] = [
    16, 20, 24, 28, 32, 36, 40, 44, 48, 56, 60, 64, 72, 80, 96, 128, 256,
];
struct Art {
    file: &'static str,
    english: &'static str,
    japanese: &'static str,
    /// Accent color that every SVG of this icon must contain.
    color: &'static str,
}
const fn art(
    file: &'static str,
    english: &'static str,
    japanese: &'static str,
    color: &'static str,
) -> Art {
    Art {
        file,
        english,
        japanese,
        color,
    }
}
const ICONS: [Art; 11] = [
    art("documents", "Documents", "書類", "#F8595B"),
    art("development", "Development", "開発", "#F56376"),
    art("downloads", "Downloads", "ダウンロード", "#F26F97"),
    art("archive", "Archive", "保管", "#F075A9"),
    art("pictures", "Pictures", "写真", "#F56376"),
    art("music", "Music", "音楽", "#F075A9"),
    art("videos", "Videos", "動画", "#F8595B"),
    art("desktop", "Desktop", "デスクトップ", "#F56376"),
    art("links", "Links", "リンク", "#F26F97"),
    art("favorites", "Favorites", "お気に入り", "#F075A9"),
    art("games", "Games", "ゲーム", "#F8595B"),
];
type Handle = *mut c_void;

#[repr(C)]
#[derive(Default)]
struct IconInfo {
    icon: i32,
    x: u32,
    y: u32,
    mask: Handle,
    color: Handle,
}
#[repr(C)]
#[derive(Default)]
struct Bitmap {
    kind: i32,
    width: i32,
    height: i32,
    stride: i32,
    planes: u16,
    bits: u16,
    data: Handle,
}
#[link(name = "user32")]
unsafe extern "system" {
    fn CreateIconFromResourceEx(
        buf: *mut u8,
        len: u32,
        icon: i32,
        ver: u32,
        w: i32,
        h: i32,
        flags: u32,
    ) -> Handle;
    fn LoadImageW(
        module: Handle,
        name: *const u16,
        kind: u32,
        w: i32,
        h: i32,
        flags: u32,
    ) -> Handle;
    fn GetIconInfo(icon: Handle, info: *mut IconInfo) -> i32;
    fn DestroyIcon(icon: Handle) -> i32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn GetObjectW(obj: Handle, len: i32, data: *mut c_void) -> i32;
    fn DeleteObject(obj: Handle) -> i32;
}

fn check_handle(icon: Handle, n: i32) -> bool {
    if icon.is_null() {
        return false;
    }
    let mut info = IconInfo::default();
    let mut bitmap = Bitmap::default();
    // Both loaders are used without LR_SHARED. GetIconInfo returns two additional
    // bitmaps owned by this process, including when a dimension check fails.
    unsafe {
        let ok = GetIconInfo(icon, &mut info) != 0
            && info.icon != 0
            && !info.color.is_null()
            && !info.mask.is_null()
            && GetObjectW(
                info.color,
                size_of::<Bitmap>() as i32,
                (&mut bitmap as *mut Bitmap).cast(),
            ) != 0
            && bitmap.width == n
            && bitmap.height == n
            && bitmap.planes == 1
            && bitmap.bits == 32;
        for h in [info.mask, info.color] {
            if !h.is_null() {
                DeleteObject(h);
            }
        }
        DestroyIcon(icon);
        ok
    }
}
fn u16at(data: &[u8], n: usize) -> u16 {
    u16::from_le_bytes(data[n..n + 2].try_into().unwrap())
}
fn u32at(data: &[u8], n: usize) -> usize {
    u32::from_le_bytes(data[n..n + 4].try_into().unwrap()) as usize
}
fn valid(data: &[u8], path: &str) -> bool {
    if data.len() < 6 + 16 * SIZES.len()
        || !data.starts_with(&[0, 0, 1, 0])
        || u16at(data, 4) as usize != SIZES.len()
    {
        return false;
    }
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let mut cursor = 6 + 16 * SIZES.len();
    for (index, size) in SIZES.iter().copied().enumerate() {
        let rec = 6 + index * 16;
        if data[rec..rec + 4] != [size as u8, size as u8, 0, 0]
            || u16at(data, rec + 4) != 1
            || u16at(data, rec + 6) != 32
        {
            return false;
        }
        let n = size as usize;
        let length = u32at(data, rec + 8);
        if u32at(data, rec + 12) != cursor || length < 40 || length > data.len() - cursor {
            return false;
        }
        let frame = &data[cursor..cursor + length];
        cursor += length;
        if size == 256 {
            if !frame.starts_with(b"\x89PNG\r\n\x1a\n") || frame[16..24] != [0, 0, 1, 0, 0, 0, 1, 0]
            {
                return false;
            }
        } else {
            if u32at(frame, 0) != 40
                || u32at(frame, 4) != n
                || u32at(frame, 8) != n * 2
                || u16at(frame, 14) != 32
                || length != 40 + n * (n * 4 + n.div_ceil(32) * 4)
            {
                return false;
            }
            let pixels = &frame[40..40 + n * n * 4];
            let alpha = |x: usize, y: usize| pixels[4 * (y * n + x) + 3];
            if alpha(0, 0) != 0 || alpha(n / 2, n / 2) < 250 {
                return false;
            }
        }
        let mut bytes = frame.to_vec();
        let side = n as i32;
        // Decode each actual directory entry, then also exercise Windows'
        // complete ICO selection with a request for this exact frame size.
        unsafe {
            let icon = CreateIconFromResourceEx(
                bytes.as_mut_ptr(),
                length as u32,
                1,
                0x30000,
                side,
                side,
                0,
            );
            if !check_handle(icon, side) {
                return false;
            }
            let full = LoadImageW(null_mut(), wide.as_ptr(), 1, side, side, 0x10);
            if !check_handle(full, side) {
                return false;
            }
        }
    }
    cursor == data.len()
}

fn magick() -> Command {
    let mut tool = Command::new(env!("QUIXOTIC_MAGICK"));
    tool.arg("-regard-warnings");
    tool.env("MAGICK_TEMPORARY_PATH", r"build");
    tool
}
fn artwork(name: &str, size: u16) -> String {
    let folder = match size {
        0..=20 => "svg/small",
        21..=36 => "svg/medium",
        _ => "svg",
    };
    format!("{}/{folder}/{name}.svg", env!("QUIXOTIC_ART_ROOT"))
}
fn build(icon: &Art, path: &str) {
    let name = icon.file;
    let mut tool = magick();
    for size in SIZES {
        let src = artwork(name, size);
        let source = fs::read_to_string(&src).expect("SVG missing");
        assert!(
            source.contains(icon.color)
                && source.contains(&format!("<title>{}</title>", icon.english)),
            "unexpected source {src}"
        );
        tool.args([
            "(",
            "-background",
            "none",
            &src,
            "-resize",
            &format!("{size}x{size}"),
            "-alpha",
            "on",
            "-depth",
            "8",
            "-strip",
            ")",
        ]);
    }
    assert!(
        tool.arg(path).status().unwrap().success(),
        "image conversion failed for {name}"
    );
}
fn sheet(width: u32, height: u32) -> Command {
    let mut tool = magick();
    tool.args(["-size", &format!("{width}x{height}"), "xc:#101313"]);
    tool.args([
        "-font",
        "C:/Windows/Fonts/meiryo.ttc",
        "-gravity",
        "NorthWest",
    ]);
    tool
}
fn label(tool: &mut Command, x: i32, y: i32, text: &str, points: i32, color: &str) {
    tool.args([
        "-gravity",
        "North",
        "-fill",
        color,
        "-pointsize",
        &points.to_string(),
    ]);
    tool.args([
        "-annotate",
        &format!("{x:+}{y:+}"),
        text,
        "-gravity",
        "NorthWest",
    ]);
}
/// Places the frame that Windows would pick for this size, without resampling.
fn frame(tool: &mut Command, name: &str, size: u16, cx: i32, cy: i32) {
    let index = SIZES.iter().position(|&s| s == size).unwrap();
    let half = i32::from(size) / 2;
    tool.args([
        "(",
        &format!("assets/{name}.ico[{index}]"),
        ")",
        "-geometry",
    ]);
    tool.args([&format!("{:+}{:+}", cx - half, cy - half), "-composite"]);
}
fn save(mut tool: Command, path: &str) {
    assert!(
        tool.args(["-strip", path]).status().unwrap().success(),
        "{path}"
    );
}
fn overview(path: &str, title: fn(&Art) -> &'static str) {
    const WIDTH: i32 = 1000;
    let mut tool = sheet(WIDTH as u32, 640);
    for (i, icon) in ICONS.iter().enumerate() {
        let (row, column) = (i as i32 / 4, i as i32 % 4);
        // The last row has three icons and is centered.
        let columns = if row == 2 { 3 } else { 4 };
        let cx = WIDTH / 2 + (2 * column - columns + 1) * 120;
        let y = 24 + row * 205;
        frame(&mut tool, icon.file, 128, cx, y + 72);
        label(
            &mut tool,
            cx - WIDTH / 2,
            y + 150,
            title(icon),
            18,
            "#E4E6E6",
        );
    }
    save(tool, path);
}
fn sizes(path: &str) {
    const WIDTH: i32 = 1000;
    let mut tool = sheet(WIDTH as u32, 500);
    tool.args(["-fill", "#F1F2F2", "-draw", "rectangle 0,250 1000,500"]);
    for (row, name) in ["downloads", "pictures", "downloads", "pictures"]
        .iter()
        .enumerate()
    {
        let cy = 62 + row as i32 * 125;
        let color = if row < 2 { "#BBC1C1" } else { "#34373A" };
        for (size, cx) in [
            (96, 90),
            (64, 230),
            (48, 350),
            (40, 460),
            (32, 560),
            (24, 655),
            (20, 745),
            (16, 830),
        ] {
            frame(&mut tool, name, size, cx, cy);
            if row % 2 == 0 {
                label(
                    &mut tool,
                    cx - WIDTH / 2,
                    cy + 52,
                    &size.to_string(),
                    13,
                    color,
                );
            }
        }
    }
    save(tool, path);
}
fn main() {
    let action = std::env::args().nth(1).unwrap_or_default();
    if action == "--images" {
        overview("icons.png", |icon| icon.english);
        overview("icons.ja.png", |icon| icon.japanese);
        sizes("sizes.png");
        return;
    }
    let verify = action == "--check";
    if !verify {
        fs::create_dir_all("assets").unwrap();
    }
    for icon in &ICONS {
        let name = icon.file;
        let path = format!("assets/{name}.ico");
        if !verify {
            build(icon, &path);
        }
        let bytes = fs::read(&path).unwrap();
        assert!(valid(&bytes, &path), "bad Windows ICO: {name}");
        let mut bad = bytes.clone();
        bad[22] = 16;
        assert!(!valid(&bad, &path), "duplicate dimensions not rejected");
        assert!(
            !valid(&bytes[..bytes.len() - 1], &path),
            "truncated frame not rejected"
        );
        println!(
            "PASS {name}: {} frames (native per-resource + full ICO)",
            SIZES.len()
        );
    }
}
