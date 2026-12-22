use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::*,
        },
    },
    core::{Error, Owned, PCWSTR, Result, w},
};

use crate::data::Day;
use crate::lang::Lang;
use crate::layout::{HEADER, Layout, ROW, agenda_top};
const BLACK: u32 = 0x101313;

const RULE: u32 = 0x303434;
const TEXT: u32 = 0xd7d7d7;
const SOFT: u32 = 0xb2bebe;
const PINK: u32 = 0xf076ab;
const TEAL: u32 = 0x3dddd8;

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
    heading: IDWriteTextFormat,
    title: IDWriteTextFormat,
    time: IDWriteTextFormat,
    note: IDWriteTextFormat,
    tail: IDWriteTextFormat,
}

const TEXT_FONTS: [PCWSTR; 3] = [
    w!("Hiragino Kaku Gothic ProN"),
    w!("Yu Gothic UI"),
    w!("Segoe UI"),
];
const HEADING_FONTS: [PCWSTR; 3] = [
    w!("Hiragino Kaku Gothic ProN W5"),
    w!("Yu Gothic UI"),
    w!("Segoe UI"),
];
const NUMBER_FONTS: [PCWSTR; 2] = [w!("Inter"), w!("Segoe UI")];

// The first installed family wins.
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
                heading: format(
                    &write,
                    lang,
                    &HEADING_FONTS,
                    15.,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    false,
                )?,
                title: format(
                    &write,
                    lang,
                    &TEXT_FONTS,
                    13.5,
                    DWRITE_FONT_WEIGHT_LIGHT,
                    false,
                )?,
                time: format(
                    &write,
                    lang,
                    &NUMBER_FONTS,
                    13.,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    false,
                )?,
                note: format(
                    &write,
                    lang,
                    &TEXT_FONTS,
                    12.,
                    DWRITE_FONT_WEIGHT_LIGHT,
                    false,
                )?,
                tail: format(
                    &write,
                    lang,
                    &HEADING_FONTS,
                    13.,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    true,
                )?,
            })
        }
    }

    pub fn render(&self, day: &Day, layout: Layout) -> Result<Bitmap> {
        let dpi = layout.dpi;
        let lang = self.lang;
        let scale = dpi as f32 / 96.;
        let bitmap = Bitmap::new(layout.size)?;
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
            let draw = Draw { target, brush };
            draw.target.BeginDraw();
            draw.target.Clear(Some(&color(BLACK, 1.)));
            let width = bitmap.size.cx as f32 / scale;
            let line = 1. / scale;
            let margin = 15.;
            let rule = |y: f32| {
                let y = (y * scale).round() / scale;
                draw.fill(rect(margin, y, width - margin, y + line), RULE);
            };
            draw.text(
                &day.heading(lang),
                &self.heading,
                rect(
                    margin,
                    0.,
                    width
                        - margin
                        - if day.count > 0 {
                            lang.pick(54., 72.)
                        } else {
                            0.
                        },
                    HEADER,
                ),
                TEXT,
            );
            if day.count > 0 {
                draw.text(
                    &day.count_text(lang),
                    &self.tail,
                    rect(width - 86., 0., width - margin, HEADER),
                    TEAL,
                );
            }
            rule(HEADER);
            let start = agenda_top(day);
            if let (Some(official), Some(name)) = (day.holiday, day.holiday_text(lang)) {
                // Long English names need the whole row of a compact card.
                let labelled = lang == Lang::Ja || width >= 300.;
                let split = if labelled {
                    lang.pick(66., 74.)
                } else {
                    margin
                };
                if labelled {
                    draw.text(
                        if official.starts_with("休日") {
                            lang.pick("終日", "All day")
                        } else {
                            lang.pick("祝日", "Holiday")
                        },
                        &self.title,
                        rect(margin, HEADER, split - 4., start),
                        PINK,
                    );
                }
                draw.text(
                    name,
                    &self.title,
                    rect(split, HEADER, width - margin, start),
                    PINK,
                );
                rule(start);
            }
            if day.events.is_empty() {
                draw.text(
                    day.empty_message(lang),
                    &self.note,
                    rect(margin, start, width - margin, start + ROW),
                    SOFT,
                );
            }
            for (row, item) in day.events.iter().take(layout.rows).enumerate() {
                let y = start + ROW * row as f32;
                if row > 0 {
                    rule(y);
                }
                let font = if item.all_day {
                    &self.title
                } else {
                    &self.time
                };
                draw.text(
                    item.time_text(lang),
                    font,
                    rect(margin, y, 107., y + ROW),
                    TEAL,
                );
                draw.text(
                    item.title_text(lang),
                    &self.title,
                    rect(112., y, width - margin, y + ROW),
                    TEXT,
                );
            }
            let footer = start + ROW * layout.rows.max(1) as f32;
            let bottom = bitmap.size.cy as f32 / scale;
            if day.stale.is_some() || day.count > layout.rows {
                rule(footer);
                if let Some(stale) = day.stale_text(lang) {
                    draw.text(
                        &stale,
                        &self.note,
                        rect(margin, footer, width - 98., bottom),
                        SOFT,
                    );
                }
                if day.count > layout.rows {
                    draw.text(
                        &match lang {
                            Lang::Ja => format!("ほか {} 件", day.count - layout.rows),
                            Lang::En => format!("+{} more", day.count - layout.rows),
                        },
                        &self.tail,
                        rect(width - 104., footer, width - margin, bottom),
                        TEXT,
                    );
                }
            }
            draw.target.EndDraw(None, None)?;
        }
        Ok(bitmap)
    }
}

struct Draw {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
}

impl Draw {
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

    pub fn paint(&self, dst: HDC) -> Result<()> {
        unsafe {
            BitBlt(
                dst,
                0,
                0,
                self.size.cx,
                self.size.cy,
                Some(self.dc),
                0,
                0,
                SRCCOPY,
            )
        }
    }
    // The 32-bpp top-down DIB has no row padding. D2D EndDraw completed
    // before the bitmap left render(), and the entire background is opaque.
    pub fn bgra(&self) -> &[u8] {
        let length = self.size.cx as usize * self.size.cy as usize * 4;
        unsafe { std::slice::from_raw_parts(self.pixels, length) }
    }
    /// Encode as a PAM image.
    pub fn to_pam(&self) -> Vec<u8> {
        let mut out = format!(
            "P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
            self.size.cx, self.size.cy
        )
        .into_bytes();
        for p in self.bgra().chunks_exact(4) {
            out.extend([p[2], p[1], p[0], 255]);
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
