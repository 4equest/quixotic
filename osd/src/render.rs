//! DPI-independent drawing on a premultiplied DIB. A layered window receives
//! the finished pixels in one call and never takes input or activation.
use crate::{
    Card,
    audio::Volume,
    lang::Lang,
    twinkle::{DisplayChange, Metric},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::*,
        },
        UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow},
    },
    core::{Error, Owned, PCWSTR, Result, w},
};

const BLACK: u32 = 0x101313;
const TRACK: u32 = 0x232525;
const PINK: u32 = 0xf076ab;
const MUTED: u32 = 0xf85858;
const FRAME: u32 = 0x134b6e;

const CYAN: u32 = 0x3dddd8;
const TEXT: u32 = 0xd7d7d7;
const HEAD: f32 = 42.;
const ROW: f32 = 34.;

pub fn dimensions(card: &Card) -> (f32, f32) {
    match card {
        Card::Volume(_) => (312., 84.),
        Card::Screens(change) => (
            if change.metric == Metric::Both {
                436.
            } else {
                364.
            },
            HEAD + ROW * change.displays.len() as f32 + 8.,
        ),
    }
}
fn color(rgb: u32, alpha: f32) -> D2D1_COLOR_F {
    let f = |component: u32| (component & 255) as f32 / 255.;
    D2D1_COLOR_F {
        r: f(rgb >> 16),
        g: f(rgb >> 8),
        b: f(rgb),
        a: alpha,
    }
}
fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

pub struct Renderer {
    lang: Lang,
    factory: ID2D1Factory,
    icon: IDWriteTextFormat,
    header: IDWriteTextFormat,
    value: IDWriteTextFormat,
    device: IDWriteTextFormat,
    display: IDWriteTextFormat,
}

// The first installed family wins. DirectWrite would otherwise fall back per
// glyph without telling us which face was used.
const TEXT_FONTS: [PCWSTR; 3] = [
    w!("Hiragino Kaku Gothic ProN"),
    w!("Yu Gothic UI"),
    w!("Segoe UI"),
];
const HEADER_FONTS: [PCWSTR; 3] = [
    w!("Hiragino Kaku Gothic ProN W5"),
    w!("Yu Gothic UI"),
    w!("Segoe UI"),
];
const NUMBER_FONTS: [PCWSTR; 2] = [w!("Inter"), w!("Segoe UI")];
// Windows 10 has the MDL2 set, with the same code points.
const ICON_FONTS: [PCWSTR; 2] = [w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets")];

fn installed(factory: &IDWriteFactory, families: &[PCWSTR]) -> Result<PCWSTR> {
    unsafe {
        let mut fonts = None;
        factory.GetSystemFontCollection(&mut fonts, false)?;
        if let Some(fonts) = fonts {
            for &family in families {
                let (mut index, mut found) = (0, windows::core::BOOL(0));
                fonts.FindFamilyName(family, &mut index, &mut found)?;
                if found.as_bool() {
                    return Ok(family);
                }
            }
        }
        Ok(w!("Segoe UI"))
    }
}

fn format(
    factory: &IDWriteFactory,
    lang: Lang,
    families: &[PCWSTR],
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
    right: bool,
) -> Result<IDWriteTextFormat> {
    unsafe {
        let text = factory.CreateTextFormat(
            installed(factory, families)?,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            lang.pick(w!("ja-JP"), w!("en-US")),
        )?;
        text.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        text.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        if right {
            text.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
        }
        let ellipsis = factory.CreateEllipsisTrimmingSign(&text)?;
        text.SetTrimming(
            &DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            },
            &ellipsis,
        )?;
        Ok(text)
    }
}

