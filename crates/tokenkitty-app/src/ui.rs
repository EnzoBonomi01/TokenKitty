//! Direct2D/DirectWrite helpers shared by the popup, "Personalizar gatinho" and the welcome balloon.

#[cfg(windows)]
use tokenkitty_core::breed::Rgba;

/// Palette from Figma page `03 · Popup de limites`.
pub mod palette {
    use tokenkitty_core::breed::Rgba;

    pub const SURFACE: Rgba = Rgba::rgb(0x20, 0x21, 0x25);
    pub const SURFACE_SUNKEN: Rgba = Rgba::rgb(0x17, 0x18, 0x1c);
    pub const BORDER: Rgba = Rgba::rgb(0x34, 0x36, 0x3c);
    pub const INPUT_BORDER: Rgba = Rgba::rgb(0x3a, 0x3d, 0x44);
    pub const CHIP: Rgba = Rgba::rgb(0x2d, 0x2f, 0x35);
    pub const CHIP_HOVER: Rgba = Rgba::rgb(0x34, 0x37, 0x41);
    pub const TILE: Rgba = Rgba::rgb(0x2a, 0x2c, 0x31);
    pub const TILE_SELECTED: Rgba = Rgba::rgb(0x26, 0x33, 0x50);
    pub const TEXT_PRIMARY: Rgba = Rgba::rgb(0xf1, 0xef, 0xe9);
    pub const TEXT_BODY: Rgba = Rgba::rgb(0xd9, 0xd7, 0xd2);
    pub const TEXT_MUTED: Rgba = Rgba::rgb(0x8b, 0x8f, 0x98);
    pub const TEXT_CHIP: Rgba = Rgba::rgb(0xa9, 0xad, 0xb6);
    pub const ACCENT: Rgba = Rgba::rgb(0x4c, 0x8d, 0xff);
    pub const DANGER: Rgba = Rgba::rgb(0xef, 0x5a, 0x5a);
    pub const WHITE: Rgba = Rgba::rgb(0xff, 0xff, 0xff);
}

/// Pencil icon from Figma (`ícone lápis`, 12x12 viewBox): outline polygon + inner tip line.
pub const PENCIL_OUTLINE: [(f32, f32); 5] =
    [(8.2, 1.8), (10.2, 3.8), (4.2, 9.8), (1.6, 10.4), (2.2, 7.8)];
pub const PENCIL_LINE: [(f32, f32); 2] = [(7.0, 3.0), (9.0, 5.0)];

/// Encodes a string as a NUL-terminated UTF-16 buffer for Win32 calls.
#[cfg(windows)]
pub fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// COLORREF value (`0x00BBGGRR`) for GDI calls.
#[cfg(windows)]
pub const fn colorref(c: Rgba) -> u32 {
    (c.b as u32) << 16 | (c.g as u32) << 8 | c.r as u32
}

#[cfg(windows)]
pub use imp::*;

