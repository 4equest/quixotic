//! Recolors the folder icons of the installed Windows and links them into a
//! resource-only DLL. All files are written to the output folder.
mod shell;

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
    ptr::null_mut,
};
type H = *mut c_void;
type Name = *const u16;
const FOLDERS: [u16; 5] = [3, 4, 5, 6, 162];
const IMAGE: u16 = 3;
const GROUP: u16 = 14;
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(file: Name, h: H, flags: u32) -> H;
    fn FreeLibrary(lib: H) -> i32;
    fn FindResourceW(lib: H, name: Name, kind: Name) -> H;
    fn LoadResource(lib: H, res: H) -> H;
    fn SizeofResource(lib: H, res: H) -> u32;
    fn LockResource(res: H) -> *const u8;
    fn EnumResourceNamesW(
        lib: H,
        kind: Name,
        cb: extern "system" fn(H, Name, Name, isize) -> i32,
        arg: isize,
    ) -> i32;
    fn EnumResourceLanguagesW(
        lib: H,
        kind: Name,
        name: Name,
        cb: extern "system" fn(H, Name, Name, u16, isize) -> i32,
        arg: isize,
    ) -> i32;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn num(n: u16) -> Name {
    n as usize as Name
}
fn w(buf: &[u8], i: usize) -> u16 {
    u16::from_le_bytes(buf[i..i + 2].try_into().unwrap())
}
struct Module(H);
impl Module {
    fn load(path: &str) -> Self {
        let h = unsafe { LoadLibraryExW(wide(path).as_ptr(), null_mut(), 0x22) };
        assert!(!h.is_null(), "{path} {}", std::io::Error::last_os_error());
        Self(h)
    }
    fn read(&self, kind: u16, id: u16) -> &[u8] {
        unsafe {
            let h = FindResourceW(self.0, num(id), num(kind));
            assert!(!h.is_null(), "Missing {kind}/{id}");
            let size = SizeofResource(self.0, h) as usize;
            let p = LockResource(LoadResource(self.0, h));
            assert!(size > 0 && !p.is_null());
            std::slice::from_raw_parts(p, size)
        }
    }
    fn ids(&self, kind: u16) -> BTreeSet<u16> {
        extern "system" fn cb(_: H, _: Name, n: Name, a: isize) -> i32 {
            if n as usize <= 65535 {
                unsafe { (*(a as *mut BTreeSet<u16>)).insert(n as u16) };
            }
            1
        }
        let mut ids = BTreeSet::<u16>::new();
        assert_ne!(
            unsafe {
                EnumResourceNamesW(self.0, num(kind), cb, std::ptr::addr_of_mut!(ids) as isize)
            },
            0
        );
        ids
    }
    fn lang(&self, kind: u16, id: u16) -> u16 {
        extern "system" fn cb(_: H, _: Name, _: Name, lang: u16, a: isize) -> i32 {
            unsafe {
                (*(a as *mut Vec<u16>)).push(lang);
            }
            1
        }
        let mut langs = Vec::<u16>::new();
        assert_ne!(
            unsafe {
                EnumResourceLanguagesW(
                    self.0,
                    num(kind),
                    num(id),
                    cb,
                    std::ptr::addr_of_mut!(langs) as isize,
                )
            },
            0
        );
        assert_eq!(langs.len(), 1);
        langs[0]
    }
}
impl Drop for Module {
    fn drop(&mut self) {
        unsafe { FreeLibrary(self.0) };
    }
}
fn entries(group: &[u8]) -> impl Iterator<Item = &[u8]> {
    assert_eq!(
        (w(group, 0), w(group, 2), group.len()),
        (0, 1, 6 + 14 * w(group, 4) as usize)
    );
    group[6..].chunks_exact(14)
}
fn size(e: &[u8]) -> usize {
    assert_eq!(e[0], e[1]);
    if e[0] == 0 { 256 } else { e[0] as usize }
}
fn inspect(src: &Module) {
    let mut used = BTreeMap::<u16, Vec<u16>>::new();
    for g in src.ids(GROUP) {
        for e in entries(src.read(GROUP, g)) {
            used.entry(w(e, 12)).or_default().push(g);
        }
    }
    for g in FOLDERS {
        print!("Group {g}, lang {}   ", src.lang(GROUP, g));
        for e in entries(src.read(GROUP, g)) {
            let id = w(e, 12);
            let b = src.read(IMAGE, id);
            print!(
                "{}x{} {} id{}({})   ",
                size(e),
                w(e, 6),
                if b.starts_with(&[137, 80]) {
                    "png"
                } else {
                    "dib"
                },
                id,
                src.lang(IMAGE, id)
            );
            assert_eq!(used[&id].as_slice(), &[g], "shared {:?}", used[&id]);
        }
        println!();
    }
}

