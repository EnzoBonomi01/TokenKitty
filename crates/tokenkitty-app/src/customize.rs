//! "Personalizar gatinho": name + coat editor (Figma frame `Personalizar gatinho`, page 03).
//! Opened only from the pencil on the popup's cat face.

use tokenkitty_core::breed::{CatBreed, CatCoat, Rgba};

pub const WINDOW_WIDTH: i32 = 360;
/// Window height with a ready-made breed selected (Figma `raça pronta`).
pub const HEIGHT_PRESET: i32 = 525;
/// Window height with "Outra cor" selected: adds the hex row (36px + 8px gap).
pub const HEIGHT_CUSTOM: i32 = 569;

/// Posted to the owner when the user clicks "Salvar"; read the values with `take_customize_result`.
pub const WM_CUSTOMIZE_SAVED: u32 = 0x8000 + 7; // WM_APP + 7

/// Lilac used in Figma when "Outra cor" is picked for the first time.
pub const DEFAULT_CUSTOM_COLOR: Rgba = Rgba::rgb(0x9b, 0x8c, 0xe0);

/// Short tile labels in Figma order; tile `i < 7` is `CatBreed::ALL[i]`, tile 7 is "Outra cor".
pub const TILE_LABELS: [&str; 8] = [
    "Laranja",
    "Cinza",
    "Preto",
    "Branco",
    "Frajola",
    "Siamês",
    "Tricolor",
    "Outra cor",
];
pub const CUSTOM_TILE: usize = 7;

const LEFT: f32 = 17.0;
const RIGHT: f32 = WINDOW_WIDTH as f32 - 17.0;
pub const TITLE_BAR_H: f32 = 44.0;
pub const NAME_BOX: [f32; 4] = [LEFT, 237.0, RIGHT + 2.0, 273.0];
pub const HEX_BOX: [f32; 4] = [61.0, 468.0, 181.0, 504.0];
pub const SWATCH: [f32; 4] = [LEFT, 468.0, 53.0, 504.0];
pub const PICK_BUTTON: [f32; 4] = [189.0, 468.0, RIGHT + 2.0, 504.0];
pub const CLOSE_BUTTON: [f32; 4] = [323.0, 10.0, 351.0, 42.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Close,
    Tile(usize),
    NameInput,
    HexInput,
    PickColor,
    Cancel,
    Save,
}