#[cfg(windows)]
mod imp {
    use tokenkitty_core::breed::Rgba;
    use windows::Win32::Graphics::Direct2D::Common::{
        D2D_RECT_F, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
        D2D1_FIGURE_END_OPEN,
    };
    use windows::Win32::Graphics::Direct2D::{
        D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ROUNDED_RECT, ID2D1Factory, ID2D1RenderTarget,
        ID2D1SolidColorBrush,
    };
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
        DWRITE_MEASURING_MODE_NATURAL, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_METRICS, DWRITE_TRIMMING,
        DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, IDWriteFactory,
        IDWriteTextFormat, IDWriteTextLayout,
    };
    use windows::core::{HSTRING, Result};
    use windows_numerics::Vector2;

    pub fn color_f(c: Rgba) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: f32::from(c.r) / 255.0,
            g: f32::from(c.g) / 255.0,
            b: f32::from(c.b) / 255.0,
            a: f32::from(c.a) / 255.0,
        }
    }

    pub const fn v2(x: f32, y: f32) -> Vector2 {
        Vector2 { x, y }
    }

    pub const fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
        D2D_RECT_F {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn rounded(
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
        r: f32,
    ) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT {
            rect: rect(left, top, right, bottom),
            radiusX: r,
            radiusY: r,
        }
    }

    pub fn text_format(
        dwrite: &IDWriteFactory,
        family: &str,
        size: f32,
        weight: DWRITE_FONT_WEIGHT,
        align: DWRITE_TEXT_ALIGNMENT,
    ) -> Result<IDWriteTextFormat> {
        unsafe {
            let fmt = dwrite.CreateTextFormat(
                &HSTRING::from(family),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                &HSTRING::from("pt-BR"),
            )?;
            fmt.SetTextAlignment(align)?;
            Ok(fmt)
        }
    }

    /// Single-line format that ends with "…" when the text does not fit its box.
    pub fn single_line_ellipsis(dwrite: &IDWriteFactory, fmt: &IDWriteTextFormat) -> Result<()> {
        unsafe {
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let sign = dwrite.CreateEllipsisTrimmingSign(fmt)?;
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            fmt.SetTrimming(&trimming, &sign)
        }
    }

    /// Draws `text` inside `[left, top, right, bottom]`.
    ///
    /// # Safety
    /// Must be called between `BeginDraw` and `EndDraw` on `rt`.
    pub unsafe fn draw_text(
        rt: &ID2D1RenderTarget,
        fmt: &IDWriteTextFormat,
        brush: &ID2D1SolidColorBrush,
        text: &str,
        bounds: [f32; 4],
    ) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            rt.DrawText(
                &wide,
                fmt,
                &rect(bounds[0], bounds[1], bounds[2], bounds[3]),
                brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    pub fn text_layout(
        dwrite: &IDWriteFactory,
        fmt: &IDWriteTextFormat,
        text: &str,
        max_width: f32,
    ) -> Result<IDWriteTextLayout> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe { dwrite.CreateTextLayout(&wide, fmt, max_width, 10_000.0) }
    }

    /// Width and height that a layout's text actually occupies.
    pub fn layout_size(layout: &IDWriteTextLayout) -> (f32, f32) {
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if unsafe { layout.GetMetrics(&mut metrics) }.is_ok() {
            (metrics.widthIncludingTrailingWhitespace, metrics.height)
        } else {
            (0.0, 0.0)
        }
    }

    /// Strokes a polyline given in a 12x12 icon grid, scaled to `size` px at `(x, y)`.
    ///
    /// # Safety
    /// Must be called between `BeginDraw` and `EndDraw` on `rt`.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn stroke_icon_path(
        rt: &ID2D1RenderTarget,
        factory: &ID2D1Factory,
        brush: &ID2D1SolidColorBrush,
        points: &[(f32, f32)],
        closed: bool,
        x: f32,
        y: f32,
        size: f32,
    ) {
        let Some((&first, rest)) = points.split_first() else {
            return;
        };
        let k = size / 12.0;
        let map = |(px, py): (f32, f32)| v2(x + px * k, y + py * k);
        unsafe {
            let Ok(geometry) = factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geometry.Open() else {
                return;
            };
            sink.BeginFigure(map(first), D2D1_FIGURE_BEGIN_HOLLOW);
            for &p in rest {
                sink.AddLine(map(p));
            }
            sink.EndFigure(if closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            if sink.Close().is_ok() {
                rt.DrawGeometry(&geometry, brush, 1.3 * k, None);
            }
        }
    }

    /// Draws the Figma pencil icon (`ícone lápis`) at `size` px.
    ///
    /// # Safety
    /// Must be called between `BeginDraw` and `EndDraw` on `rt`.
    pub unsafe fn draw_pencil(
        rt: &ID2D1RenderTarget,
        factory: &ID2D1Factory,
        brush: &ID2D1SolidColorBrush,
        x: f32,
        y: f32,
        size: f32,
    ) {
        unsafe {
            stroke_icon_path(rt, factory, brush, &super::PENCIL_OUTLINE, true, x, y, size);
            stroke_icon_path(rt, factory, brush, &super::PENCIL_LINE, false, x, y, size);
        }
    }

    /// Draws row-major RGBA pixel art with integer `scale`, skipping transparent pixels.
    /// Reuses one brush and changes its color per pixel (cheap on the software render target).
    ///
    /// # Safety
    /// Must be called between `BeginDraw` and `EndDraw` on `rt`.
    pub unsafe fn draw_pixel_art(
        rt: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        pixels: &[Rgba],
        width: usize,
        x: f32,
        y: f32,
        scale: f32,
    ) {
        for (i, px) in pixels.iter().enumerate() {
            if px.a < 10 {
                continue;
            }
            let col = (i % width) as f32;
            let row = (i / width) as f32;
            unsafe {
                brush.SetColor(&color_f(*px));
                rt.FillRectangle(
                    &rect(
                        x + col * scale,
                        y + row * scale,
                        x + (col + 1.0) * scale,
                        y + (row + 1.0) * scale,
                    ),
                    brush,
                );
            }
        }
    }
}