use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
fn convert(args: &[&str], data: &[u8]) -> Vec<u8> {
    let mut c = Command::new("magick.exe")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut stdin = c.stdin.take().unwrap();
    std::thread::scope(|s| {
        s.spawn(move || stdin.write_all(data).unwrap());
        let output = c.wait_with_output().unwrap();
        assert!(output.status.success());
        output.stdout
    })
}
fn png(n: usize, h: usize, data: &[u8]) -> Vec<u8> {
    assert_eq!(data.len(), n * h * 4);
    convert(
        &[
            "-size",
            &format!("{n}x{h}"),
            "-depth",
            "8",
            "rgba:-",
            "-strip",
            "-define",
            "png:exclude-chunks=date,time",
            "PNG32:-",
        ],
        data,
    )
}
fn raw(n: usize, data: &[u8]) -> Vec<u8> {
    if data.starts_with(&[137, 80]) {
        let buf = convert(&["png:-", "-depth", "8", "rgba:-"], data);
        assert_eq!(buf.len(), n * n * 4);
        return buf;
    }
    assert!(
        w(data, 0) == 40
            && w(data, 4) as usize == n
            && w(data, 8) as usize == 2 * n
            && w(data, 14) == 32
            && w(data, 16) == 0
    );
    let mut p = vec![0u8; n * n * 4];
    for (i, d) in p.chunks_exact_mut(4).enumerate() {
        let j = 40 + 4 * ((n - 1 - i / n) * n + i % n);
        d.copy_from_slice(&[data[j + 2], data[j + 1], data[j], data[j + 3]]);
    }
    p
}
fn blit(dst: &mut [u8], stride: usize, p: &[u8], n: usize, x: usize, y: usize) {
    for (i, d) in p.chunks_exact(4).enumerate() {
        let j = 4 * (stride * (y + i / n) + x + i % n);
        for c in 0..3 {
            dst[j + c] =
                ((d[c] as u32 * d[3] as u32 + dst[j + c] as u32 * (255 - d[3] as u32) + 127) / 255)
                    as u8;
        }
    }
}