impl Renderer {
    pub fn new(lang: Lang) -> Result<Self> {
        unsafe {
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Self {
                lang,
                factory: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                icon: format(
                    &write,
                    lang,
                    &ICON_FONTS,
                    24.,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    false,
                )?,
                header: format(
                    &write,
                    lang,
                    &HEADER_FONTS,
                    13.,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    false,
                )?,
                value: format(
                    &write,
                    lang,
                    &NUMBER_FONTS,
                    16.,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    true,
                )?,
                device: format(
                    &write,
                    lang,
                    &TEXT_FONTS,
                    11.5,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    false,
                )?,
                display: format(
                    &write,
                    lang,
                    &NUMBER_FONTS,
                    13.,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    false,
                )?,
            })
        }
    }

    pub fn render(&self, card: &Card, dpi: u32, active: (i32, i32)) -> Result<Bitmap> {
        let (width, height) = dimensions(card);
        let scale = dpi as f32 / 96.;
        let bitmap = Bitmap::new(SIZE {
            cx: (width * scale).round() as i32,
            cy: (height * scale).round() as i32,
        })?;
        unsafe {
            let target = self
                .factory
                .CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: dpi as f32,
                    dpiY: dpi as f32,
                    ..Default::default()
                })?;
            target.BindDC(
                bitmap.dc,
                &RECT {
                    right: bitmap.size.cx,
                    bottom: bitmap.size.cy,
                    ..Default::default()
                },
            )?;
            target.SetDpi(dpi as f32, dpi as f32);
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = target.CreateSolidColorBrush(&color(TEXT, 1.), None)?;
            let draw = Draw {
                target,
                brush,
                fonts: self,
            };
            draw.target.BeginDraw();
            let half = 0.5 / scale;
            let body = rect(
                half,
                half,
                bitmap.size.cx as f32 / scale - half,
                bitmap.size.cy as f32 / scale - half,
            );
            if matches!(card, Card::Screens(_)) {
                draw.target.Clear(Some(&color(BLACK, 0.)));
                let frame = D2D1_ROUNDED_RECT {
                    rect: body,
                    radiusX: 9.,
                    radiusY: 9.,
                };
                draw.brush.SetColor(&color(BLACK, 0.96));
                draw.target.FillRoundedRectangle(&frame, &draw.brush);
                draw.target
                    .DrawRoundedRectangle(&frame, draw.ink(FRAME), 2. * half, None);
            } else {
                draw.target.Clear(Some(&color(BLACK, 0.945)));
                draw.target
                    .DrawRectangle(&body, draw.ink(FRAME), 2. * half, None);
            }
            let accent = match card {
                Card::Volume(v) if v.muted => MUTED,
                _ => PINK,
            };
            let glyph = match card {
                Card::Volume(v) if v.muted => "\u{e74f}",
                Card::Volume(v) => match v.level {
                    0 => "\u{e992}",
                    1..=33 => "\u{e993}",
                    34..=66 => "\u{e994}",
                    _ => "\u{e995}",
                },
                Card::Screens(s) if s.metric == Metric::Contrast => "\u{e7a1}",
                Card::Screens(s) if s.metric == Metric::Both => "\u{e7f4}",
                Card::Screens(_) => "\u{e706}",
            };
            let icon_height = if matches!(card, Card::Screens(_)) {
                HEAD
            } else {
                height
            };
            draw.text(glyph, &self.icon, rect(19., 1., 51., icon_height), accent);
            match card {
                Card::Volume(v) => draw.volume(v, accent),
                Card::Screens(displays) => draw.displays(displays, active, width, 1. / scale),
            }
            draw.target.EndDraw(None, None)?;
        }
        Ok(bitmap)
    }
}

struct Draw<'a> {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    fonts: &'a Renderer,
}

