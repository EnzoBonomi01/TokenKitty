//! First-run welcome balloon (Figma frame `Primeira vez · balão de boas-vindas`, page 03).
//! A layered window with a tail pointing at the cat's head, shown once until dismissed.

use tokenkitty_core::behavior::RectI;

pub const BUBBLE_W: i32 = 300;
/// Tail height below the bubble body (Figma `rabinho do balão`, 18x9).
pub const TAIL_H: i32 = 9;
/// Transparent margin around the bubble for the drop shadow.
#[cfg(windows)]
pub const SHADOW_MARGIN: i32 = 28;

/// Posted to the owner when the balloon is dismissed. `wparam`: 0 = "Entendi"/✕, 1 = "Me dar um nome".
#[cfg(windows)]
pub const WM_WELCOME_DONE: u32 = 0x8000 + 8; // WM_APP + 8
#[cfg(windows)]
pub const WELCOME_NAME_IT: usize = 1;

pub const TITLE: &str = "Miau! Prazer, sou seu gatinho.";
pub const SUBTITLE: &str = if cfg!(target_os = "macos") {
    "Fico aqui no Dock de olho nos seus limites de IA."
} else {
    "Fico aqui na barra de tarefas de olho nos seus limites de IA."
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Hover,
    Tired,
    Pet,
    Pencil,
    RightClick,
}