type Rgb = [f32; 3];
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}
fn accent(t: f32) -> Rgb {
    mix([248., 89., 91.], [240., 117., 169.], t)
}
fn round(x: f32, y: f32, r: f32) -> f32 {
    let a = (r - x).max(0.);
    let b = (r - y).max(0.);
    r - (a * a + b * b).sqrt()
}
fn draw(g: u16, n: usize, src: &[u8], plain: &[u8]) -> Vec<u8> {
    let mut pixels = src.to_vec();
    // Match the occupied bounds of each Windows size variant. The outline,
    // partial coverage, alpha-only shadows and thumbnail slit remain untouched.
    let solid = src
        .chunks_exact(4)
        .enumerate()
        .filter(|(_, p)| p[3] > 127 && p[0] > 100)
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    let left = solid.iter().map(|i| i % n).min().unwrap() as f32;
    let right = (solid.iter().map(|i| i % n).max().unwrap() + 1) as f32;
    let bottom = (solid.iter().max().unwrap() / n + 1) as f32;
    let width = right - left;
    let front = g == 6;
    let row = |u: f32| {
        let x = (left + width * u).floor() as usize;
        let y = (0..n)
            .find(|y| {
                let j = 4 * (y * n + x);
                src[j + 3] > 127
                    && src[j] > 110
                    && (front || (src[j + 1] >= 185 && src[j + 2] >= 53))
            })
            .unwrap_or(0);
        y as f32
    };
    let mut high = row(0.75);
    let mut low = row(0.25);
    if g == 162 {
        let base = plain;
        assert_eq!(base.len(), src.len());
        for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
            let j = i * 4;
            let white = ((src[j + 2] as f32 - 155.) / 60.).clamp(0., 1.);
            for c in 0..3 {
                p[c] =
                    (src[j + c] as f32 * white + base[j + c] as f32 * (1. - white)).round() as u8;
            }
        }
        return pixels;
    }
    let shadow = [15., 15., 17.];
    if !front && g != 5 && low < high {
        std::mem::swap(&mut low, &mut high);
    }
    let thickness = if n <= 32 {
        0.86
    } else {
        (width * 0.015).max(1.0)
    };
    let radius = (width * 0.054).max(1.3);
    let samples = if n <= 64 { 8 } else { 4 };
    for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
        if p[3] == 0 {
            p[0..3].fill(0);
            continue;
        }
        if front && p[0] < 100 {
            p[0..3].copy_from_slice(&[8, 8, 9]);
            continue;
        }
        let mut sum = [0.; 3];
        for dy in 0..samples {
            for dx in 0..samples {
                let x = (i % n) as f32 + (dx as f32 + 0.5) / samples as f32;
                let y = (i / n) as f32 + (dy as f32 + 0.5) / samples as f32;
                let u = (x - left) / width;
                let h = (bottom - y) / width;
                let t = u - 0.58 * h;
                let side = (x - left).min(right - x);
                let mut b = accent(u * 0.88 + (0.58 - h) * 0.35);
                if g == 5 {
                    b = mix(b, shadow, ((0.62 - h) * 0.58).clamp(0., 0.34));
                } else {
                    let join = ((u - 0.325) * 7.0).clamp(0., 1.);
                    let top = low + (high - low) * join * join * (3. - 2. * join);
                    let yd = y - top;
                    let edge = round(side, yd.min(bottom - y), radius);
                    if edge >= thickness + (if front { 0.32 } else { 0. }) {
                        let light = h * 0.9 + (1. - u) * 0.35;
                        let mut body = mix([18., 21., 23.], [50., 50., 53.], light);
                        if t > 0.435 {
                            body = mix(body, shadow, 0.43);
                        }
                        if t > 0.59 {
                            body = mix(body, [54., 54., 57.], 0.25);
                        }
                        let color = accent((0.72 - h) * 1.15 + u * 0.15);
                        let stripe = if n <= 24 {
                            t > 0.65
                        } else {
                            t > 0.718 || (0.625..0.665).contains(&t)
                        };
                        if stripe {
                            body = color;
                        }
                        b = body;
                    } else if front || yd >= 0.0 {
                        b = accent(u * 0.93 + (0.55 - h) * 0.15);
                    }
                }
                for c in 0..3 {
                    sum[c] += b[c];
                }
            }
        }
        for c in 0..3 {
            p[c] = (sum[c] / (samples * samples) as f32).round() as u8;
        }
    }
    pixels
}

