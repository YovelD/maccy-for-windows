//! The picker uses an opaque, physical-pixel Direct2D software surface.
//! DirectWrite shapes each visible label. No text layouts or clipboard
//! strings live in the renderer between paints.
use super::{Buffer, glyphs, localization};
use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::HDC,
        },
    },
    core::{Result, w},
};
use windows_numerics::Vector2;
use windows_sys::Win32::Graphics::Gdi::{DT_CENTER, DT_VCENTER, DT_WORDBREAK};

pub(super) struct Renderer {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    write: IDWriteFactory,
    formats: Vec<IDWriteTextFormat>,
    style: String,
    failed: std::cell::Cell<bool>,
}

fn color(v: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (v & 255) as f32 / 255.,
        g: ((v >> 8) & 255) as f32 / 255.,
        b: ((v >> 16) & 255) as f32 / 255.,
        a: 1.,
    }
}
fn bounds(x: i32, y: i32, w: i32, h: i32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x as f32,
        top: y as f32,
        right: (x + w) as f32,
        bottom: (y + h) as f32,
    }
}

impl Renderer {
    pub fn new(style: &str) -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                ..Default::default()
            })?;
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.,
                    ..Default::default()
                },
                None,
            )?;
            let brush = target.CreateSolidColorBrush(&color(0), None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            // The default measuring mode can switch to coarse one-axis
            // coverage at larger font sizes. Keep both axes antialiased at
            // every scale, including white letters on the action button.
            if let Ok(defaults) = write.CreateRenderingParams()
                && let Ok(params) = write.CreateCustomRenderingParams(
                    defaults.GetGamma(),
                    defaults.GetEnhancedContrast(),
                    0.,
                    DWRITE_PIXEL_GEOMETRY_FLAT,
                    DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
                )
            {
                target.SetTextRenderingParams(&params);
            }
            let mut formats = Vec::new();
            for (index, (size, weight)) in super::paint::font_specs(style).into_iter().enumerate() {
                let font = write.CreateTextFormat(
                    if index == 2 {
                        w!("Segoe MDL2 Assets")
                    } else {
                        w!("Segoe UI")
                    },
                    None,
                    DWRITE_FONT_WEIGHT(weight),
                    if index == 6 && style == "Italic" {
                        DWRITE_FONT_STYLE_ITALIC
                    } else {
                        DWRITE_FONT_STYLE_NORMAL
                    },
                    DWRITE_FONT_STRETCH_NORMAL,
                    size as f32,
                    w!(""),
                )?;
                font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                if index != 2 {
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    };
                    let ellipsis = write.CreateEllipsisTrimmingSign(&font)?;
                    font.SetTrimming(&trim, &ellipsis)?;
                }
                formats.push(font);
            }
            Ok(Self {
                target,
                brush,
                round,
                write,
                formats,
                style: style.into(),
                failed: false.into(),
            })
        }
    }

    pub fn matches(&self, style: &str) -> bool {
        self.style == style
    }
    pub fn begin(&self, buffer: &Buffer, dpi: i32, width: i32) -> Result<()> {
        unsafe {
            self.failed.set(false);
            self.target.BindDC(
                HDC(buffer.dc),
                &RECT {
                    right: width,
                    bottom: buffer.h,
                    ..Default::default()
                },
            )?;
            self.target.SetDpi(dpi as f32, dpi as f32);
            self.target
                .SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            // Grayscale coverage stays smooth regardless of RGB/BGR order,
            // remote display settings and light text on colored backgrounds.
            self.target
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
            self.target.BeginDraw();
            Ok(())
        }
    }
    pub fn end(&self) -> bool {
        unsafe { self.target.EndDraw(None, None).is_ok() && !self.failed.get() }
    }

    pub fn rect(&self, x: i32, y: i32, w: i32, h: i32, r: i32, ink: u32) {
        unsafe {
            let rect = bounds(x, y, w, h);
            self.brush.SetColor(&color(ink));
            if r == 0 {
                self.target.FillRectangle(&rect, &self.brush);
            } else {
                let radius = (r as f32).min(w.min(h) as f32 * 0.5);
                self.target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect,
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &self.brush,
                );
            }
        }
    }

    pub fn paths(
        &self,
        x: f32,
        y: f32,
        paths: &[&[glyphs::Point]],
        degrees: f32,
        width: f32,
        ink: u32,
    ) {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let point = |(u, v): glyphs::Point| Vector2 {
            X: x + 8. + (u - 8.) * cos - (v - 8.) * sin,
            Y: y + 8. + (u - 8.) * sin + (v - 8.) * cos,
        };
        unsafe {
            self.brush.SetColor(&color(ink));
            for path in paths {
                for edge in path.windows(2) {
                    self.target.DrawLine(
                        point(edge[0]),
                        point(edge[1]),
                        &self.brush,
                        width,
                        &self.round,
                    );
                }
            }
        }
    }
    pub fn clip(&self, x: i32, y: i32, w: i32, h: i32) {
        unsafe {
            self.target
                .PushAxisAlignedClip(&bounds(x, y, w, h), D2D1_ANTIALIAS_MODE_ALIASED)
        }
    }
    pub fn unclip(&self) {
        unsafe { self.target.PopAxisAlignedClip() }
    }

    pub fn measure(&self, s: &str, f: usize) -> Result<i32> {
        unsafe {
            let units = s.encode_utf16().collect::<Vec<_>>();
            let layout =
                self.write
                    .CreateTextLayout(&units, &self.formats[f], 1_000_000., 4096.)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok(metrics.widthIncludingTrailingWhitespace.round() as i32)
        }
    }
    pub fn text(&self, x: i32, y: i32, w: i32, h: i32, s: &str, f: usize, ink: u32, flags: u32) {
        if self.label(x, y, w, h, s, f, ink, flags).is_err() {
            self.failed.set(true);
        }
    }
    fn label(
        &self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        s: &str,
        f: usize,
        ink: u32,
        flags: u32,
    ) -> Result<()> {
        unsafe {
            let units = s.encode_utf16().collect::<Vec<_>>();
            let layout =
                self.write
                    .CreateTextLayout(&units, &self.formats[f], w as f32, h as f32)?;
            if flags & DT_WORDBREAK != 0 {
                layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            }
            if flags & DT_VCENTER != 0 {
                layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            }
            let rtl = f != 2 && localization::rtl();
            if rtl {
                layout.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
            }
            if flags & DT_CENTER != 0 {
                layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            } else if rtl {
                layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            }
            if f == 6 && self.style == "Underline" {
                layout.SetUnderline(
                    true,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: units.len() as u32,
                    },
                )?;
            }
            self.brush.SetColor(&color(ink));
            self.target.DrawTextLayout(
                Vector2 {
                    X: x as f32,
                    Y: y as f32,
                },
                &layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
            Ok(())
        }
    }
}