/// "Como usar" rows: icon, text and the parts shown in semibold.
pub const ITEMS: [(Icon, &str, &[&str]); 5] = [
    (
        Icon::Hover,
        "Passe o mouse em mim para ver quanto já usou do Claude, Codex e Antigravity.",
        &["Passe o mouse em mim"],
    ),
    (
        Icon::Tired,
        "Vou ficando cansado conforme um limite chega perto do fim.",
        &["Vou ficando cansado"],
    ),
    (
        Icon::Pet,
        "Clique pra me fazer carinho. Arraste pra me levar a outro canto.",
        &["Clique pra me fazer carinho.", "Arraste"],
    ),
    (
        Icon::Pencil,
        "No popup, clique no lápis do meu rostinho pra me dar um nome e trocar minha cor.",
        &["clique no lápis do meu rostinho"],
    ),
    (
        Icon::RightClick,
        "Clique direito pra ver as outras opções.",
        &["Clique direito"],
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WelcomeHit {
    Close,
    NameIt,
    GotIt,
}

/// Where the bubble goes on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// Bubble body top-left in screen coordinates.
    pub left: i32,
    pub top: i32,
    /// Tail center, relative to `left`.
    pub tail_x: i32,
}

/// Screen x of the middle of the cat's head (sprite columns 33..60, mirrored when facing left).
pub const fn head_screen_x(cat_x: i32, flip_horizontal: bool) -> i32 {
    cat_x + if flip_horizontal { 17 } else { 46 }
}

/// Centers the bubble over the head, keeps it 8px inside the work area, and moves the tail so it
/// still points at the head near screen edges. The tail tip lands 10px below the sprite top,
/// just above the ears (Figma "Em contexto · primeira vez").
pub fn bubble_placement(head_x: i32, cat_top: i32, bubble_h: i32, work: RectI) -> Placement {
    let min_left = work.left + 8;
    let max_left = (work.right - 8 - BUBBLE_W).max(min_left);
    let left = (head_x - BUBBLE_W / 2).clamp(min_left, max_left);
    let tail_x = (head_x - left).clamp(24, BUBBLE_W - 24);
    let top = (cat_top + 10 - TAIL_H - bubble_h).max(work.top + 8);
    Placement { left, top, tail_x }
}

/// Footer buttons sit 17px above the bubble bottom (Figma `rodapé`).
pub const fn footer_top(bubble_h: i32) -> i32 {
    bubble_h - 17 - 32
}

pub fn close_rect() -> [i32; 4] {
    [263, 9, 291, 37]
}

pub fn name_it_rect(bubble_h: i32) -> [i32; 4] {
    let top = footer_top(bubble_h);
    [77, top, 202, top + 32]
}

pub fn got_it_rect(bubble_h: i32) -> [i32; 4] {
    let top = footer_top(bubble_h);
    [210, top, 283, top + 32]
}

/// Hit test in bubble-body coordinates.
pub fn hit_test(x: i32, y: i32, bubble_h: i32) -> Option<WelcomeHit> {
    let inside = |r: [i32; 4]| x >= r[0] && x < r[2] && y >= r[1] && y < r[3];
    if inside(close_rect()) {
        Some(WelcomeHit::Close)
    } else if inside(name_it_rect(bubble_h)) {
        Some(WelcomeHit::NameIt)
    } else if inside(got_it_rect(bubble_h)) {
        Some(WelcomeHit::GotIt)
    } else {
        None
    }
}

/// UTF-16 `(start, len)` ranges of `parts` inside `text`, for DirectWrite text ranges.
pub fn utf16_ranges(text: &str, parts: &[&str]) -> Vec<(u32, u32)> {
    parts
        .iter()
        .filter_map(|part| {
            let byte = text.find(part)?;
            let start = text[..byte].encode_utf16().count() as u32;
            Some((start, part.encode_utf16().count() as u32))
        })
        .collect()
}

#[cfg(windows)]
pub use imp::{close_welcome, hide_welcome, is_welcome_visible, show_welcome};

#[cfg(windows)]
mod imp {
    use super::{
        BUBBLE_W, ITEMS, Icon, Placement, SHADOW_MARGIN, SUBTITLE, TAIL_H, TITLE, WELCOME_NAME_IT,
        WM_WELCOME_DONE, WelcomeHit, bubble_placement, close_rect, footer_top, got_it_rect,
        hit_test, name_it_rect, utf16_ranges,
    };
    use crate::ui::{self, palette};
    use std::cell::RefCell;
    use std::ffi::c_void;
    use tokenkitty_core::behavior::RectI;
    use tokenkitty_core::breed::Rgba;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Direct2D::Common::{
        D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
        D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
    };
    use windows::Win32::Graphics::Direct2D::{
        D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
        D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory,
        ID2D1RenderTarget, ID2D1SolidColorBrush,
    };
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR,
        DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
        DWRITE_TEXT_RANGE, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
        IDWriteTextLayout,
    };
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
        ReleaseDC, SelectObject,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IDC_ARROW, IDC_HAND,
        LoadCursorW, MA_NOACTIVATE, PostMessageW, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetCursor, SetWindowPos, ShowWindow, ULW_ALPHA,
        UpdateLayeredWindow, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_SETCURSOR, WNDCLASSW,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };
    use windows::core::{Interface, w};

    const WM_MOUSELEAVE: u32 = 0x02A3;
    const M: i32 = SHADOW_MARGIN;
    const TEXT_LEFT: f32 = 51.0;
    const TEXT_W: f32 = 232.0;

    struct Resources {
        d2d: ID2D1Factory,
        dwrite: IDWriteFactory,
        dc_rt: ID2D1DCRenderTarget,
        fmt_title: IDWriteTextFormat,
        fmt_body: IDWriteTextFormat,
        fmt_close: IDWriteTextFormat,
        fmt_button: IDWriteTextFormat,
        fmt_button_semi: IDWriteTextFormat,
        fmt_heart: IDWriteTextFormat,
    }

    /// One list row: icon, text layout, bold UTF-16 ranges and its top y.
    type ItemLayout = (Icon, IDWriteTextLayout, Vec<(u32, u32)>, f32);

    /// Measured text, laid out once per balloon.
    struct Layout {
        subtitle: IDWriteTextLayout,
        subtitle_h: f32,
        items: Vec<ItemLayout>,
        bubble_h: i32,
    }

    struct State {
        hwnd: HWND,
        owner: HWND,
        visible: bool,
        hover: Option<WelcomeHit>,
        tracking: bool,
        placement: Option<Placement>,
        res: Resources,
        layout: Layout,
    }

    thread_local! {
        static BALLOON: RefCell<Option<State>> = const { RefCell::new(None) };
    }

    fn create_resources() -> windows::core::Result<Resources> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let dc_rt = d2d.CreateDCRenderTarget(&props)?;
            let f =
                |family, size, weight, align| ui::text_format(&dwrite, family, size, weight, align);
            Ok(Resources {
                fmt_title: f(
                    "Segoe UI",
                    14.0,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                fmt_body: f(
                    "Segoe UI",
                    12.0,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                fmt_close: f(
                    "Segoe UI",
                    13.0,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                fmt_button: f(
                    "Segoe UI",
                    12.0,
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                fmt_button_semi: f(
                    "Segoe UI",
                    12.0,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                fmt_heart: f(
                    "Segoe UI Symbol",
                    13.0,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                d2d,
                dwrite,
                dc_rt,
            })
        }
    }

    fn measure(res: &Resources) -> windows::core::Result<Layout> {
        let subtitle = ui::text_layout(&res.dwrite, &res.fmt_body, SUBTITLE, 254.0)?;
        let (_, subtitle_h) = ui::layout_size(&subtitle);
        let mut items = Vec::new();
        // Title (17) + gap (4) + subtitle, then 14px to the list.
        let mut y = 38.0 + subtitle_h + 14.0;
        for (i, (icon, text, bold)) in ITEMS.iter().enumerate() {
            let layout = ui::text_layout(&res.dwrite, &res.fmt_body, text, TEXT_W)?;
            let ranges = utf16_ranges(text, bold);
            for &(start, len) in &ranges {
                unsafe {
                    layout.SetFontWeight(
                        DWRITE_FONT_WEIGHT_SEMI_BOLD,
                        DWRITE_TEXT_RANGE {
                            startPosition: start,
                            length: len,
                        },
                    )?;
                }
            }
            let (_, h) = ui::layout_size(&layout);
            items.push((*icon, layout, ranges, y));
            y += h.max(24.0);
            if i + 1 < ITEMS.len() {
                y += 10.0;
            }
        }
        let bubble_h = (y + 14.0 + 32.0 + 17.0).ceil() as i32;
        Ok(Layout {
            subtitle,
            subtitle_h,
            items,
            bubble_h,
        })
    }

    fn color(c: Rgba) -> D2D1_COLOR_F {
        ui::color_f(c)
    }

    unsafe fn fill_rr(
        rt: &ID2D1RenderTarget,
        b: &ID2D1SolidColorBrush,
        c: Rgba,
        r: [f32; 4],
        radius: f32,
    ) {
        unsafe {
            b.SetColor(&color(c));
            rt.FillRoundedRectangle(&ui::rounded(r[0], r[1], r[2], r[3], radius), b);
        }
    }

    unsafe fn draw_icon(
        rt: &ID2D1RenderTarget,
        res: &Resources,
        b: &ID2D1SolidColorBrush,
        icon: Icon,
        x: f32,
        y: f32,
    ) {
        unsafe {
            if icon == Icon::Pencil {
                b.SetColor(&color(palette::ACCENT));
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: ui::v2(x + 12.0, y + 12.0),
                        radiusX: 11.0,
                        radiusY: 11.0,
                    },
                    b,
                );
                b.SetColor(&color(palette::WHITE));
                ui::draw_pencil(rt, &res.d2d, b, x + 6.5, y + 6.5, 11.0);
                return;
            }
            fill_rr(rt, b, palette::CHIP, [x, y, x + 24.0, y + 24.0], 6.0);
            b.SetColor(&color(palette::TEXT_CHIP));
            // Icons below use the 14x14 Figma grid drawn 1:1 (size 12 => scale 1).
            let (ix, iy) = (x + 5.0, y + 5.0);
            match icon {
                Icon::Hover => ui::stroke_icon_path(
                    rt,
                    &res.d2d,
                    b,
                    &[(3.0, 2.0), (11.0, 6.6), (7.6, 7.5), (6.0, 11.0)],
                    true,
                    ix,
                    iy,
                    12.0,
                ),
                Icon::Tired => {
                    ui::stroke_icon_path(
                        rt,
                        &res.d2d,
                        b,
                        &[(3.0, 4.0), (7.0, 4.0), (3.0, 9.0), (7.0, 9.0)],
                        false,
                        ix,
                        iy,
                        12.0,
                    );
                    ui::stroke_icon_path(
                        rt,
                        &res.d2d,
                        b,
                        &[(8.5, 7.0), (11.5, 7.0), (8.5, 11.0), (11.5, 11.0)],
                        false,
                        ix,
                        iy,
                        12.0,
                    );
                }
                Icon::Pet => ui::draw_text(
                    rt,
                    &res.fmt_heart,
                    b,
                    "\u{2661}",
                    [x, y + 3.0, x + 24.0, y + 22.0],
                ),
                Icon::RightClick => {
                    rt.DrawRoundedRectangle(
                        &ui::rounded(ix + 3.5, iy + 1.5, ix + 10.5, iy + 12.5, 3.5),
                        b,
                        1.3,
                        None,
                    );
                    ui::stroke_icon_path(
                        rt,
                        &res.d2d,
                        b,
                        &[(7.0, 1.5), (7.0, 5.7), (10.5, 5.7)],
                        false,
                        ix,
                        iy,
                        12.0,
                    );
                }
                Icon::Pencil => {}
            }
        }
    }

    unsafe fn draw_balloon(rt: &ID2D1RenderTarget, s: &State, tail_x: f32) {
        let res = &s.res;
        let lay = &s.layout;
        let bh = lay.bubble_h as f32;
        let Ok(b) = (unsafe { rt.CreateSolidColorBrush(&color(palette::SURFACE), None) }) else {
            return;
        };
        unsafe {
            // Soft drop shadow (Figma: y 8, blur 24, black 45%).
            for i in 0..12 {
                let e = i as f32 * 2.0;
                let a = 0.055 * (1.0 - i as f32 / 12.0);
                b.SetColor(&D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a,
                });
                rt.FillRoundedRectangle(
                    &ui::rounded(
                        -e + 2.0,
                        6.0 - e,
                        BUBBLE_W as f32 + e - 2.0,
                        bh + 6.0 + e,
                        12.0 + e,
                    ),
                    &b,
                );
            }

            // Body, border, then the tail covering the border segment under it.
            fill_rr(
                rt,
                &b,
                palette::SURFACE,
                [0.0, 0.0, BUBBLE_W as f32, bh],
                12.0,
            );
            b.SetColor(&color(palette::BORDER));
            rt.DrawRoundedRectangle(
                &ui::rounded(0.5, 0.5, BUBBLE_W as f32 - 0.5, bh - 0.5, 11.5),
                &b,
                1.0,
                None,
            );
            if let Ok(tail) = res.d2d.CreatePathGeometry()
                && let Ok(sink) = tail.Open()
            {
                sink.BeginFigure(ui::v2(tail_x - 9.0, bh - 1.5), D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(ui::v2(tail_x + 9.0, bh - 1.5));
                sink.AddLine(ui::v2(tail_x, bh + TAIL_H as f32 - 0.5));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                if sink.Close().is_ok() {
                    b.SetColor(&color(palette::SURFACE));
                    rt.FillGeometry(&tail, &b, None);
                }
            }
            if let Ok(edge) = res.d2d.CreatePathGeometry()
                && let Ok(sink) = edge.Open()
            {
                sink.BeginFigure(ui::v2(tail_x - 9.0, bh - 0.5), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddLine(ui::v2(tail_x, bh + TAIL_H as f32 - 0.5));
                sink.AddLine(ui::v2(tail_x + 9.0, bh - 0.5));
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                if sink.Close().is_ok() {
                    b.SetColor(&color(palette::BORDER));
                    rt.DrawGeometry(&edge, &b, 1.0, None);
                }
            }

            // Title + close + subtitle.
            b.SetColor(&color(palette::TEXT_PRIMARY));
            ui::draw_text(rt, &res.fmt_title, &b, TITLE, [17.0, 15.0, 262.0, 36.0]);
            let close_c = if s.hover == Some(WelcomeHit::Close) {
                palette::TEXT_PRIMARY
            } else {
                palette::TEXT_MUTED
            };
            b.SetColor(&color(close_c));
            let c = close_rect();
            ui::draw_text(
                rt,
                &res.fmt_close,
                &b,
                "\u{2715}",
                [c[0] as f32, 15.5, c[2] as f32, 34.0],
            );
            b.SetColor(&color(palette::TEXT_MUTED));
            rt.DrawTextLayout(
                ui::v2(17.0, 37.0),
                &lay.subtitle,
                &b,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            let _ = lay.subtitle_h;

            // "Como usar" rows: icon tile + text with semibold, brighter key phrases.
            let Ok(strong) = rt.CreateSolidColorBrush(&color(palette::TEXT_PRIMARY), None) else {
                return;
            };
            let strong_unknown = strong.cast::<windows::core::IUnknown>().ok();
            for (icon, layout, ranges, y) in &lay.items {
                draw_icon(rt, res, &b, *icon, 17.0, *y);
                if let Some(effect) = &strong_unknown {
                    for &(start, len) in ranges {
                        let _ = layout.SetDrawingEffect(
                            effect,
                            DWRITE_TEXT_RANGE {
                                startPosition: start,
                                length: len,
                            },
                        );
                    }
                }
                b.SetColor(&color(palette::TEXT_BODY));
                rt.DrawTextLayout(
                    ui::v2(TEXT_LEFT, y - 1.0),
                    layout,
                    &b,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }

            // Footer: "Me dar um nome" (secondary) + "Entendi" (primary).
            let n = name_it_rect(lay.bubble_h).map(|v| v as f32);
            let name_bg = if s.hover == Some(WelcomeHit::NameIt) {
                palette::CHIP_HOVER
            } else {
                palette::CHIP
            };
            fill_rr(rt, &b, name_bg, n, 8.0);
            b.SetColor(&color(palette::TEXT_BODY));
            ui::draw_text(
                rt,
                &res.fmt_button,
                &b,
                "Me dar um nome",
                [n[0], n[1] + 7.5, n[2], n[3]],
            );
            let g = got_it_rect(lay.bubble_h).map(|v| v as f32);
            let got_bg = if s.hover == Some(WelcomeHit::GotIt) {
                Rgba::rgb(0x63, 0x9c, 0xff)
            } else {
                palette::ACCENT
            };
            fill_rr(rt, &b, got_bg, g, 8.0);
            b.SetColor(&color(palette::WHITE));
            ui::draw_text(
                rt,
                &res.fmt_button_semi,
                &b,
                "Entendi",
                [g[0], g[1] + 7.5, g[2], g[3]],
            );
            let _ = footer_top(lay.bubble_h);
        }
    }

    /// Renders the balloon into a premultiplied DIB and pushes it to the layered window.
    fn present(s: &State) {
        let Some(p) = s.placement else {
            return;
        };
        let w = BUBBLE_W + 2 * M;
        let h = s.layout.bubble_h + TAIL_H + 2 * M;
        unsafe {
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(dib) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(mem_dc);
                let _ = ReleaseDC(None, screen_dc);
                return;
            };
            let old = SelectObject(mem_dc, dib.into());
            let rc = RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            let rt: &ID2D1RenderTarget = &s.res.dc_rt;
            if s.res.dc_rt.BindDC(mem_dc, &rc).is_ok() {
                rt.BeginDraw();
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                rt.Clear(Some(&D2D1_COLOR_F::default()));
                rt.SetTransform(&windows_numerics::Matrix3x2::translation(
                    M as f32, M as f32,
                ));
                draw_balloon(rt, s, p.tail_x as f32);
                rt.SetTransform(&windows_numerics::Matrix3x2::identity());
                let _ = rt.EndDraw(None, None);
            }
            let dst = POINT {
                x: p.left - M,
                y: p.top - M,
            };
            let size = SIZE { cx: w, cy: h };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                s.hwnd,
                Some(screen_dc),
                Some(&dst),
                Some(&size),
                Some(mem_dc),
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            SelectObject(mem_dc, old);
            let _ = DeleteObject(dib.into());
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
        }
    }

    fn create(owner: HWND) -> windows::core::Result<State> {
        let res = create_resources()?;
        let layout = measure(&res)?;
        unsafe {
            let hinstance = GetModuleHandleW(None)?;
            let class_name = w!("TokenKittyWelcome");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinstance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: class_name,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class_name,
                w!("TokenKitty"),
                WS_POPUP,
                0,
                0,
                BUBBLE_W + 2 * M,
                layout.bubble_h + TAIL_H + 2 * M,
                None,
                None,
                Some(hinstance.into()),
                None,
            )?;
            Ok(State {
                hwnd,
                owner,
                visible: false,
                hover: None,
                tracking: false,
                placement: None,
                res,
                layout,
            })
        }
    }

    /// Shows (or moves) the balloon above the cat's head.
    pub fn show_welcome(owner: HWND, head_x: i32, cat_top: i32, work: RectI) {
        let missing = BALLOON.with(|cell| cell.borrow().is_none());
        if missing {
            match create(owner) {
                Ok(state) => BALLOON.with(|cell| *cell.borrow_mut() = Some(state)),
                Err(_) => return,
            }
        }
        BALLOON.with(|cell| {
            let mut guard = cell.borrow_mut();
            let Some(s) = guard.as_mut() else {
                return;
            };
            let placement = bubble_placement(head_x, cat_top, s.layout.bubble_h, work);
            if s.visible && s.placement == Some(placement) {
                return;
            }
            s.placement = Some(placement);
            present(s);
            if !s.visible {
                s.visible = true;
                unsafe {
                    let _ = ShowWindow(s.hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(
                        s.hwnd,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        });
    }

    /// Temporarily hides the balloon (popup open, cat being dragged, fullscreen app).
    pub fn hide_welcome() {
        BALLOON.with(|cell| {
            if let Some(s) = cell.borrow_mut().as_mut()
                && s.visible
            {
                s.visible = false;
                s.hover = None;
                unsafe {
                    let _ = ShowWindow(s.hwnd, SW_HIDE);
                }
            }
        });
    }

    pub fn is_welcome_visible() -> bool {
        BALLOON.with(|cell| cell.borrow().as_ref().is_some_and(|s| s.visible))
    }

    /// Destroys the balloon for good.
    pub fn close_welcome() {
        if let Some(s) = BALLOON.with(|cell| cell.borrow_mut().take()) {
            unsafe {
                let _ = DestroyWindow(s.hwnd);
            }
        }
    }

    fn bubble_point(lparam: LPARAM) -> (i32, i32) {
        (
            (lparam.0 & 0xFFFF) as i16 as i32 - M,
            ((lparam.0 >> 16) & 0xFFFF) as i16 as i32 - M,
        )
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_MOUSEMOVE => {
                let (x, y) = bubble_point(lparam);
                let mut track = false;
                BALLOON.with(|cell| {
                    if let Some(s) = cell.borrow_mut().as_mut() {
                        let hover = hit_test(x, y, s.layout.bubble_h);
                        if hover != s.hover {
                            s.hover = hover;
                            present(s);
                        }
                        if !s.tracking {
                            s.tracking = true;
                            track = true;
                        }
                    }
                });
                if track {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut tme);
                    }
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                BALLOON.with(|cell| {
                    if let Some(s) = cell.borrow_mut().as_mut() {
                        s.tracking = false;
                        if s.hover.take().is_some() {
                            present(s);
                        }
                    }
                });
                LRESULT(0)
            }
            WM_SETCURSOR => {
                let on_button =
                    BALLOON.with(|cell| cell.borrow().as_ref().is_some_and(|s| s.hover.is_some()));
                unsafe {
                    if let Ok(cursor) =
                        LoadCursorW(None, if on_button { IDC_HAND } else { IDC_ARROW })
                    {
                        SetCursor(Some(cursor));
                    }
                }
                LRESULT(1)
            }
            WM_LBUTTONUP => {
                let (x, y) = bubble_point(lparam);
                let action = BALLOON.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .and_then(|s| hit_test(x, y, s.layout.bubble_h).map(|hit| (s.owner, hit)))
                });
                if let Some((owner, hit)) = action {
                    let choice = if hit == WelcomeHit::NameIt {
                        WELCOME_NAME_IT
                    } else {
                        0
                    };
                    unsafe {
                        let _ =
                            PostMessageW(Some(owner), WM_WELCOME_DONE, WPARAM(choice), LPARAM(0));
                    }
                }
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RectI = RectI {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1032,
    };

    #[test]
    fn balloon_centers_over_head_with_tail_tip_above_ears() {
        // Cat at x=900 facing right: head center at 946, sprite top at 968.
        let head = head_screen_x(900, false);
        assert_eq!(head, 946);
        let p = bubble_placement(head, 968, 362, WORK);
        assert_eq!(p.left, 946 - 150);
        assert_eq!(p.tail_x, 150);
        // Tail tip = top + body + tail = sprite top + 10.
        assert_eq!(p.top + 362 + TAIL_H, 968 + 10);
        assert_eq!(head_screen_x(900, true), 917);
    }

    #[test]
    fn balloon_stays_on_screen_and_tail_follows_head_at_edges() {
        let near_left = bubble_placement(30, 968, 362, WORK);
        assert_eq!(near_left.left, 8);
        assert_eq!(near_left.tail_x, 24);
        let near_right = bubble_placement(1910, 968, 362, WORK);
        assert_eq!(near_right.left, 1920 - 8 - BUBBLE_W);
        assert_eq!(near_right.tail_x, BUBBLE_W - 24);
    }

    #[test]
    fn hit_test_finds_close_and_both_buttons() {
        let h = 362;
        assert_eq!(footer_top(h), 313);
        assert_eq!(hit_test(277, 23, h), Some(WelcomeHit::Close));
        assert_eq!(hit_test(120, 330, h), Some(WelcomeHit::NameIt));
        assert_eq!(hit_test(240, 330, h), Some(WelcomeHit::GotIt));
        assert_eq!(hit_test(206, 330, h), None, "8px gap between buttons");
        assert_eq!(hit_test(150, 150, h), None);
    }

    #[test]
    fn bold_ranges_use_utf16_offsets() {
        let (_, text, bold) = ITEMS[3];
        let ranges = utf16_ranges(text, bold);
        assert_eq!(ranges, vec![(10, 31)]);
        let (_, pet, pet_bold) = ITEMS[2];
        assert_eq!(utf16_ranges(pet, pet_bold), vec![(0, 28), (29, 7)]);
        // The copy points editing at the pencil on the face, not at the right-click menu.
        assert!(ITEMS[3].1.contains("lápis do meu rostinho"));
        assert_eq!(ITEMS[4].1, "Clique direito pra ver as outras opções.");
    }
}
