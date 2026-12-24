use tokenkitty_core::breed::Rgba;
use tokenkitty_core::usage::{Provider, ProviderUsage, UsageSnapshot};

/// Fixed logical width matching Figma (`03 · Popup de limites`).
pub const POPUP_WIDTH: i32 = 320;

/// Posted to the owner window when the user clicks the cat's face or name (opens "Personalizar").
#[cfg(windows)]
pub const WM_POPUP_EDIT_CAT: u32 = 0x8000 + 6; // WM_APP + 6

const PAD: f32 = 16.0;
pub const SECTION_GAP: f32 = 16.0;
pub const DIVIDER_H: f32 = 1.0;
/// Figma "Popup B · selo B2": wordmark row (18) + gap (12) + cat card (64).
pub const HEADER_H: f32 = 94.0;
/// Cat card offset from the top of the header.
pub const CARD_TOP: f32 = 30.0;
pub const AVATAR: f32 = 64.0;
/// Left edge of the popup content (16px padding + 1px border).
pub const CONTENT_LEFT: f32 = PAD + 1.0;
pub const PROVIDER_HEADER_H: f32 = 17.0;
pub const METRIC_GAP: f32 = 12.0;
pub const METRIC_H: f32 = 28.0;
pub const NOTE_H: f32 = 18.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Link {
    Dashboard(Provider),
    Providers,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinkHitRect {
    pub action: Link,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl LinkHitRect {
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

/// What the popup header shows about the cat (name, coat label and 28x28 face crop).
#[derive(Debug, Clone, PartialEq)]
pub struct PopupCat {
    pub name: String,
    pub subtitle: String,
    pub face: Vec<Rgba>,
}

/// `true` when popup-client `(x, y)` is over the clickable cat area: the avatar with its pencil
/// badge (which pokes 8px above and right of the tile) or the name line next to it.
pub fn cat_edit_hit(x: f32, y: f32) -> bool {
    let card_top = CONTENT_LEFT + CARD_TOP;
    let avatar = (CONTENT_LEFT..=CONTENT_LEFT + AVATAR + 8.0).contains(&x)
        && (card_top - 8.0..=card_top + AVATAR).contains(&y);
    let name_line = (CONTENT_LEFT + AVATAR + 12.0..=POPUP_WIDTH as f32 - CONTENT_LEFT).contains(&x)
        && (card_top..=card_top + 24.0).contains(&y);
    avatar || name_line
}

/// Computes exact popup height matching Figma's auto-layout math.
/// For Figma's 5-metric sample (Claude 2 + Codex 2 + Antigravity 1), returns `478`.
pub fn compute_popup_height(snapshot: &UsageSnapshot) -> i32 {
    let mut h = PAD + HEADER_H + PAD;
    for provider in &snapshot.providers {
        h += SECTION_GAP + DIVIDER_H + SECTION_GAP;
        h += PROVIDER_HEADER_H;
        if provider.status_note.is_some() || provider.metrics.is_empty() {
            h += METRIC_GAP + NOTE_H;
        }
        h += provider.metrics.len() as f32 * (METRIC_GAP + METRIC_H);
    }
    // +2px matching Figma's 1px inner border inset (top=17..bottom=406 -> 423px total).
    (h.round() as i32) + 2
}

/// When the usage was read, for the popup header.
pub fn updated_text(snapshot: &UsageSnapshot, now_unix_secs: i64) -> String {
    let partial = |p: &ProviderUsage| p.status_note.is_some() && !p.metrics.is_empty();
    if snapshot.providers.is_empty() {
        String::new()
    } else if snapshot.providers.iter().any(partial) {
        "leitura parcial".into()
    } else {
        snapshot.updated_ago_text(now_unix_secs)
    }
}

/// 5x5 chunky Silkscreen-style pixel glyphs for the `TOKENKITTY` wordmark.
pub fn pixel_glyph(ch: char) -> (&'static [u8], usize) {
    match ch {
        'T' => (&[0b11111, 0b00110, 0b00110, 0b00110, 0b00110], 5),
        'O' => (&[0b01110, 0b11011, 0b11011, 0b11011, 0b01110], 5),
        'K' => (&[0b11011, 0b11110, 0b11100, 0b11110, 0b11011], 5),
        'E' => (&[0b11111, 0b11000, 0b11110, 0b11000, 0b11111], 5),
        'N' => (&[0b11001, 0b11101, 0b11111, 0b10111, 0b10011], 5),
        'I' => (&[0b11, 0b11, 0b11, 0b11, 0b11], 2),
        'Y' => (&[0b11011, 0b11011, 0b01110, 0b00110, 0b00110], 5),
        _ => (&[0; 5], 4),
    }
}

#[cfg(windows)]
mod imp {
    use super::{
        AVATAR, CARD_TOP, DIVIDER_H, HEADER_H, Link, LinkHitRect, METRIC_GAP, METRIC_H, NOTE_H,
        PAD, POPUP_WIDTH, PROVIDER_HEADER_H, PopupCat, SECTION_GAP, WM_POPUP_EDIT_CAT,
        cat_edit_hit, compute_popup_height, pixel_glyph, updated_text,
    };
    use crate::collectors::now_unix_secs;
    use crate::ui::{self, palette};
    use std::cell::RefCell;
    use std::ffi::c_void;
    use tokenkitty_core::breed::Rgba;
    use tokenkitty_core::sprite::FACE_SIZE;
    use tokenkitty_core::usage::{BarTone, Provider, UsageSnapshot};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Direct2D::Common::{
        D2D_RECT_F, D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
    };
    use windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE;
    use windows::Win32::Graphics::Direct2D::{
        D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
        D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT,
        D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush,
    };
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_MEASURING_MODE_NATURAL, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
        DWRITE_TEXT_ALIGNMENT_TRAILING, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
    };
    use windows::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
        EndPaint, HDC, InvalidateRect, PAINTSTRUCT, SRCCOPY, SelectObject,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, GetClientRect, HWND_TOPMOST, IDC_ARROW, IDC_HAND,
        LoadCursorW, MA_NOACTIVATE, PostMessageW, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE,
        SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetCursor, SetWindowPos, ShowWindow,
        WM_COMMAND, WM_ERASEBKGND, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT,
        WM_PRINTCLIENT, WM_SETCURSOR, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_POPUP,
    };
    use windows::core::{PCWSTR, w};

    const WM_MOUSELEAVE: u32 = 0x02A3;

    struct PopupResources {
        d2d: ID2D1Factory,
        _dwrite: IDWriteFactory,
        dc_rt: ID2D1DCRenderTarget,
        fmt_11_reg: IDWriteTextFormat,
        fmt_11_med: IDWriteTextFormat,
        fmt_12_reg: IDWriteTextFormat,
        fmt_12_reg_ellipsis: IDWriteTextFormat,
        fmt_12_right_reg: IDWriteTextFormat,
        fmt_12_right_semi: IDWriteTextFormat,
        fmt_13_med: IDWriteTextFormat,
        fmt_14_semi: IDWriteTextFormat,
        fmt_16_semi_ellipsis: IDWriteTextFormat,
    }

    struct PopupState {
        hwnd: HWND,
        owner: HWND,
        visible: bool,
        mouse_inside: bool,
        /// Shows the "Provedores" header link (off in `--demo`, which has no provider setup).
        show_providers_link: bool,
        hovered_link: Option<Link>,
        hovered_cat: bool,
        links: Vec<LinkHitRect>,
        snapshot: UsageSnapshot,
        cat: PopupCat,
        resources: Option<PopupResources>,
    }

    thread_local! {
        static POPUP: RefCell<Option<PopupState>> = const { RefCell::new(None) };
    }

    fn rgba_f(c: Rgba) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: f32::from(c.r) / 255.0,
            g: f32::from(c.g) / 255.0,
            b: f32::from(c.b) / 255.0,
            a: f32::from(c.a) / 255.0,
        }
    }

    fn hex_f(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
        rgba_f(Rgba::rgb(r, g, b))
    }

    fn create_resources() -> windows::core::Result<PopupResources> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            // Software DC render target avoids D3D11/DXGI overhead (~45MB RAM saved) and
            // guarantees crisp rendering across GPU resets, RDP, PrintWindow, and screen capture.
            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let dc_rt = d2d.CreateDCRenderTarget(&rt_props)?;

            let make_fmt = |size: f32,
                            weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
                            align: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT|
             -> windows::core::Result<IDWriteTextFormat> {
                let fmt = dwrite.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("pt-BR"),
                )?;
                let _ = fmt.SetTextAlignment(align);
                Ok(fmt)
            };

            let fmt_12_reg_ellipsis = make_fmt(
                12.0,
                DWRITE_FONT_WEIGHT_REGULAR,
                DWRITE_TEXT_ALIGNMENT_LEADING,
            )?;
            ui::single_line_ellipsis(&dwrite, &fmt_12_reg_ellipsis)?;
            let fmt_16_semi_ellipsis = make_fmt(
                16.0,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
            )?;
            ui::single_line_ellipsis(&dwrite, &fmt_16_semi_ellipsis)?;

            Ok(PopupResources {
                fmt_12_reg_ellipsis,
                fmt_16_semi_ellipsis,
                fmt_11_reg: make_fmt(
                    11.0,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                )?,
                fmt_11_med: make_fmt(
                    11.0,
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                fmt_12_reg: make_fmt(
                    12.0,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                fmt_12_right_reg: make_fmt(
                    12.0,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                )?,
                fmt_12_right_semi: make_fmt(
                    12.0,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                )?,
                fmt_13_med: make_fmt(
                    13.0,
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                fmt_14_semi: make_fmt(
                    14.0,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                d2d,
                _dwrite: dwrite,
                dc_rt,
            })
        }
    }

    pub fn init_popup_window(
        initial: UsageSnapshot,
        owner: HWND,
        cat: PopupCat,
        show_providers_link: bool,
    ) -> windows::core::Result<HWND> {
        unsafe {
            let hinstance = GetModuleHandleW(None)?;
            let class_name = w!("TokenKittyUsagePopup");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(popup_wnd_proc),
                hInstance: hinstance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: class_name,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let h = compute_popup_height(&initial);
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class_name,
                w!("TokenKitty Limites"),
                WS_POPUP,
                0,
                0,
                POPUP_WIDTH,
                h,
                None,
                None,
                Some(hinstance.into()),
                None,
            )?;

            // Native Windows 11 rounded corners + native DWM shadow + #34363c 1px border.
            let corner_pref: u32 = DWMWCP_ROUND.0 as u32;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner_pref as *const u32).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            );
            // COLORREF is 0x00BBGGRR for #34363c -> 0x003c3634
            let border_color: u32 = 0x003c_3634;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&border_color as *const u32).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            );

            let resources = create_resources().ok();
            POPUP.with(|cell| {
                *cell.borrow_mut() = Some(PopupState {
                    hwnd,
                    owner,
                    visible: false,
                    mouse_inside: false,
                    show_providers_link,
                    hovered_link: None,
                    hovered_cat: false,
                    links: Vec::new(),
                    snapshot: initial,
                    cat,
                    resources,
                });
            });
            Ok(hwnd)
        }
    }

    pub fn shutdown() {
        // Release Direct2D while COM and the Windows thread pool are still alive.
        POPUP.with(|cell| drop(cell.borrow_mut().take()));
    }

    pub fn update_popup_cat(cat: PopupCat) {
        let mut redraw_hwnd = None;
        POPUP.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                state.cat = cat;
                if state.visible {
                    redraw_hwnd = Some(state.hwnd);
                }
            }
        });
        if let Some(hwnd) = redraw_hwnd {
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
    }

    pub fn update_popup_snapshot(snapshot: UsageSnapshot) {
        let mut redraw_hwnd = None;
        POPUP.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                state.snapshot = snapshot;
                if state.visible {
                    redraw_hwnd = Some(state.hwnd);
                }
            }
        });
        if let Some(hwnd) = redraw_hwnd {
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
    }

    pub fn show_popup_at(x: i32, y: i32) {
        let mut to_show = None;
        POPUP.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                let h = compute_popup_height(&state.snapshot);
                state.visible = true;
                to_show = Some((state.hwnd, h));
            }
        });
        if let Some((hwnd, h)) = to_show {
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    x,
                    y,
                    POPUP_WIDTH,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
    }

    pub fn hide_popup() {
        let mut to_hide = None;
        POPUP.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut()
                && state.visible
            {
                state.visible = false;
                state.mouse_inside = false;
                state.hovered_link = None;
                state.hovered_cat = false;
                to_hide = Some(state.hwnd);
            }
        });
        if let Some(hwnd) = to_hide {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    pub fn is_popup_visible() -> bool {
        POPUP.with(|cell| cell.borrow().as_ref().is_some_and(|s| s.visible))
    }

    pub fn is_mouse_inside_popup() -> bool {
        POPUP.with(|cell| cell.borrow().as_ref().is_some_and(|s| s.mouse_inside))
    }

    pub fn popup_height_current() -> i32 {
        POPUP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map_or(478, |s| compute_popup_height(&s.snapshot))
        })
    }

    unsafe fn draw_pixel_wordmark(
        rt: &ID2D1DCRenderTarget,
        brush: &ID2D1SolidColorBrush,
        origin_x: f32,
        origin_y: f32,
    ) {
        let mut cursor_x = origin_x;
        let px = 1.75_f32;
        for ch in "TOKENKITTY".chars() {
            let (rows, w) = pixel_glyph(ch);
            for (ry, &bits) in rows.iter().enumerate() {
                for rx in 0..w {
                    if (bits >> (w - 1 - rx)) & 1 != 0 {
                        let rect = D2D_RECT_F {
                            left: cursor_x + rx as f32 * px,
                            top: origin_y + ry as f32 * px,
                            right: cursor_x + (rx + 1) as f32 * px,
                            bottom: origin_y + (ry + 1) as f32 * px,
                        };
                        unsafe { rt.FillRectangle(&rect, brush) };
                    }
                }
            }
            cursor_x += (w as f32 + 1.4) * px;
        }
    }

    unsafe fn draw_text(
        rt: &ID2D1DCRenderTarget,
        fmt: &IDWriteTextFormat,
        brush: &ID2D1SolidColorBrush,
        text: &str,
        bounds: [f32; 4],
    ) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let rect = D2D_RECT_F {
            left: bounds[0],
            top: bounds[1],
            right: bounds[2],
            bottom: bounds[3],
        };
        unsafe {
            rt.DrawText(
                &wide,
                fmt,
                &rect,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    unsafe fn render_popup_to_hdc(hwnd: HWND, target_hdc: HDC) {
        let mut rc = RECT::default();
        let _ = unsafe { GetClientRect(hwnd, &mut rc) };
        let w = (rc.right - rc.left).max(1);
        let h = (rc.bottom - rc.top).max(1);

        // Double-buffer via compatible memory DC so repaints never flicker.
        let mem_dc = unsafe { CreateCompatibleDC(Some(target_hdc)) };
        let mem_bmp = unsafe { CreateCompatibleBitmap(target_hdc, w, h) };
        let old_bmp = unsafe { SelectObject(mem_dc, mem_bmp.into()) };

        POPUP.with(|cell| {
            let mut guard = cell.borrow_mut();
            let Some(state) = guard.as_mut() else {
                return;
            };
            let Some(res) = state.resources.as_mut() else {
                return;
            };

            let rt = &res.dc_rt;
            if unsafe { rt.BindDC(mem_dc, &rc) }.is_err() {
                return;
            }

            unsafe {
                rt.BeginDraw();
                rt.Clear(Some(&hex_f(0x20, 0x21, 0x25)));
            }

            let Ok(b_primary) =
                (unsafe { rt.CreateSolidColorBrush(&hex_f(0xf1, 0xef, 0xe9), None) })
            else {
                let _ = unsafe { rt.EndDraw(None, None) };
                return;
            };
            let Ok(b_body) = (unsafe { rt.CreateSolidColorBrush(&hex_f(0xd9, 0xd7, 0xd2), None) })
            else {
                let _ = unsafe { rt.EndDraw(None, None) };
                return;
            };
            let Ok(b_muted) = (unsafe { rt.CreateSolidColorBrush(&hex_f(0x8b, 0x8f, 0x98), None) })
            else {
                let _ = unsafe { rt.EndDraw(None, None) };
                return;
            };
            let Ok(b_pill_bg) =
                (unsafe { rt.CreateSolidColorBrush(&hex_f(0x2d, 0x2f, 0x35), None) })
            else {
                let _ = unsafe { rt.EndDraw(None, None) };
                return;
            };
            let Ok(b_pill_fg) =
                (unsafe { rt.CreateSolidColorBrush(&hex_f(0xa9, 0xad, 0xb6), None) })
            else {
                let _ = unsafe { rt.EndDraw(None, None) };
                return;
            };
            let Ok(b_track) = (unsafe { rt.CreateSolidColorBrush(&hex_f(0x34, 0x36, 0x3c), None) })
            else {
                let _ = unsafe { rt.EndDraw(None, None) };
                return;
            };
            let Ok(b_red) = (unsafe { rt.CreateSolidColorBrush(&hex_f(0xef, 0x5a, 0x5a), None) })
            else {
                let _ = unsafe { rt.EndDraw(None, None) };
                return;
            };

            let left = PAD + 1.0;
            let right = (POPUP_WIDTH as f32) - PAD - 1.0;
            let inner_w = right - left; // 286px matching Figma

            // Subtle 1px inner border matching Figma `#34363c`
            unsafe {
                let border_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: 0.5,
                        top: 0.5,
                        right: (w as f32) - 0.5,
                        bottom: (h as f32) - 0.5,
                    },
                    radiusX: 11.5,
                    radiusY: 11.5,
                };
                rt.DrawRoundedRectangle(&border_rr, &b_track, 1.0, None);
            }

            let mut y = PAD + 1.0;

            state.links.clear();
            unsafe {
                draw_pixel_wordmark(rt, &b_primary, left, y + 3.0);
                let mut time_right = right;
                if state.show_providers_link {
                    let link = LinkHitRect {
                        action: Link::Providers,
                        left: right - 70.0,
                        top: y - 4.0,
                        right: right + 2.0,
                        bottom: y + 20.0,
                    };
                    state.links.push(link);
                    draw_text(
                        rt,
                        &res.fmt_12_right_semi,
                        if state.hovered_link == Some(Link::Providers) {
                            &b_primary
                        } else {
                            &b_pill_fg
                        },
                        "Provedores",
                        [link.left, y, right, y + 18.0],
                    );
                    time_right -= 74.0;
                }
                let ago = updated_text(&state.snapshot, now_unix_secs());
                draw_text(
                    rt,
                    &res.fmt_11_reg,
                    &b_muted,
                    &ago,
                    [left + 80.0, y + 2.0, time_right, y + 18.0],
                );
            }

            // --- Cat card (Figma "selo B2"): face 2x + pencil badge, name, coat, mood ---
            let card_top = y + CARD_TOP;
            if let Ok(b_tmp) =
                unsafe { rt.CreateSolidColorBrush(&ui::color_f(palette::CHIP), None) }
            {
                unsafe {
                    let tile = ui::rounded(left, card_top, left + AVATAR, card_top + AVATAR, 12.0);
                    if state.hovered_cat {
                        b_tmp.SetColor(&ui::color_f(palette::CHIP_HOVER));
                    }
                    rt.FillRoundedRectangle(&tile, &b_tmp);
                    ui::draw_pixel_art(
                        rt,
                        &b_tmp,
                        &state.cat.face,
                        FACE_SIZE,
                        left + 4.0,
                        card_top + 4.0,
                        2.0,
                    );
                    b_tmp.SetColor(&ui::color_f(palette::ACCENT));
                    if state.hovered_cat {
                        let ring = ui::rounded(
                            left + 1.0,
                            card_top + 1.0,
                            left + AVATAR - 1.0,
                            card_top + AVATAR - 1.0,
                            11.0,
                        );
                        rt.DrawRoundedRectangle(&ring, &b_tmp, 2.0, None);
                    }
                    // Badge: 22px accent circle with a 2px popup-colored ring, 8px outside the corner.
                    let (cx, cy) = (left + AVATAR - 3.0, card_top + 3.0);
                    b_tmp.SetColor(&ui::color_f(palette::SURFACE));
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: ui::v2(cx, cy),
                            radiusX: 13.0,
                            radiusY: 13.0,
                        },
                        &b_tmp,
                    );
                    b_tmp.SetColor(&ui::color_f(palette::ACCENT));
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: ui::v2(cx, cy),
                            radiusX: 11.0,
                            radiusY: 11.0,
                        },
                        &b_tmp,
                    );
                    b_tmp.SetColor(&ui::color_f(palette::WHITE));
                    ui::draw_pencil(rt, &res.d2d, &b_tmp, cx - 5.5, cy - 5.5, 11.0);
                }
            }

            let text_left = left + AVATAR + 12.0;
            unsafe {
                draw_text(
                    rt,
                    &res.fmt_16_semi_ellipsis,
                    &b_primary,
                    &state.cat.name,
                    [text_left, card_top + 2.0, right, card_top + 24.0],
                );
                draw_text(
                    rt,
                    &res.fmt_12_reg_ellipsis,
                    &b_muted,
                    &state.cat.subtitle,
                    [text_left, card_top + 25.5, right, card_top + 42.0],
                );
            }
            let dot_color = state.snapshot.tiredness().dot_color();
            if let Ok(b_dot) = unsafe { rt.CreateSolidColorBrush(&rgba_f(dot_color), None) } {
                unsafe {
                    let dot = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: text_left,
                            top: card_top + 48.5,
                            right: text_left + 7.0,
                            bottom: card_top + 55.5,
                        },
                        radiusX: 3.5,
                        radiusY: 3.5,
                    };
                    rt.FillRoundedRectangle(&dot, &b_dot);
                }
            }
            let summary = state.snapshot.summary_line();
            unsafe {
                draw_text(
                    rt,
                    &res.fmt_12_reg_ellipsis,
                    &b_body,
                    &summary,
                    [text_left + 13.0, card_top + 43.5, right, card_top + 61.0],
                );
            }

            y += HEADER_H;

            // --- Provider sections ---
            for provider_usage in &state.snapshot.providers {
                y += SECTION_GAP;
                unsafe {
                    let div = D2D_RECT_F {
                        left,
                        top: y,
                        right,
                        bottom: y + DIVIDER_H,
                    };
                    rt.FillRectangle(&div, &b_pill_bg);
                }
                y += DIVIDER_H + SECTION_GAP;

                let name = provider_usage.provider.label();
                unsafe {
                    draw_text(
                        rt,
                        &res.fmt_14_semi,
                        &b_primary,
                        name,
                        [left, y - 2.0, left + 110.0, y + 18.0],
                    );
                }
                let name_w = match provider_usage.provider {
                    Provider::Claude => 48.0,
                    Provider::Codex => 44.0,
                    Provider::Antigravity => 75.0,
                };
                if let Some(plan) = &provider_usage.plan {
                    let pill_w = (plan.len() as f32 * 6.0 + 12.0).max(30.0);
                    let pill_left = left + name_w + 8.0;
                    let pill_rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: pill_left,
                            top: y,
                            right: pill_left + pill_w,
                            bottom: y + 17.0,
                        },
                        radiusX: 4.0,
                        radiusY: 4.0,
                    };
                    unsafe {
                        rt.FillRoundedRectangle(&pill_rr, &b_pill_bg);
                        draw_text(
                            rt,
                            &res.fmt_11_med,
                            &b_pill_fg,
                            plan,
                            [pill_left, y + 1.0, pill_left + pill_w, y + 17.0],
                        );
                    }
                }

                let link_rect = LinkHitRect {
                    action: Link::Dashboard(provider_usage.provider),
                    left: right - 54.0,
                    top: y - 2.0,
                    right: right + 2.0,
                    bottom: y + 18.0,
                };
                state.links.push(link_rect);
                let link_brush = if state.hovered_link == Some(link_rect.action) {
                    &b_primary
                } else {
                    &b_muted
                };
                unsafe {
                    draw_text(
                        rt,
                        &res.fmt_12_right_reg,
                        link_brush,
                        "Abrir \u{2197}",
                        [link_rect.left, y, right, y + 17.0],
                    );
                }

                y += PROVIDER_HEADER_H;

                if provider_usage.status_note.is_some() || provider_usage.metrics.is_empty() {
                    y += METRIC_GAP;
                    let note = provider_usage
                        .status_note
                        .as_deref()
                        .unwrap_or("Sem dados disponíveis");
                    unsafe {
                        draw_text(
                            rt,
                            &res.fmt_12_reg,
                            &b_muted,
                            note,
                            [left, y, right, y + NOTE_H],
                        );
                    }
                    y += NOTE_H;
                }
                if !provider_usage.metrics.is_empty() {
                    for metric in &provider_usage.metrics {
                        y += METRIC_GAP;
                        let pct_str =
                            format!("{}%", metric.rounded_percent(provider_usage.provider));
                        let pct_brush = if metric.tone() == BarTone::Critical {
                            &b_red
                        } else {
                            &b_body
                        };

                        unsafe {
                            draw_text(
                                rt,
                                &res.fmt_13_med,
                                &b_body,
                                &metric.label,
                                [left, y - 1.0, left + 145.0, y + 16.0],
                            );
                            draw_text(
                                rt,
                                &res.fmt_12_right_reg,
                                &b_muted,
                                &metric.reset_display,
                                [left + 120.0, y, right - 42.0, y + 16.0],
                            );
                            draw_text(
                                rt,
                                &res.fmt_12_right_semi,
                                pct_brush,
                                &pct_str,
                                [right - 40.0, y, right, y + 16.0],
                            );
                        }

                        let bar_top = y + 23.0;
                        let track_rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left,
                                top: bar_top,
                                right,
                                bottom: bar_top + 5.0,
                            },
                            radiusX: 2.5,
                            radiusY: 2.5,
                        };
                        unsafe { rt.FillRoundedRectangle(&track_rr, &b_track) };

                        let fill_w = (inner_w * (metric.used_percent / 100.0)).clamp(0.0, inner_w);
                        if fill_w > 0.5
                            && let Ok(b_fill) = (unsafe {
                                rt.CreateSolidColorBrush(&rgba_f(metric.tone().color()), None)
                            })
                        {
                            let fill_rr = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left,
                                    top: bar_top,
                                    right: left + fill_w.max(5.0),
                                    bottom: bar_top + 5.0,
                                },
                                radiusX: 2.5,
                                radiusY: 2.5,
                            };
                            unsafe { rt.FillRoundedRectangle(&fill_rr, &b_fill) };
                        }

                        y += METRIC_H;
                    }
                }
            }

            let _ = unsafe { rt.EndDraw(None, None) };
        });

        unsafe {
            let _ = BitBlt(target_hdc, 0, 0, w, h, Some(mem_dc), 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(mem_bmp.into());
            let _ = DeleteDC(mem_dc);
        }
    }

    fn open_url(url: &str) {
        let wide: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let _ = ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }

    unsafe extern "system" fn popup_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
                unsafe { render_popup_to_hdc(hwnd, hdc) };
                let _ = unsafe { EndPaint(hwnd, &ps) };
                LRESULT(0)
            }
            WM_PRINTCLIENT => {
                let hdc = HDC(wparam.0 as *mut c_void);
                if !hdc.0.is_null() {
                    unsafe { render_popup_to_hdc(hwnd, hdc) };
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let mut need_track = false;
                let mut need_redraw = false;

                POPUP.with(|cell| {
                    if let Some(state) = cell.borrow_mut().as_mut() {
                        if !state.mouse_inside {
                            state.mouse_inside = true;
                            need_track = true;
                        }
                        let new_hover = state
                            .links
                            .iter()
                            .find(|r| r.contains(x, y))
                            .map(|r| r.action);
                        if new_hover != state.hovered_link {
                            state.hovered_link = new_hover;
                            need_redraw = true;
                        }
                        let over_cat = cat_edit_hit(x, y);
                        if over_cat != state.hovered_cat {
                            state.hovered_cat = over_cat;
                            need_redraw = true;
                        }
                    }
                });

                if need_track {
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
                if need_redraw {
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                POPUP.with(|cell| {
                    if let Some(state) = cell.borrow_mut().as_mut() {
                        state.mouse_inside = false;
                        if state.hovered_link.is_some() || state.hovered_cat {
                            state.hovered_link = None;
                            state.hovered_cat = false;
                            unsafe {
                                let _ = InvalidateRect(Some(hwnd), None, false);
                            }
                        }
                    }
                });
                LRESULT(0)
            }
            WM_SETCURSOR => {
                let hovering_link = POPUP.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .is_some_and(|s| s.hovered_link.is_some() || s.hovered_cat)
                });
                unsafe {
                    if let Ok(cursor) =
                        LoadCursorW(None, if hovering_link { IDC_HAND } else { IDC_ARROW })
                    {
                        SetCursor(Some(cursor));
                    }
                }
                LRESULT(1)
            }
            WM_LBUTTONUP => {
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let clicked = POPUP.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .and_then(|s| s.links.iter().find(|r| r.contains(x, y)).map(|r| r.action))
                });
                match clicked {
                    Some(Link::Dashboard(provider)) => open_url(provider.dashboard_url()),
                    Some(Link::Providers) => {
                        let owner = POPUP.with(|cell| cell.borrow().as_ref().map(|s| s.owner));
                        if let Some(owner) = owner {
                            unsafe {
                                let _ = PostMessageW(
                                    Some(owner),
                                    WM_COMMAND,
                                    WPARAM(crate::tray::CMD_PROVIDERS as usize),
                                    LPARAM(0),
                                );
                            }
                        }
                    }
                    None if cat_edit_hit(x, y) => {
                        let owner = POPUP.with(|cell| cell.borrow().as_ref().map(|s| s.owner));
                        if let Some(owner) = owner {
                            unsafe {
                                let _ = PostMessageW(
                                    Some(owner),
                                    WM_POPUP_EDIT_CAT,
                                    WPARAM(0),
                                    LPARAM(0),
                                );
                            }
                        }
                    }
                    None => {}
                }
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }
}