const DLL: &str = "QuixoticFolders.dll";
fn icon(n: usize, source: &[u8], data: &[u8]) -> Vec<u8> {
    if source.starts_with(&[137, 80]) {
        return png(n, n, data);
    }
    // Retain the size-specific bitmap header and monochrome AND mask.
    let mut dib = source.to_vec();
    for (i, p) in data.chunks_exact(4).enumerate() {
        let j = 40 + 4 * ((n - 1 - i / n) * n + i % n);
        dib[j..j + 4].copy_from_slice(&[p[2], p[1], p[0], p[3]]);
    }
    dib
}
// Numeric resource names are intentional. RC's ICON directive auto-assigns
// RT_ICON IDs, which risks redirecting unrelated items in the original module.
fn record(data: &mut Vec<u8>, kind: u16, id: u16, lang: u16, bytes: &[u8]) {
    data.extend((bytes.len() as u32).to_le_bytes());
    data.extend(32u32.to_le_bytes());
    let flags = if kind == 0 { 0 } else { 0x1030 };
    for field in [65535, kind, 65535, id, 0, 0, flags, lang, 0, 0, 0, 0] {
        data.extend(field.to_le_bytes());
    }
    data.extend(bytes);
    while data.len() % 4 != 0 {
        data.push(0)
    }
}
type Assets = BTreeMap<(u16, usize), Vec<u8>>;
fn generate(src: &Module) -> (Vec<u8>, Assets) {
    let mut res = vec![];
    let mut images = Assets::new();
    record(&mut res, 0, 0, 0, &[]);
    for g in FOLDERS {
        let mut group = src.read(GROUP, g).to_vec();
        for e in group[6..].chunks_exact_mut(14) {
            let id = w(e, 12);
            let n = size(e);
            let input = src.read(IMAGE, id);
            let original = raw(n, input);
            let plain = images.get(&(3, n)).map(|a| a.as_slice()).unwrap_or(&[]);
            let pixels = draw(g, n, &original, plain);
            let bytes = icon(n, input, &pixels);
            e[8..12].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
            record(&mut res, IMAGE, id, src.lang(IMAGE, id), &bytes);
            assert!(images.insert((g, n), pixels).is_none());
        }
        record(&mut res, GROUP, g, src.lang(GROUP, g), &group);
    }
    (res, images)
}
#[link(name = "user32")]
unsafe extern "system" {
    fn LoadImageW(module: H, name: Name, kind: u32, w: i32, h: i32, flags: u32) -> H;
    fn GetIconInfo(icon: H, info: *mut IconInfo) -> i32;
    fn DestroyIcon(icon: H) -> i32;
}
#[repr(C)]
#[derive(Default)]
struct IconInfo {
    is_icon: i32,
    x: u32,
    y: u32,
    mask: H,
    color: H,
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn GetObjectW(obj: H, n: i32, p: H) -> i32;
    fn DeleteObject(obj: H) -> i32;
}
fn check_icon(lib: H, g: u16, n: usize) {
    let mut info = IconInfo::default();
    let mut bitmap = [0i32; 8];
    unsafe {
        let h = LoadImageW(lib, num(g), 1, n as i32, n as i32, 0);
        assert!(
            !h.is_null() && GetIconInfo(h, &mut info) != 0,
            "Failed LoadImageW {g} {n}"
        );
        assert!(GetObjectW(info.color, 32, bitmap.as_mut_ptr().cast()) > 0);
        assert_eq!(bitmap[1..3], [n as i32, n as i32]);
        DeleteObject(info.mask);
        DeleteObject(info.color);
        DestroyIcon(h);
    }
}
fn check(src: &Module, lib: &Module, assets: &Assets) {
    assert_eq!(lib.ids(GROUP), FOLDERS.into_iter().collect());
    let mut ids = BTreeSet::new();
    let mut pixels = 0;
    for g in FOLDERS {
        assert_eq!(src.lang(GROUP, g), lib.lang(GROUP, g));
        let original = src.read(GROUP, g);
        let group = lib.read(GROUP, g);
        assert_eq!(group.len(), original.len());
        for (a, b) in entries(original).zip(entries(group)) {
            assert_eq!(&a[..8], &b[..8]);
            assert_eq!(&a[12..], &b[12..]);
            let id = w(b, 12);
            assert!(ids.insert(id));
            let n = size(b);
            let before = src.read(IMAGE, id);
            let after = lib.read(IMAGE, id);
            assert_eq!(src.lang(IMAGE, id), lib.lang(IMAGE, id));
            assert_eq!(
                after.len(),
                u32::from_le_bytes(b[8..12].try_into().unwrap()) as usize
            );
            let new = raw(n, after);
            assert_eq!(new, assets[&(g, n)]);
            let old = raw(n, before);
            assert!(new != old);
            assert!(
                new.iter()
                    .skip(3)
                    .step_by(4)
                    .eq(old.iter().skip(3).step_by(4))
            );
            if before[0] == 40 {
                assert_eq!(&before[40 + 4 * n * n..], &after[40 + 4 * n * n..]);
            }
            check_icon(lib.0, g, n);
            pixels += n * n;
        }
    }
    assert_eq!(lib.ids(IMAGE), ids);
    assert_eq!(ids.len(), 40);
    println!(
        "OK, 5 groups, 40 RT_ICON IDs, {pixels} alpha samples, matching masks, pixels and 40 Windows LoadImageW sizes."
    );
}
fn preview(images: &Assets) {
    let stride = 1350;
    let height = 360;
    let mut sheet = [20, 22, 23, 255].repeat(stride * height);
    for (i, g) in FOLDERS.into_iter().enumerate() {
        let mut x = 7 + 270 * i;
        for n in [256, 64, 48, 40, 32, 24, 20, 16] {
            blit(
                &mut sheet,
                stride,
                &images[&(g, n)],
                n,
                x,
                if n == 256 { 12 } else { 302 - n / 2 },
            );
            if n != 256 {
                x += n + 2;
            }
        }
    }
    fs::write("preview.png", png(stride, height, &sheet)).unwrap();
}
fn main() {
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new(env!("QUIXOTIC_THEME_OUT"))
    );
    let src = Module::load(&format!(
        r"{}\SystemResources\imageres.dll.mun",
        std::env::var("SystemRoot").unwrap()
    ));
    let action = std::env::args().nth(1).unwrap();
    if let Some(shell_action) = action.strip_prefix("Shell") {
        shell::run(&src, shell_action);
        return;
    }
    inspect(&src);
    if action == "Survey" {
        return;
    }
    let (res, images) = generate(&src);
    if action == "Preview" {
        preview(&images);
        composite(&images);
        return;
    }
    if action == "Build" {
        fs::write(r"tmp\art.res", res).unwrap();
        let ok = Command::new("link.exe")
            .args([
                "/nologo",
                "/DLL",
                "/NOENTRY",
                "/NODEFAULTLIB",
                "/Brepro",
                "/MACHINE:X64",
                r"/OUT:tmp\QuixoticFolders.dll",
                r"tmp\art.res",
            ])
            .status()
            .unwrap();
        assert!(ok.success());
        {
            let lib = Module::load(r".\tmp\QuixoticFolders.dll");
            check(&src, &lib, &images);
        }
        preview(&images);
        composite(&images);
        fs::copy(r"tmp\QuixoticFolders.dll", DLL).unwrap();
    } else {
        assert_eq!(action, "Check");
    }
    let lib = Module::load(r".\QuixoticFolders.dll");
    check(&src, &lib, &images);
}