impl Hit {
    /// Targets that act on click (hand cursor).
    pub const fn is_button(self) -> bool {
        !matches!(self, Self::NameInput | Self::HexInput)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomizeResult {
    pub name: String,
    pub coat: CatCoat,
}

pub const fn window_height(custom: bool) -> i32 {
    if custom { HEIGHT_CUSTOM } else { HEIGHT_PRESET }
}

/// Color option tile `i` (4 columns x 2 rows of 76x70, 8px gaps).
pub fn tile_rect(i: usize) -> [f32; 4] {
    let x = LEFT + 84.0 * (i % 4) as f32;
    let y = 312.0 + 78.0 * (i / 4) as f32;
    [x, y, x + 76.0, y + 70.0]
}

pub const fn footer_top(custom: bool) -> f32 {
    if custom { 520.0 } else { 476.0 }
}

pub fn cancel_rect(custom: bool) -> [f32; 4] {
    let top = footer_top(custom);
    [190.0, top, 270.0, top + 32.0]
}

pub fn save_rect(custom: bool) -> [f32; 4] {
    let top = footer_top(custom);
    [278.0, top, RIGHT, top + 32.0]
}

fn inside(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && x < r[2] && y >= r[1] && y < r[3]
}

pub fn hit_test(x: f32, y: f32, custom: bool) -> Option<Hit> {
    if inside(CLOSE_BUTTON, x, y) {
        return Some(Hit::Close);
    }
    if let Some(i) = (0..TILE_LABELS.len()).find(|&i| inside(tile_rect(i), x, y)) {
        return Some(Hit::Tile(i));
    }
    if inside(NAME_BOX, x, y) {
        return Some(Hit::NameInput);
    }
    if custom && inside(HEX_BOX, x, y) {
        return Some(Hit::HexInput);
    }
    if custom && inside(PICK_BUTTON, x, y) {
        return Some(Hit::PickColor);
    }
    if inside(cancel_rect(custom), x, y) {
        return Some(Hit::Cancel);
    }
    if inside(save_rect(custom), x, y) {
        return Some(Hit::Save);
    }
    None
}

/// Tile that represents `coat` (custom colors map to "Outra cor").
pub fn tile_for_coat(coat: CatCoat) -> usize {
    match coat {
        CatCoat::Breed(breed) => CatBreed::ALL.iter().position(|&b| b == breed).unwrap_or(1),
        CatCoat::Custom(_) => CUSTOM_TILE,
    }
}

/// Coat for the selected tile.
pub fn coat_for_tile(tile: usize, custom_color: Rgba) -> CatCoat {
    CatBreed::ALL
        .get(tile)
        .map_or(CatCoat::Custom(custom_color), |&b| CatCoat::Breed(b))
}

/// Top of the window after switching between preset and custom heights, keeping its bottom edge
/// fixed (the window sits right above the cat on the taskbar).
pub const fn resized_top(top: i32, was_custom: bool, custom: bool) -> i32 {
    top + window_height(was_custom) - window_height(custom)
}

#[cfg(windows)]
pub use imp::{
    close_customize, customize_pre_translate, is_customize_open, open_customize,
    take_customize_result,
};

#[cfg(windows)]
mod imp {
    use super::{
        CLOSE_BUTTON, CUSTOM_TILE, CustomizeResult, DEFAULT_CUSTOM_COLOR, HEX_BOX, Hit, NAME_BOX,
        PICK_BUTTON, SWATCH, TILE_LABELS, TITLE_BAR_H, WINDOW_WIDTH, WM_CUSTOMIZE_SAVED,
        cancel_rect, coat_for_tile, hit_test, resized_top, save_rect, tile_for_coat, tile_rect,
        window_height,
    };
    use crate::ui::{self, colorref, palette, to_wide};
    use std::cell::RefCell;
    use std::ffi::c_void;
    use tokenkitty_core::breed::{CatCoat, Rgba, format_hex_color, parse_hex_color};
    use tokenkitty_core::config::{MAX_CAT_NAME_CHARS, sanitize_cat_name};
    use tokenkitty_core::sprite::{FACE_SIZE, SPRITE_SIZE, SpriteFrame, SpriteId};
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Direct2D::Common::{
        D2D1_ALPHA_MODE_IGNORE, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_PIXEL_FORMAT,
    };
    use windows::Win32::Graphics::Direct2D::{
        D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
        D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory,
        ID2D1RenderTarget, ID2D1SolidColorBrush,
    };
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR,
        DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
        DWRITE_TEXT_ALIGNMENT_TRAILING, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
    };
    use windows::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_ROUND, DwmSetWindowAttribute,
    };
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap,
        CreateCompatibleDC, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DeleteDC, DeleteObject,
        EndPaint, FW_NORMAL, HBRUSH, HDC, HFONT, InvalidateRect, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
        SRCCOPY, ScreenToClient, SelectObject, SetBkColor, SetTextColor,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Controls::Dialogs::{
        CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, EN_CHANGE, EN_KILLFOCUS, EN_SETFOCUS,
        ES_AUTOHSCROLL, GetClientRect, GetWindowRect, GetWindowTextW, HMENU, HTCAPTION, IDC_ARROW,
        IDC_HAND, IDCANCEL, IDOK, IsDialogMessageW, LoadCursorW, MSG, PostMessageW, RegisterClassW,
        SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetCursor,
        SetForegroundWindow, SetWindowPos, SetWindowTextW, ShowWindow, WINDOW_STYLE, WM_COMMAND,
        WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCHITTEST,
        WM_PAINT, WM_SETCURSOR, WM_SETFONT, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN, WS_EX_APPWINDOW,
        WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    };
    use windows::core::{PCWSTR, w};

    // Edit-control messages (winuser.h); they live behind the `Win32_UI_Controls` feature in windows-rs.
    const EM_SETSEL: u32 = 0x00B1;
    const EM_LIMITTEXT: u32 = 0x00C5;
    const EM_SETMARGINS: u32 = 0x00D3;

    const WM_MOUSELEAVE: u32 = 0x02A3;
    const ID_NAME: usize = 101;
    const ID_HEX: usize = 102;

    struct Resources {
        d2d: ID2D1Factory,
        dwrite: IDWriteFactory,
        dc_rt: ID2D1DCRenderTarget,
        fmt_14_semi: IDWriteTextFormat,
        fmt_13_close: IDWriteTextFormat,
        fmt_12_med: IDWriteTextFormat,
        fmt_12_med_center: IDWriteTextFormat,
        fmt_12_semi_center: IDWriteTextFormat,
        fmt_11_med: IDWriteTextFormat,
        fmt_11_med_center: IDWriteTextFormat,
        fmt_11_reg_right: IDWriteTextFormat,
    }

    struct State {
        hwnd: HWND,
        owner: HWND,
        name_edit: HWND,
        hex_edit: HWND,
        font: HFONT,
        input_brush: HBRUSH,
        selected: usize,
        custom_color: Rgba,
        hex_valid: bool,
        focus: Option<Hit>,
        hover: Option<Hit>,
        tracking_leave: bool,
        /// Faces for the 8 tiles (tile 7 follows `custom_color`).
        faces: Vec<Vec<Rgba>>,
        preview: SpriteFrame,
        custom_colors: [COLORREF; 16],
        res: Option<Resources>,
    }

    impl State {
        fn is_custom(&self) -> bool {
            self.selected == CUSTOM_TILE
        }

        fn coat(&self) -> CatCoat {
            coat_for_tile(self.selected, self.custom_color)
        }