impl Draw<'_> {
    fn ink(&self, rgb: u32) -> &ID2D1SolidColorBrush {
        unsafe {
            self.brush.SetColor(&color(rgb, 1.));
        }
        &self.brush
    }
    fn fill(&self, bounds: D2D_RECT_F, rgb: u32) {
        unsafe {
            self.target.FillRectangle(&bounds, self.ink(rgb));
        }
    }
    fn text(&self, text: &str, font: &IDWriteTextFormat, bounds: D2D_RECT_F, rgb: u32) {
        let run = text.encode_utf16().collect::<Vec<_>>();
        unsafe {
            self.target.DrawText(
                &run,
                font,
                &bounds,
                self.ink(rgb),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    fn bar(&self, left: f32, right: f32, center: f32, level: u8, rgb: u32) {
        self.fill(rect(left, center - 2., right, center + 2.), TRACK);
        let end = left + (right - left) * (level as f32 / 100.);
        if level > 0 {
            self.fill(rect(left, center - 2., end, center + 2.), rgb);
        }
    }
    fn volume(&self, v: &Volume, accent: u32) {
        self.text(
            if v.muted {
                self.fonts.lang.pick("ミュート", "Muted")
            } else {
                self.fonts.lang.pick("音量", "Volume")
            },
            &self.fonts.header,
            rect(62., 10., 210., 34.),
            TEXT,
        );
        self.text(
            &format!("{}%", v.level),
            &self.fonts.value,
            rect(210., 10., 293., 34.),
            accent,
        );
        self.bar(62., 293., 42., v.level, accent);
        let name = if v.name.is_empty() {
            self.fonts.lang.pick("既定の出力", "Default output")
        } else {
            &v.name
        };
        self.text(name, &self.fonts.device, rect(62., 50., 293., 73.), TEXT);
    }
    fn displays(&self, change: &DisplayChange, active: (i32, i32), width: f32, line: f32) {
        let lang = self.fonts.lang;
        let brightness = lang.pick("明るさ", "Brightness");
        let contrast = lang.pick("コントラスト", "Contrast");
        self.text(
            match change.metric {
                Metric::Brightness => brightness,
                Metric::Contrast => contrast,
                Metric::Both => lang.pick("モニター", "Displays"),
            },
            &self.fonts.header,
            rect(53., 1., 177., HEAD),
            TEXT,
        );
        let end = width - 18.;
        if change.metric == Metric::Both {
            self.text(
                brightness,
                &self.fonts.device,
                rect(185., 1., 290., HEAD),
                TEXT,
            );
            self.text(
                contrast,
                &self.fonts.device,
                rect(308., 1., end, HEAD),
                TEXT,
            );
        }
        self.fill(rect(18., HEAD, end, HEAD + line), TRACK);
        for (i, row) in change.displays.iter().enumerate() {
            let y = HEAD + ROW * (i as f32 + 0.5);
            let selected = (row.x, row.y) == active;
            let accent = if selected { PINK } else { CYAN };
            self.text(
                &format!("{:02}", i + 1),
                &self.fonts.display,
                rect(19., y - 12., 43., y + 12.),
                accent,
            );
            self.text(
                if row.name.is_empty() {
                    lang.pick("ディスプレイ", "Display")
                } else {
                    &row.name
                },
                &self.fonts.display,
                rect(47., y - 12., 175., y + 12.),
                TEXT,
            );
            let draw_metric = |start: f32, right: f32, level: Option<u8>| {
                if let Some(value) = level {
                    self.bar(start, right - 53., y, value, accent);
                }
                let label = level.map_or_else(|| "—".into(), |value| format!("{value}%"));
                self.text(
                    &label,
                    &self.fonts.value,
                    rect(right - 51., y - 12., right, y + 12.),
                    TEXT,
                );
            };
            match change.metric {
                Metric::Brightness => draw_metric(185., end, row.brightness),
                Metric::Contrast => draw_metric(185., end, row.contrast),
                Metric::Both => {
                    draw_metric(185., 293., row.brightness);
                    draw_metric(308., end, row.contrast);
                }
            }
        }
    }
}

pub struct Bitmap {
    dc: HDC,
    _dib: Owned<HBITMAP>,
    old: HGDIOBJ,
    pub size: SIZE,
    pixels: *mut u8,
}

impl Bitmap {
    fn new(size: SIZE) -> Result<Self> {
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size.cx,
                    biHeight: -size.cy,
                    biBitCount: 32,
                    biPlanes: 1,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = std::ptr::null_mut();
            let dib = Owned::new(CreateDIBSection(
                None,
                &info,
                DIB_RGB_COLORS,
                &mut pixels,
                None,
                0,
            )?);
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return Err(Error::from_thread());
            }
            let old = SelectObject(dc, HGDIOBJ(dib.0));
            if old.is_invalid() {
                let _ = DeleteDC(dc);
                return Err(Error::from_thread());
            }
            Ok(Self {
                dc,
                _dib: dib,
                old,
                size,
                pixels: pixels.cast(),
            })
        }
    }

    pub fn upload(&self, hwnd: HWND, position: POINT) -> Result<()> {
        unsafe {
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&position),
                Some(&self.size),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }

    fn bgra(&self) -> &[u8] {
        let length = self.size.cx as usize * self.size.cy as usize * 4;
        unsafe { std::slice::from_raw_parts(self.pixels, length) }
    }

    /// Encode as a PAM image with straight alpha.
    pub fn to_pam(&self) -> Vec<u8> {
        let mut out = format!(
            "P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
            self.size.cx, self.size.cy
        )
        .into_bytes();
        for p in self.bgra().chunks_exact(4) {
            let straight = |c: u8| match p[3] {
                0 => 0,
                a => ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8,
            };
            out.extend([straight(p[2]), straight(p[1]), straight(p[0]), p[3]]);
        }
        out
    }

    /// Tell real content from an empty or single-color bitmap.
    pub fn has_ink(&self) -> bool {
        let bgra = self.bgra();
        bgra.chunks_exact(4).any(|p| p[2] > 180 && p[3] > 240)
            && bgra.chunks_exact(4).any(|p| p[2] < 40 && p[3] > 210)
    }
}
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.dc, self.old);
            let _ = DeleteDC(self.dc);
        }
    }
}