#[cfg(windows)]
pub use imp::{
    hide_popup, init_popup_window, is_mouse_inside_popup, is_popup_visible, popup_height_current,
    show_popup_at, shutdown, update_popup_cat, update_popup_snapshot,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_height_matches_figma_b2_478px_for_five_metrics() {
        // Figma "Versão B2": 423px list popup + 55px taller header with the cat card.
        let snap = UsageSnapshot::demo_figma(1_797_180_000);
        assert_eq!(compute_popup_height(&snap), 478);
    }

    #[test]
    fn popup_height_shrinks_when_antigravity_third_party_pool_is_hidden() {
        use tokenkitty_core::config::{AntigravityMode, Providers};
        use tokenkitty_core::usage::{LimitMetric, MetricPool, ProviderUsage};

        let third_party = MetricPool::ThirdParty {
            claude: true,
            codex: true,
        };
        let raw = UsageSnapshot {
            providers: vec![ProviderUsage {
                provider: Provider::Antigravity,
                plan: None,
                metrics: vec![
                    LimitMetric::new("Gemini (5h)", "5h", 1.0, "Reseta 22:09"),
                    LimitMetric::new("Gemini (Semanal)", "semanal", 3.0, "Reseta ter 08:02"),
                    LimitMetric::new("Claude / GPT (5h)", "5h", 0.0, "Sem uso ativo")
                        .with_pool(third_party),
                    LimitMetric::new("Claude / GPT (Semanal)", "semanal", 0.0, "Sem uso ativo")
                        .with_pool(third_party),
                ],
                status_note: None,
            }],
            updated_unix_secs: Some(1_797_180_000),
        };
        let only_ag = Providers {
            antigravity: AntigravityMode::Automatic,
            ..Default::default()
        };
        let with_claude = Providers {
            claude: true,
            ..only_ag
        };
        let full_h = compute_popup_height(&raw.for_display(only_ag));
        let compact_h = compute_popup_height(&raw.for_display(with_claude));
        assert_eq!(full_h - compact_h, 2 * (METRIC_GAP + METRIC_H) as i32);
    }

    #[test]
    fn cat_edit_hit_covers_avatar_badge_and_name_only() {
        // Avatar tile (17,47)-(81,111) and badge circle centered at (78,50).
        assert!(cat_edit_hit(40.0, 80.0));
        assert!(cat_edit_hit(86.0, 42.0));
        // Name line next to the avatar.
        assert!(cat_edit_hit(120.0, 58.0));
        // Wordmark row, mood line and provider sections are not clickable for editing.
        assert!(!cat_edit_hit(40.0, 25.0));
        assert!(!cat_edit_hit(150.0, 100.0));
        assert!(!cat_edit_hit(40.0, 160.0));
    }

    #[test]
    fn link_hit_rect_bounds_work() {
        let r = LinkHitRect {
            action: Link::Dashboard(Provider::Claude),
            left: 240.0,
            top: 88.0,
            right: 304.0,
            bottom: 108.0,
        };
        assert!(r.contains(260.0, 95.0));
        assert!(!r.contains(200.0, 95.0));
    }
}