        fn refresh_custom_art(&mut self) {
            self.faces[CUSTOM_TILE] = SpriteFrame::face_pixels(CatCoat::Custom(self.custom_color));
            self.preview = SpriteFrame::render(self.coat(), SpriteId::IdleNormal, false);
        }
    }

    thread_local! {
        static WINDOW: RefCell<Option<State>> = const { RefCell::new(None) };
        static RESULT: RefCell<Option<CustomizeResult>> = const { RefCell::new(None) };
    }

    pub fn is_customize_open() -> bool {
        WINDOW.with(|cell| cell.borrow().is_some())
    }

    pub fn take_customize_result() -> Option<CustomizeResult> {
        RESULT.with(|cell| cell.borrow_mut().take())
    }

    /// Routes Tab/Enter/Esc to the editor while it is open. Returns `true` when consumed.
    pub fn customize_pre_translate(msg: &MSG) -> bool {
        let Some(hwnd) = WINDOW.with(|cell| cell.borrow().as_ref().map(|s| s.hwnd)) else {
            return false;
        };
        unsafe { IsDialogMessageW(hwnd, msg).as_bool() }
    }

    fn create_resources() -> windows::core::Result<Resources> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let dc_rt = d2d.CreateDCRenderTarget(&props)?;
            let f = |size, weight, align| ui::text_format(&dwrite, "Segoe UI", size, weight, align);
            Ok(Resources {
                fmt_14_semi: f(
                    14.0,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                fmt_13_close: f(
                    13.0,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                fmt_12_med: f(
                    12.0,
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                fmt_12_med_center: f(
                    12.0,
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                fmt_12_semi_center: f(
                    12.0,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                fmt_11_med: f(
                    11.0,
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                fmt_11_med_center: f(
                    11.0,
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                fmt_11_reg_right: f(
                    11.0,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                )?,
                d2d,
                dwrite,
                dc_rt,
            })
        }
    }

    fn create_edit(
        parent: HWND,
        id: usize,
        text: &str,
        bounds: [i32; 4],
        visible: bool,
        font: HFONT,
        limit: usize,
    ) -> windows::core::Result<HWND> {
        unsafe {
            let hinstance = GetModuleHandleW(None)?;
            let mut style = WS_CHILD | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
            if visible {
                style |= WS_VISIBLE;
            }
            let wide = to_wide(text);
            let edit = CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                PCWSTR(wide.as_ptr()),
                style,
                bounds[0],
                bounds[1],
                bounds[2],
                bounds[3],
                Some(parent),
                Some(HMENU(id as *mut c_void)),
                Some(hinstance.into()),
                None,
            )?;
            SendMessageW(
                edit,
                WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(1)),
            );
            SendMessageW(edit, EM_LIMITTEXT, Some(WPARAM(limit)), None);
            SendMessageW(edit, EM_SETMARGINS, Some(WPARAM(1)), Some(LPARAM(0)));
            Ok(edit)
        }
    }

    /// Destroys the editor if it is open; its WM_DESTROY releases the window state.
    pub fn close_customize() {
        if let Some(hwnd) = WINDOW.with(|cell| cell.borrow().as_ref().map(|s| s.hwnd)) {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }

    /// Opens the editor with its top-left at `origin` (or focuses it when already open).
    pub fn open_customize(owner: HWND, name: &str, coat: CatCoat, origin: (i32, i32)) {
        if let Some(hwnd) = WINDOW.with(|cell| cell.borrow().as_ref().map(|s| s.hwnd)) {
            unsafe {
                let _ = SetForegroundWindow(hwnd);
            }
            return;
        }
        let _ = try_open(owner, name, coat, origin);
    }

    fn try_open(
        owner: HWND,
        name: &str,
        coat: CatCoat,
        origin: (i32, i32),
    ) -> windows::core::Result<()> {
        let selected = tile_for_coat(coat);
        let custom_color = match coat {
            CatCoat::Custom(c) => c,
            CatCoat::Breed(_) => DEFAULT_CUSTOM_COLOR,
        };
        let custom = selected == CUSTOM_TILE;
        unsafe {
            let hinstance = GetModuleHandleW(None)?;
            let class_name = w!("TokenKittyCustomize");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinstance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: class_name,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_APPWINDOW,
                class_name,
                w!("Personalizar gatinho"),
                WS_POPUP | WS_CLIPCHILDREN | WS_SYSMENU,
                origin.0,
                origin.1,
                WINDOW_WIDTH,
                window_height(custom),
                None,
                None,
                Some(hinstance.into()),
                None,
            )?;

            let corner: u32 = DWMWCP_ROUND.0 as u32;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corner).cast::<c_void>(),
                4,
            );
            let border: u32 = colorref(palette::BORDER);
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&raw const border).cast::<c_void>(),
                4,
            );
            let dark: u32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const dark).cast::<c_void>(),
                4,
            );

            let font = CreateFontW(
                -13,
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe UI"),
            );
            let input_brush = CreateSolidBrush(COLORREF(colorref(palette::SURFACE_SUNKEN)));
            let name_edit = create_edit(
                hwnd,
                ID_NAME,
                name,
                [27, 246, 272, 18],
                true,
                font,
                MAX_CAT_NAME_CHARS,
            )?;
            let hex_edit = create_edit(
                hwnd,
                ID_HEX,
                &format_hex_color(custom_color),
                [71, 477, 100, 18],
                custom,
                font,
                7,
            )?;

            let faces = (0..TILE_LABELS.len())
                .map(|i| SpriteFrame::face_pixels(coat_for_tile(i, custom_color)))
                .collect();
            WINDOW.with(|cell| {
                *cell.borrow_mut() = Some(State {
                    hwnd,
                    owner,
                    name_edit,
                    hex_edit,
                    font,
                    input_brush,
                    selected,
                    custom_color,
                    hex_valid: true,
                    focus: None,
                    hover: None,
                    tracking_leave: false,
                    faces,
                    preview: SpriteFrame::render(coat, SpriteId::IdleNormal, false),
                    custom_colors: [COLORREF(0x00ff_ffff); 16],
                    res: create_resources().ok(),
                });
            });

            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(name_edit));
            SendMessageW(name_edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
        Ok(())
    }

    fn redraw(hwnd: HWND) {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }

    fn edit_text(edit: HWND) -> String {
        let mut buf = [0u16; 64];
        let len = unsafe { GetWindowTextW(edit, &mut buf) }.max(0) as usize;
        String::from_utf16_lossy(&buf[..len.min(buf.len())])
    }

    fn select_tile(tile: usize) {
        let mut resize = None;
        WINDOW.with(|cell| {
            let mut guard = cell.borrow_mut();
            let Some(s) = guard.as_mut() else {
                return;
            };
            let was_custom = s.is_custom();
            s.selected = tile;
            s.preview = SpriteFrame::render(s.coat(), SpriteId::IdleNormal, false);
            if was_custom != s.is_custom() {
                resize = Some((s.hwnd, s.hex_edit, was_custom, s.is_custom()));
            }
            redraw(s.hwnd);
        });
        if let Some((hwnd, hex_edit, was_custom, custom)) = resize {
            unsafe {
                let mut rc = RECT::default();
                let _ = GetWindowRect(hwnd, &mut rc);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    rc.left,
                    resized_top(rc.top, was_custom, custom),
                    WINDOW_WIDTH,
                    window_height(custom),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                let _ = ShowWindow(hex_edit, if custom { SW_SHOW } else { SW_HIDE });
                if custom {
                    let _ = SetFocus(Some(hex_edit));
                    SendMessageW(hex_edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                }
            }
        }
    }

    fn pick_color() {
        let Some((hwnd, hex_edit, color, mut custom_colors)) = WINDOW.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|s| (s.hwnd, s.hex_edit, s.custom_color, s.custom_colors))
        }) else {
            return;
        };
        let mut cc = CHOOSECOLORW {
            lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: hwnd,
            rgbResult: COLORREF(colorref(color)),
            lpCustColors: custom_colors.as_mut_ptr(),
            Flags: CC_FULLOPEN | CC_RGBINIT,
            ..Default::default()
        };
        if unsafe { ChooseColorW(&mut cc) }.as_bool() {
            let v = cc.rgbResult.0;
            let picked = Rgba::rgb(v as u8, (v >> 8) as u8, (v >> 16) as u8);
            WINDOW.with(|cell| {
                if let Some(s) = cell.borrow_mut().as_mut() {
                    s.custom_colors = custom_colors;
                }
            });
            // Updating the text fires EN_CHANGE, which applies the color.
            let wide = to_wide(&format_hex_color(picked));
            unsafe {
                let _ = SetWindowTextW(hex_edit, PCWSTR(wide.as_ptr()));
            }
        }
    }

    fn save_and_close() {
        let saved = WINDOW.with(|cell| {
            cell.borrow().as_ref().map(|s| {
                (
                    s.hwnd,
                    s.owner,
                    CustomizeResult {
                        name: sanitize_cat_name(&edit_text(s.name_edit)),
                        coat: s.coat(),
                    },
                )
            })
        });
        if let Some((hwnd, owner, result)) = saved {
            RESULT.with(|cell| *cell.borrow_mut() = Some(result));
            unsafe {
                let _ = PostMessageW(Some(owner), WM_CUSTOMIZE_SAVED, WPARAM(0), LPARAM(0));
                let _ = DestroyWindow(hwnd);
            }
        }
    }

    fn close_without_saving() {
        if let Some(hwnd) = WINDOW.with(|cell| cell.borrow().as_ref().map(|s| s.hwnd)) {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }

    fn act(hit: Hit) {
        match hit {
            Hit::Close | Hit::Cancel => close_without_saving(),
            Hit::Save => save_and_close(),
            Hit::Tile(i) => select_tile(i),
            Hit::PickColor => pick_color(),
            Hit::NameInput | Hit::HexInput => {
                let edit = WINDOW.with(|cell| {
                    cell.borrow().as_ref().map(|s| {
                        if hit == Hit::NameInput {
                            s.name_edit
                        } else {
                            s.hex_edit
                        }
                    })
                });
                if let Some(edit) = edit {
                    unsafe {
                        let _ = SetFocus(Some(edit));
                    }
                }
            }
        }
    }

    unsafe fn fill(
        rt: &ID2D1RenderTarget,
        b: &ID2D1SolidColorBrush,
        c: Rgba,
        r: [f32; 4],
        rad: f32,
    ) {
        unsafe {
            b.SetColor(&ui::color_f(c));
            rt.FillRoundedRectangle(&ui::rounded(r[0], r[1], r[2], r[3], rad), b);
        }
    }

    unsafe fn stroke(
        rt: &ID2D1RenderTarget,
        b: &ID2D1SolidColorBrush,
        c: Rgba,
        r: [f32; 4],
        rad: f32,
        width: f32,
    ) {
        let inset = width / 2.0;
        unsafe {
            b.SetColor(&ui::color_f(c));
            rt.DrawRoundedRectangle(
                &ui::rounded(
                    r[0] + inset,
                    r[1] + inset,
                    r[2] - inset,
                    r[3] - inset,
                    rad - inset,
                ),
                b,
                width,
                None,
            );
        }
    }

    unsafe fn text(
        rt: &ID2D1RenderTarget,
        fmt: &IDWriteTextFormat,
        b: &ID2D1SolidColorBrush,
        c: Rgba,
        s: &str,
        r: [f32; 4],
    ) {
        unsafe {
            b.SetColor(&ui::color_f(c));
            ui::draw_text(rt, fmt, b, s, r);
        }
    }

    /// Hue wheel for the "Outra cor" tile before a custom color is chosen.
    unsafe fn draw_hue_wheel(
        rt: &ID2D1RenderTarget,
        factory: &ID2D1Factory,
        b: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        radius: f32,
    ) {
        const SLICES: usize = 36;
        for i in 0..SLICES {
            let a0 = (i as f32 / SLICES as f32) * std::f32::consts::TAU;
            let a1 = ((i as f32 + 1.05) / SLICES as f32) * std::f32::consts::TAU;
            let hue = i as f32 / SLICES as f32;
            let color = hue_color(hue);
            unsafe {
                let Ok(geometry) = factory.CreatePathGeometry() else {
                    return;
                };
                let Ok(sink) = geometry.Open() else {
                    return;
                };
                sink.BeginFigure(ui::v2(cx, cy), D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(ui::v2(cx + radius * a0.cos(), cy + radius * a0.sin()));
                sink.AddLine(ui::v2(cx + radius * a1.cos(), cy + radius * a1.sin()));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                if sink.Close().is_ok() {
                    b.SetColor(&ui::color_f(color));
                    rt.FillGeometry(&geometry, b, None);
                }
            }
        }
    }

    /// HSV color with fixed saturation/value, matching the Figma angular gradient stops.
    fn hue_color(hue: f32) -> Rgba {
        let (s, v) = (0.65_f32, 0.95_f32);
        let sector = (hue * 6.0).floor();
        let f = hue * 6.0 - sector;
        let p = v * (1.0 - s);
        let q = v * (1.0 - f * s);
        let t = v * (1.0 - (1.0 - f) * s);
        let (r, g, b) = match sector as i32 % 6 {
            0 => (v, t, p),
            1 => (q, v, p),
            2 => (p, v, t),
            3 => (p, q, v),
            4 => (t, p, v),
            _ => (v, p, q),
        };
        let to_u8 = |c: f32| (c * 255.0).round() as u8;
        Rgba::rgb(to_u8(r), to_u8(g), to_u8(b))
    }

    unsafe fn render(hwnd: HWND, target: HDC) {
        let mut rc = RECT::default();
        let _ = unsafe { GetClientRect(hwnd, &mut rc) };
        let (w, h) = ((rc.right - rc.left).max(1), (rc.bottom - rc.top).max(1));
        let mem_dc = unsafe { CreateCompatibleDC(Some(target)) };
        let mem_bmp = unsafe { CreateCompatibleBitmap(target, w, h) };
        let old = unsafe { SelectObject(mem_dc, mem_bmp.into()) };

        WINDOW.with(|cell| {
            let guard = cell.borrow();
            let Some(s) = guard.as_ref() else {
                return;
            };
            let Some(res) = s.res.as_ref() else {
                return;
            };
            if unsafe { res.dc_rt.BindDC(mem_dc, &rc) }.is_err() {
                return;
            }
            let rt: &ID2D1RenderTarget = &res.dc_rt;
            unsafe {
                rt.BeginDraw();
                rt.Clear(Some(&ui::color_f(palette::SURFACE)));
            }
            let Ok(b) = (unsafe { rt.CreateSolidColorBrush(&ui::color_f(palette::WHITE), None) })
            else {
                let _ = unsafe { rt.EndDraw(None, None) };
                return;
            };
            let custom = s.is_custom();
            let name = edit_text(s.name_edit);
            let shown_name = {
                let clean = sanitize_cat_name(&name);
                if clean.is_empty() {
                    tokenkitty_core::config::DEFAULT_CAT_NAME.to_string()
                } else {
                    clean
                }
            };
            unsafe {
                // Title row + close.
                text(
                    rt,
                    &res.fmt_14_semi,
                    &b,
                    palette::TEXT_PRIMARY,
                    "Personalizar gatinho",
                    [17.0, 15.0, 300.0, 36.0],
                );
                let close_c = if s.hover == Some(Hit::Close) {
                    palette::TEXT_PRIMARY
                } else {
                    palette::TEXT_MUTED
                };
                text(
                    rt,
                    &res.fmt_13_close,
                    &b,
                    close_c,
                    "\u{2715}",
                    [CLOSE_BUTTON[0], 15.5, CLOSE_BUTTON[2], 34.0],
                );

                // Preview: dark desk, taskbar strip, cat at 2x, floating name tag.
                fill(
                    rt,
                    &b,
                    palette::SURFACE_SUNKEN,
                    [17.0, 50.0, 345.0, 200.0],
                    10.0,
                );
                fill(
                    rt,
                    &b,
                    Rgba::rgb(0x2a, 0x2b, 0x31),
                    [17.0, 180.0, 345.0, 200.0],
                    10.0,
                );
                b.SetColor(&ui::color_f(Rgba::rgb(0x2a, 0x2b, 0x31)));
                rt.FillRectangle(&ui::rect(17.0, 180.0, 345.0, 190.0), &b);
                ui::draw_pixel_art(rt, &b, s.preview.pixels(), SPRITE_SIZE, 117.0, 54.0, 2.0);
                if let Ok(layout) =
                    ui::text_layout(&res.dwrite, &res.fmt_11_med, &shown_name, 300.0)
                {
                    let (tw, _) = ui::layout_size(&layout);
                    let tag_w = tw + 16.0;
                    let tag_left = 253.0_f32.min(337.0 - tag_w).max(25.0);
                    fill(
                        rt,
                        &b,
                        palette::CHIP,
                        [tag_left, 80.0, tag_left + tag_w, 99.0],
                        6.0,
                    );
                    text(
                        rt,
                        &res.fmt_11_med,
                        &b,
                        palette::TEXT_BODY,
                        &shown_name,
                        [tag_left + 8.0, 81.5, tag_left + tag_w, 98.0],
                    );
                }

                // Nome.
                text(
                    rt,
                    &res.fmt_12_med,
                    &b,
                    palette::TEXT_MUTED,
                    "Nome",
                    [17.0, 214.0, 200.0, 231.0],
                );
                fill(rt, &b, palette::SURFACE_SUNKEN, NAME_BOX, 8.0);
                let name_border = if s.focus == Some(Hit::NameInput) {
                    palette::ACCENT
                } else {
                    palette::INPUT_BORDER
                };
                stroke(rt, &b, name_border, NAME_BOX, 8.0, 1.0);
                text(
                    rt,
                    &res.fmt_11_reg_right,
                    &b,
                    palette::TEXT_MUTED,
                    &format!("{}/{}", name.chars().count(), MAX_CAT_NAME_CHARS),
                    [280.0, 247.0, 335.0, 264.0],
                );

                // Cor: 4x2 tiles.
                text(
                    rt,
                    &res.fmt_12_med,
                    &b,
                    palette::TEXT_MUTED,
                    "Cor",
                    [17.0, 287.0, 200.0, 304.0],
                );
                for (i, label) in TILE_LABELS.iter().enumerate() {
                    let r = tile_rect(i);
                    let selected = i == s.selected;
                    let bg = if selected {
                        palette::TILE_SELECTED
                    } else if s.hover == Some(Hit::Tile(i)) {
                        Rgba::rgb(0x31, 0x33, 0x3a)
                    } else {
                        palette::TILE
                    };
                    fill(rt, &b, bg, r, 10.0);
                    if selected {
                        stroke(rt, &b, palette::ACCENT, r, 10.0, 2.0);
                    }
                    let face_x = r[0] + 24.0;
                    let face_y = r[1] + 10.0;
                    if i == super::CUSTOM_TILE && !custom {
                        draw_hue_wheel(rt, &res.d2d, &b, face_x + 14.0, face_y + 14.0, 14.0);
                    } else {
                        ui::draw_pixel_art(rt, &b, &s.faces[i], FACE_SIZE, face_x, face_y, 1.0);
                    }
                    let label_c = if selected {
                        palette::TEXT_PRIMARY
                    } else {
                        palette::TEXT_CHIP
                    };
                    text(
                        rt,
                        &res.fmt_11_med_center,
                        &b,
                        label_c,
                        label,
                        [r[0], r[1] + 43.0, r[2], r[1] + 60.0],
                    );
                }

                // Outra cor: swatch, hex field, system picker.
                if custom {
                    fill(rt, &b, s.custom_color, SWATCH, 8.0);
                    stroke(rt, &b, palette::INPUT_BORDER, SWATCH, 8.0, 1.0);
                    fill(rt, &b, palette::SURFACE_SUNKEN, HEX_BOX, 8.0);
                    let hex_border = if !s.hex_valid {
                        palette::DANGER
                    } else if s.focus == Some(Hit::HexInput) {
                        palette::ACCENT
                    } else {
                        palette::INPUT_BORDER
                    };
                    stroke(rt, &b, hex_border, HEX_BOX, 8.0, 1.0);
                    let pick_bg = if s.hover == Some(Hit::PickColor) {
                        palette::CHIP_HOVER
                    } else {
                        palette::CHIP
                    };
                    fill(rt, &b, pick_bg, PICK_BUTTON, 8.0);
                    text(
                        rt,
                        &res.fmt_12_med_center,
                        &b,
                        palette::TEXT_BODY,
                        "Escolher no seletor…",
                        [PICK_BUTTON[0], 476.5, PICK_BUTTON[2], 495.0],
                    );
                }

                // Footer buttons.
                let cancel = cancel_rect(custom);
                let save = save_rect(custom);
                let cancel_bg = if s.hover == Some(Hit::Cancel) {
                    palette::CHIP_HOVER
                } else {
                    palette::CHIP
                };
                fill(rt, &b, cancel_bg, cancel, 8.0);
                text(
                    rt,
                    &res.fmt_12_med_center,
                    &b,
                    palette::TEXT_BODY,
                    "Cancelar",
                    [cancel[0], cancel[1] + 7.5, cancel[2], cancel[3]],
                );
                let save_bg = if s.hover == Some(Hit::Save) {
                    Rgba::rgb(0x63, 0x9c, 0xff)
                } else {
                    palette::ACCENT
                };
                fill(rt, &b, save_bg, save, 8.0);
                text(
                    rt,
                    &res.fmt_12_semi_center,
                    &b,
                    palette::WHITE,
                    "Salvar",
                    [save[0], save[1] + 7.5, save[2], save[3]],
                );
                let _ = rt.EndDraw(None, None);
            }
        });

        unsafe {
            let _ = BitBlt(target, 0, 0, w, h, Some(mem_dc), 0, 0, SRCCOPY);
            SelectObject(mem_dc, old);
            let _ = DeleteObject(mem_bmp.into());
            let _ = DeleteDC(mem_dc);
        }
    }

    fn client_point(lparam: LPARAM) -> (f32, f32) {
        (
            (lparam.0 & 0xFFFF) as i16 as f32,
            ((lparam.0 >> 16) & 0xFFFF) as i16 as f32,
        )
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
                unsafe { render(hwnd, hdc) };
                let _ = unsafe { EndPaint(hwnd, &ps) };
                LRESULT(0)
            }
            WM_NCHITTEST => {
                let mut pt = windows::Win32::Foundation::POINT {
                    x: (lparam.0 & 0xFFFF) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                };
                unsafe {
                    let _ = ScreenToClient(hwnd, &mut pt);
                }
                let (x, y) = (pt.x as f32, pt.y as f32);
                // Title bar drags the window, except over the close button.
                if y < TITLE_BAR_H && hit_test(x, y, false) != Some(Hit::Close) {
                    LRESULT(HTCAPTION as isize)
                } else {
                    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
                }
            }
            WM_MOUSEMOVE => {
                let (x, y) = client_point(lparam);
                let mut track = false;
                WINDOW.with(|cell| {
                    if let Some(s) = cell.borrow_mut().as_mut() {
                        let hover = hit_test(x, y, s.is_custom());
                        if hover != s.hover {
                            s.hover = hover;
                            redraw(hwnd);
                        }
                        if !s.tracking_leave {
                            s.tracking_leave = true;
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
                WINDOW.with(|cell| {
                    if let Some(s) = cell.borrow_mut().as_mut() {
                        s.tracking_leave = false;
                        if s.hover.take().is_some() {
                            redraw(hwnd);
                        }
                    }
                });
                LRESULT(0)
            }
            WM_SETCURSOR if wparam.0 == hwnd.0 as usize => {
                let on_button = WINDOW.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .and_then(|s| s.hover)
                        .is_some_and(Hit::is_button)
                });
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
                let (x, y) = client_point(lparam);
                let hit = WINDOW.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .and_then(|s| hit_test(x, y, s.is_custom()))
                });
                if let Some(hit) = hit {
                    act(hit);
                }
                LRESULT(0)
            }
            WM_CTLCOLOREDIT => {
                let hdc = HDC(wparam.0 as *mut c_void);
                let brush = WINDOW.with(|cell| cell.borrow().as_ref().map(|s| s.input_brush));
                unsafe {
                    SetTextColor(hdc, COLORREF(colorref(palette::TEXT_PRIMARY)));
                    SetBkColor(hdc, COLORREF(colorref(palette::SURFACE_SUNKEN)));
                }
                LRESULT(brush.map_or(0, |b| b.0 as isize))
            }
            WM_COMMAND => {
                let id = wparam.0 & 0xFFFF;
                let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
                if lparam.0 == 0 || id == IDOK.0 as usize || id == IDCANCEL.0 as usize {
                    // IsDialogMessage turns Enter into IDOK and Esc into IDCANCEL.
                    if id == IDOK.0 as usize {
                        save_and_close();
                    } else if id == IDCANCEL.0 as usize {
                        close_without_saving();
                    }
                    return LRESULT(0);
                }
                let field = if id == ID_NAME {
                    Hit::NameInput
                } else {
                    Hit::HexInput
                };
                WINDOW.with(|cell| {
                    let mut guard = cell.borrow_mut();
                    let Some(s) = guard.as_mut() else {
                        return;
                    };
                    match code {
                        EN_SETFOCUS => s.focus = Some(field),
                        EN_KILLFOCUS if s.focus == Some(field) => s.focus = None,
                        EN_CHANGE if field == Hit::HexInput => {
                            match parse_hex_color(&edit_text(s.hex_edit)) {
                                Some(color) => {
                                    s.hex_valid = true;
                                    s.custom_color = color;
                                    s.refresh_custom_art();
                                }
                                None => s.hex_valid = false,
                            }
                        }
                        _ => {}
                    }
                    redraw(hwnd);
                });
                LRESULT(0)
            }
            WM_DESTROY => {
                if let Some(s) = WINDOW.with(|cell| cell.borrow_mut().take()) {
                    unsafe {
                        let _ = DeleteObject(s.font.into());
                        let _ = DeleteObject(s.input_brush.into());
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

    #[test]
    fn layout_matches_figma_heights_and_footer() {
        assert_eq!(window_height(false), 525);
        assert_eq!(window_height(true), 569);
        // Footer sits 16px under the grid (preset) or the hex row (custom), 17px above the bottom.
        assert_eq!(footer_top(false) + 32.0 + 17.0, HEIGHT_PRESET as f32);
        assert_eq!(footer_top(true) + 32.0 + 17.0, HEIGHT_CUSTOM as f32);
        assert_eq!(tile_rect(0), [17.0, 312.0, 93.0, 382.0]);
        assert_eq!(tile_rect(7), [269.0, 390.0, 345.0, 460.0]);
    }

    #[test]
    fn hit_test_finds_tiles_inputs_and_buttons() {
        assert_eq!(hit_test(337.0, 26.0, false), Some(Hit::Close));
        assert_eq!(hit_test(30.0, 330.0, false), Some(Hit::Tile(0)));
        assert_eq!(hit_test(300.0, 420.0, false), Some(Hit::Tile(7)));
        assert_eq!(hit_test(97.0, 330.0, false), None, "8px gap between tiles");
        assert_eq!(hit_test(100.0, 250.0, false), Some(Hit::NameInput));
        assert_eq!(hit_test(200.0, 490.0, false), Some(Hit::Cancel));
        assert_eq!(hit_test(300.0, 490.0, false), Some(Hit::Save));
        // The hex row only exists with "Outra cor" selected.
        assert_eq!(hit_test(100.0, 480.0, false), None);
        assert_eq!(hit_test(100.0, 480.0, true), Some(Hit::HexInput));
        assert_eq!(hit_test(250.0, 480.0, true), Some(Hit::PickColor));
        assert_eq!(hit_test(300.0, 535.0, true), Some(Hit::Save));
        assert!(Hit::Save.is_button());
        assert!(!Hit::NameInput.is_button());
    }

    #[test]
    fn tiles_map_to_coats_and_back() {
        let lilac = DEFAULT_CUSTOM_COLOR;
        for (i, breed) in CatBreed::ALL.iter().enumerate() {
            assert_eq!(coat_for_tile(i, lilac), CatCoat::Breed(*breed));
            assert_eq!(tile_for_coat(CatCoat::Breed(*breed)), i);
            assert!(!TILE_LABELS[i].is_empty());
        }
        assert_eq!(coat_for_tile(CUSTOM_TILE, lilac), CatCoat::Custom(lilac));
        assert_eq!(tile_for_coat(CatCoat::Custom(lilac)), CUSTOM_TILE);
        // Figma tile order: Laranja, Cinza, ... matches `CatBreed::ALL`.
        assert_eq!(CatBreed::ALL[1], CatBreed::GrayTabby);
    }

    #[test]
    fn switching_to_custom_grows_upward_keeping_bottom_edge() {
        let top = 400;
        let grown = resized_top(top, false, true);
        assert_eq!(grown + HEIGHT_CUSTOM, top + HEIGHT_PRESET);
        assert_eq!(resized_top(grown, true, false), top);
        assert_eq!(resized_top(top, true, true), top);
    }
}