// A local placeholder for the insert between RT_GROUP_ICON 5 and 6.
// It shows the layering without asking Explorer for a thumbnail.
fn composite(images: &Assets) {
    const STRIDE: usize = 1280;
    let mut sheet = [20, 22, 23, 255].repeat(STRIDE * 300);
    for row in sheet.chunks_exact_mut(STRIDE * 4) {
        row[2 * STRIDE..].copy_from_slice(&[244, 242, 241, 255].repeat(STRIDE / 2))
    }
    for offset in [0, STRIDE / 2] {
        blit(&mut sheet, STRIDE, &images[&(3, 256)], 256, offset + 24, 28);
        for (n, x, y) in [
            (256, 280, 28),
            (64, 550, 40),
            (48, 558, 125),
            (32, 566, 196),
            (16, 574, 241),
        ] {
            let mut insert = vec![0; n * n * 4];
            for (i, p) in insert.chunks_exact_mut(4).enumerate() {
                let x = (i % n) as f32 / n as f32;
                let y = (i / n) as f32 / n as f32;
                let rect = |x: f32, y: f32, l: f32, t: f32, r: f32, b: f32| {
                    x >= l && x < r && y >= t && y < b
                };
                if !rect(x, y, 0.145, 0.120, 0.84, 0.69) {
                    continue;
                }
                let mut c = [255, 247, 245, 255];
                if rect(x, y, 0.165, 0.14, 0.82, 0.67) {
                    c = [57, 48, 61, 255];
                    if (x - 0.61).powi(2) + (y - 0.28).powi(2) < 0.0085 {
                        c = [255, 189, 163, 255];
                    }
                    if y > 0.29 + (x - 0.41).abs() * 0.87 {
                        c = [201, 100, 130, 255];
                    }
                    if y > 0.33 + (x - 0.755).abs() * 0.59 {
                        c = [130, 78, 100, 255];
                    }
                    if y > 0.41 + (x - 0.19).abs() * 0.39 {
                        c = [89, 60, 84, 255];
                    }
                }
                p.copy_from_slice(&c);
            }
            for layer in [&images[&(5, n)], &insert, &images[&(6, n)]] {
                blit(&mut sheet, STRIDE, layer, n, x + offset, y);
            }
        }
    }
    fs::write("composite.png", png(STRIDE, 300, &sheet)).unwrap();
}
