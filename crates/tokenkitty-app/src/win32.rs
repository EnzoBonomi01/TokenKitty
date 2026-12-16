use std::collections::VecDeque;
use tokenkitty_core::sprite::scruff_anchor;

/// Pure rectangle helper used to detect borderless-windowed fullscreen apps on Windows 11.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ScreenRect {
    pub const fn covers(self, monitor: Self) -> bool {
        self.left <= monitor.left
            && self.top <= monitor.top
            && self.right >= monitor.right
            && self.bottom >= monitor.bottom
    }
}

/// Pure fullscreen visibility policy shared between startup and foreground reconciliation.
pub const fn should_hide_for_fullscreen(
    demo_mode: bool,
    hide_on_fullscreen: bool,
    foreground_is_fullscreen: bool,
) -> bool {
    !demo_mode && hide_on_fullscreen && foreground_is_fullscreen
}

/// Pure popup display gate: never show the topmost popup while the pet is hidden for fullscreen.
pub const fn can_show_popup(hidden_for_fullscreen: bool) -> bool {
    !hidden_for_fullscreen
}

/// Computes the cat window's `(x, y)` so the cursor holds the cat directly by its scruff (cangote),
/// mirroring the anchor when the sprite faces left.
pub const fn scruff_anchored_origin(
    cursor_x: i32,
    cursor_y: i32,
    flip_horizontal: bool,
) -> (i32, i32) {
    let (ax, ay) = scruff_anchor(flip_horizontal);
    (cursor_x - ax, cursor_y - ay)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingPointerPress {
    pub down_pt: (i32, i32),
    pub down_time: u32,
    pub up_pt: Option<(i32, i32)>,
}

/// Tracks pending press/release pairs from the low-level mouse input stream so delayed
/// `WM_LBUTTONDOWN` handlers match their exact press/release even when another click arrives first.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LlPointerStream {
    pub button_down: bool,
    pending: VecDeque<PendingPointerPress>,
}

impl LlPointerStream {
    const MAX_PENDING: usize = 16;

    pub fn on_down(&mut self, pt: (i32, i32), time_ms: u32) {
        self.button_down = true;
        if self.pending.len() >= Self::MAX_PENDING {
            self.pending.pop_front();
        }
        self.pending.push_back(PendingPointerPress {
            down_pt: pt,
            down_time: time_ms,
            up_pt: None,
        });
    }

    pub fn on_move(&mut self) -> bool {
        self.button_down
    }

    pub fn on_up(&mut self, pt: (i32, i32)) -> bool {
        if self.button_down {
            self.button_down = false;
            if let Some(last) = self.pending.back_mut() {
                last.up_pt = Some(pt);
            }
            true
        } else {
            false
        }
    }

    /// Matches and removes the pending stream entry corresponding to a `WM_LBUTTONDOWN` message
    /// using its screen position and `GetMessageTime()` timestamp.
    pub fn claim_press(
        &mut self,
        fallback_down_pt: (i32, i32),
        msg_time_ms: u32,
    ) -> ((i32, i32), Option<(i32, i32)>) {
        let match_idx = self.pending.iter().position(|entry| {
            let close_pt = (entry.down_pt.0 - fallback_down_pt.0).abs() <= 4
                && (entry.down_pt.1 - fallback_down_pt.1).abs() <= 4;
            let dt = msg_time_ms.wrapping_sub(entry.down_time);
            let dt_rev = entry.down_time.wrapping_sub(msg_time_ms);
            let close_time = dt <= 250 || dt_rev <= 250;
            close_pt && close_time
        });

        if let Some(idx) = match_idx {
            for _ in 0..idx {
                self.pending.pop_front();
            }
            if let Some(entry) = self.pending.pop_front() {
                return (entry.down_pt, entry.up_pt);
            }
        }
        (fallback_down_pt, None)
    }
}

#[cfg(windows)]
mod imp {
    use super::{
        LlPointerStream, ScreenRect, can_show_popup, scruff_anchored_origin,
        should_hide_for_fullscreen,
    };
    use crate::agy::{Action, Issue};
    use crate::collectors::{
        antigravity_snapshot_path, app_data_dir, collect_local, import_antigravity_file,
        now_unix_secs,
    };
    use crate::customize::{
        self, WM_CUSTOMIZE_SAVED, close_customize, customize_pre_translate, is_customize_open,
        open_customize, take_customize_result,
    };
    use crate::monitor::{Monitor, Page, initial_settings, save_selection};
    use crate::popup::{
        POPUP_WIDTH, PopupCat, WM_POPUP_EDIT_CAT, hide_popup, init_popup_window,
        is_mouse_inside_popup, is_popup_visible, popup_height_current, show_popup_at,
        update_popup_cat, update_popup_snapshot,
    };
    use crate::provider_window as setup;
    use crate::tray::{
        CMD_IMPORT_ANTIGRAVITY, CMD_QUIT, CMD_REFRESH_NOW, CMD_TOGGLE_AUTOSTART,
        CMD_TOGGLE_FULLSCREEN, CMD_TOGGLE_POPUP, TrayController, WM_TRAY_ICON,
        pick_antigravity_json_file, set_windows_autostart, show_context_menu,
    };
    use crate::welcome::{
        WELCOME_NAME_IT, WM_WELCOME_DONE, close_welcome, head_screen_x, hide_welcome,
        is_welcome_visible, show_welcome,
    };
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::path::PathBuf;
    use tokenkitty_core::behavior::{CatActor, CatState, RectI, TaskbarRail, compute_popup_origin};
    use tokenkitty_core::breed::{CatBreed, CatCoat, Rgba};
    use tokenkitty_core::config::{AntigravityMode, AppConfig};
    use tokenkitty_core::sprite::{SPRITE_SIZE, SpriteFrame, SpriteId};
    use tokenkitty_core::usage::{Provider, UsageSnapshot};
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        ClientToScreen, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GetDC, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
        MonitorFromPoint, MonitorFromWindow, ReleaseDC, ScreenToClient, SelectObject,
    };
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_LBUTTON, VK_RBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        EVENT_SYSTEM_FOREGROUND, FindWindowW, GetCursorPos, GetForegroundWindow, GetMessageTime,
        GetMessageW, GetSystemMetrics, GetWindowRect, HHOOK, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST,
        IDC_ARROW, IsDialogMessageW, IsWindowVisible, KillTimer, LoadCursorW, MA_NOACTIVATE,
        MB_ICONWARNING, MB_OK, MSG, MSLLHOOKSTRUCT, MessageBoxW, PostMessageW, PostQuitMessage,
        RegisterClassW, SM_SWAPBUTTON, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetTimer, SetWindowPos, SetWindowsHookExW,
        ShowWindow, TranslateMessage, ULW_ALPHA, UnhookWindowsHookEx, UpdateLayeredWindow,
        WH_MOUSE_LL, WINEVENT_OUTOFCONTEXT, WM_APP, WM_COMMAND, WM_DESTROY, WM_DISPLAYCHANGE,
        WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCHITTEST, WM_RBUTTONDOWN,
        WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };
    use windows::core::{PCWSTR, w};

    const WM_MOUSELEAVE: u32 = 0x02A3;
    const TIMER_TICK_ID: usize = 1;
    const TIMER_EXIT_ID: usize = 2;
    const TICK_INTERVAL_MS: u32 = 60;
    const DRAG_TICK_INTERVAL_MS: u32 = 16;
    const FULLSCREEN_RECONCILE_TICKS: u8 = 8;
    // WM_APP + 6..=8 belong to the popup, customize and welcome windows.
    const WM_IMPORTED: u32 = WM_APP + 9;
    const TIMER_REFRESH_ID: usize = 3;
    const WM_FOREGROUND_CHANGED: u32 = WM_APP + 3;
    const WM_DRAG_POINTER_MOVE: u32 = WM_APP + 4;
    const WM_DRAG_POINTER_UP: u32 = WM_APP + 5;

    pub struct LaunchOptions {
        pub demo: bool,
        pub breed_override: Option<CatBreed>,
        pub color_override: Option<Rgba>,
        pub name_override: Option<String>,
        pub show_popup_on_start: bool,
        pub show_welcome: bool,
        pub open_customize: bool,
        pub cat_x_override: Option<i32>,
        pub exit_after_ms: Option<u32>,
    }

    struct AppState {
        hwnd: HWND,
        config_path: PathBuf,
        config: AppConfig,
        rail: TaskbarRail,
        work_area: RectI,
        actor: CatActor,
        snapshot: UsageSnapshot,
        /// Snapshot filtered for popup display, tray tooltip and cat tiredness.
        display_snapshot: UsageSnapshot,
        current_frame: SpriteFrame,
        /// Pixels that count as "on the cat". A sitting cat keeps its standing silhouette too,
        /// so the pointer that made it sit stays on it.
        hit_frame: SpriteFrame,
        last_sprite_id: SpriteId,
        last_flip: bool,
        last_coat: CatCoat,
        /// First-run balloon still pending (until "Entendi", ✕ or "Me dar um nome").
        welcome_active: bool,
        /// First-run provider setup that was skipped because the app started behind fullscreen.
        setup_pending: bool,
        /// First run: looking for installed providers before deciding between setup and popup.
        first_detect: bool,
        /// A "connected" popup that arrived while the editor was open; shown once it closes.
        /// Dropped by fullscreen and by reopening setup, like `popup_pinned`.
        popup_deferred: bool,
        mouse_over_cat: bool,
        hover_grace_ticks: u8,
        popup_pinned: bool,
        pointer_down: bool,
        dragging: bool,
        drag_start_screen: POINT,
        fullscreen_check_countdown: u8,
        hidden_for_fullscreen: bool,
        demo_mode: bool,
        tray: Option<TrayController>,
        monitor: Monitor,
        setup: Option<HWND>,
        last_setup_page: Page,
        last_setup_progress: Option<String>,
        win_event_hook: Option<HWINEVENTHOOK>,
        mouse_hook: Option<HHOOK>,
        ll_stream: LlPointerStream,
    }

    thread_local! {
        static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
    }

    /// Enables Per-Monitor V2 DPI awareness so 1x 64x64 pixel art never gets blurred by OS scaling.
    pub fn enable_per_monitor_dpi() {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
    }

    /// Queries the primary Windows taskbar (`Shell_TrayWnd`) bounds and monitor work area.
    pub fn query_primary_taskbar_and_work_area() -> (TaskbarRail, RectI) {
        unsafe {
            let mut work_area = RectI {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1032,
            };
            let mut rail = TaskbarRail {
                left: 0,
                right: 1920,
                taskbar_top: 1032,
            };

            let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                work_area = RectI {
                    left: info.rcWork.left,
                    top: info.rcWork.top,
                    right: info.rcWork.right,
                    bottom: info.rcWork.bottom,
                };
                rail = TaskbarRail {
                    left: info.rcWork.left,
                    right: info.rcWork.right,
                    taskbar_top: info.rcWork.bottom,
                };
            }

            if let Ok(tray) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
                let mut rect = RECT::default();
                if GetWindowRect(tray, &mut rect).is_ok() && rect.right > rect.left {
                    // Bottom taskbar (standard Windows 11 layout): cat walks right along `rect.top`.
                    if rect.top > work_area.top + 100 {
                        rail = TaskbarRail {
                            left: rect.left,
                            right: rect.right,
                            taskbar_top: rect.top,
                        };
                    }
                }
            }

            (rail, work_area)
        }
    }

    /// Returns `true` when the active foreground window covers the entire monitor (including borderless fullscreen).
    pub fn is_foreground_fullscreen(ignore_hwnd: HWND) -> bool {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() || fg == ignore_hwnd {
                return false;
            }
            if let Ok(tray) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null())
                && fg == tray
            {
                return false;
            }
            if let Ok(progman) = FindWindowW(w!("Progman"), PCWSTR::null())
                && fg == progman
            {
                return false;
            }
            if let Ok(worker) = FindWindowW(w!("WorkerW"), PCWSTR::null())
                && fg == worker
            {
                return false;
            }

            let mut win_rect = RECT::default();
            if GetWindowRect(fg, &mut win_rect).is_err() {
                return false;
            }
            let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return false;
            }
            let w = ScreenRect {
                left: win_rect.left,
                top: win_rect.top,
                right: win_rect.right,
                bottom: win_rect.bottom,
            };
            let m = ScreenRect {
                left: info.rcMonitor.left,
                top: info.rcMonitor.top,
                right: info.rcMonitor.right,
                bottom: info.rcMonitor.bottom,
            };
            w.covers(m)
        }
    }

    /// Re-asserts topmost Z-order above Windows 11 `Shell_TrayWnd` without stealing focus.
    pub fn ensure_topmost_no_activate(hwnd: HWND) {
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    /// Blits a premultiplied BGRA 64x64 sprite frame to the layered window via `UpdateLayeredWindow`.
    pub fn present_layered_frame(
        hwnd: HWND,
        x: i32,
        y: i32,
        frame: &SpriteFrame,
    ) -> windows::core::Result<()> {
        let bgra = frame.to_premultiplied_bgra();
        unsafe {
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(Some(screen_dc));

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: SPRITE_SIZE as i32,
                    // Negative height selects top-down DIB ordering matching `SpriteFrame`.
                    biHeight: -(SPRITE_SIZE as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits: *mut c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            if !bits.is_null() {
                std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len());
            }

            let old = SelectObject(mem_dc, hbmp.into());
            let pt_dst = POINT { x, y };
            let size = SIZE {
                cx: SPRITE_SIZE as i32,
                cy: SPRITE_SIZE as i32,
            };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };

            let result = UpdateLayeredWindow(
                hwnd,
                Some(screen_dc),
                Some(&pt_dst),
                Some(&size),
                Some(mem_dc),
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );

            SelectObject(mem_dc, old);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            result
        }
    }

    pub fn run_app(opts: LaunchOptions) -> windows::core::Result<()> {
        enable_per_monitor_dpi();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }

        let config_path = app_data_dir().join("config.json");
        let mut config = AppConfig::load_from(&config_path);
        let first_setup = !opts.demo && config.providers.is_none();
        if first_setup {
            let legacy_install = config_path.is_file() || antigravity_snapshot_path().is_file();
            config.providers = Some(initial_settings(legacy_install));
        }
        if let Some(b) = opts.breed_override {
            config.set_coat(CatCoat::Breed(b));
        }
        if let Some(color) = opts.color_override {
            config.set_coat(CatCoat::Custom(color));
        }
        if let Some(name) = &opts.name_override {
            config.cat_name = tokenkitty_core::config::sanitize_cat_name(name);
        }
        let welcome_active = opts.show_welcome || (!opts.demo && !config.onboarding_done);

        let (rail, work_area) = query_primary_taskbar_and_work_area();
        let default_x = rail.left + ((rail.right - rail.left) / 2).max(120);
        let start_x = opts.cat_x_override.or(config.last_x).unwrap_or(default_x);

        let mut actor = CatActor::on_rail(rail, start_x);
        let snapshot = if opts.demo {
            UsageSnapshot::demo_figma(now_unix_secs())
        } else {
            UsageSnapshot::loading(config.providers.unwrap_or_default())
        };
        let display_snapshot = if opts.demo {
            snapshot.clone()
        } else {
            snapshot.for_display(config.providers.unwrap_or_default())
        };
        if opts.show_popup_on_start {
            actor.state = CatState::Idle;
        }

        let initial_sprite_id = actor.current_sprite(display_snapshot.tiredness());
        let initial_flip = actor.flip_horizontal();
        let initial_frame = SpriteFrame::render(config.coat(), initial_sprite_id, initial_flip);
        let initial_hit_frame = hit_area(
            &initial_frame,
            config.coat(),
            initial_sprite_id,
            initial_flip,
        );

        unsafe {
            let hinstance = GetModuleHandleW(None)?;
            let class_name = w!("TokenKittyPetWindow");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(pet_wnd_proc),
                hInstance: hinstance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: class_name,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class_name,
                if opts.demo {
                    w!("TokenKitty Demo")
                } else {
                    w!("TokenKitty")
                },
                WS_POPUP,
                actor.x,
                actor.y,
                SPRITE_SIZE as i32,
                SPRITE_SIZE as i32,
                None,
                None,
                Some(hinstance.into()),
                None,
            )?;

            let _ = init_popup_window(
                display_snapshot.clone(),
                hwnd,
                popup_cat(&config),
                !opts.demo,
            );
            let manager = if opts.demo {
                None
            } else {
                Some(setup::create(hwnd)?)
            };
            let tray = TrayController::new(
                hwnd,
                config.coat(),
                &tray_tooltip(&config, &display_snapshot),
            );

            let mut monitor = Monitor::default();
            if !opts.demo {
                monitor.refresh(config.providers.unwrap_or_default());
                SetTimer(Some(hwnd), TIMER_REFRESH_ID, 180_000, None);
            }

            let hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(foreground_event_hook),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            let win_event_hook = if hook.0.is_null() { None } else { Some(hook) };

            // Install the low-level mouse hook at startup so press, move, and release are always
            // captured in the exact same input stream (even if WM_LBUTTONDOWN runs after release).
            let mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(drag_mouse_hook), None, 0).ok();

            let hide_at_start = should_hide_for_fullscreen(
                opts.demo,
                config.hide_on_fullscreen,
                is_foreground_fullscreen(hwnd),
            );

            present_layered_frame(hwnd, actor.x, actor.y, &initial_frame)?;

            APP.with(|cell| {
                *cell.borrow_mut() = Some(AppState {
                    hwnd,
                    config_path,
                    last_coat: config.coat(),
                    welcome_active,
                    setup_pending: false,
                    first_detect: first_setup,
                    popup_deferred: false,
                    config,
                    rail,
                    work_area,
                    actor,
                    snapshot,
                    display_snapshot,
                    current_frame: initial_frame,
                    hit_frame: initial_hit_frame,
                    last_sprite_id: initial_sprite_id,
                    last_flip: initial_flip,
                    mouse_over_cat: false,
                    hover_grace_ticks: 0,
                    popup_pinned: opts.show_popup_on_start && !hide_at_start,
                    pointer_down: false,
                    dragging: false,
                    drag_start_screen: POINT::default(),
                    fullscreen_check_countdown: FULLSCREEN_RECONCILE_TICKS,
                    hidden_for_fullscreen: hide_at_start,
                    demo_mode: opts.demo,
                    tray: Some(tray),
                    monitor,
                    setup: manager,
                    last_setup_page: Page::List,
                    last_setup_progress: None,
                    win_event_hook,
                    mouse_hook,
                    ll_stream: LlPointerStream::default(),
                });
            });

            if !hide_at_start {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                ensure_topmost_no_activate(hwnd);
                // On first run, setup or the popup opens once detection finishes (`poll_jobs`).
                if !first_setup && opts.show_popup_on_start {
                    show_popup_for_current_cat();
                }
                if opts.open_customize && !first_setup {
                    open_customize_for_current_cat();
                }
            }

            SetTimer(Some(hwnd), TIMER_TICK_ID, TICK_INTERVAL_MS, None);
            if let Some(ms) = opts.exit_after_ms {
                SetTimer(Some(hwnd), TIMER_EXIT_ID, ms, None);
            }

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if let Some(window) = manager
                    && IsDialogMessageW(window, &msg).as_bool()
                {
                    continue;
                }
                if customize_pre_translate(&msg) {
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            APP.with(|cell| {
                if let Some(mut state) = cell.borrow_mut().take() {
                    if let Some(mh) = state.mouse_hook.take() {
                        let _ = UnhookWindowsHookEx(mh);
                    }
                    if let Some(h) = state.win_event_hook.take() {
                        let _ = UnhookWinEvent(h);
                    }
                    drop(state.tray.take());
                    state.monitor.shutdown();
                }
            });
            crate::popup::shutdown();
            CoUninitialize();
        }
        Ok(())
    }

    fn show_popup_for_current_cat() {
        // The topmost popup would cover the editor; once it closes, the tick shows the popup
        // again on hover, pin or a deferred "connected" result.
        if is_customize_open() {
            return;
        }
        let origin = APP.with(|cell| {
            cell.borrow().as_ref().and_then(|s| {
                if !can_show_popup(s.hidden_for_fullscreen) {
                    return None;
                }
                Some(compute_popup_origin(
                    s.actor.x,
                    s.actor.y,
                    POPUP_WIDTH,
                    popup_height_current(),
                    s.work_area,
                ))
            })
        });
        if let Some((px, py)) = origin {
            show_popup_at(px, py);
        }
    }

    fn show_menu(hwnd: HWND) {
        let options = APP.with(|cell| {
            cell.borrow().as_ref().map(|s| {
                (
                    s.config.hide_on_fullscreen,
                    s.config.auto_start,
                    s.demo_mode,
                )
            })
        });
        if let Some((hide, start, demo)) = options {
            show_context_menu(hwnd, hide, start, is_popup_visible(), demo);
        }
    }

    fn refresh() {
        let redraw = APP.with(|cell| {
            let mut guard = cell.borrow_mut();
            let Some(s) = guard.as_mut() else {
                return false;
            };
            if s.demo_mode {
                return false;
            }
            s.monitor.refresh(s.config.providers.unwrap_or_default());
            s.setup
                .is_some_and(|w| unsafe { IsWindowVisible(w) }.as_bool())
        });
        if redraw {
            render_setup(false);
        }
    }

    fn render_setup(force_focus: bool) {
        let data = APP.with(|cell| {
            let mut guard = cell.borrow_mut();
            let s = guard.as_mut()?;
            let hwnd = s.setup?;
            let reset_focus = force_focus || s.monitor.page != s.last_setup_page;
            s.last_setup_page = s.monitor.page.clone();
            s.last_setup_progress = s.monitor.progress();
            let refreshing = Provider::ALL.map(|p| s.monitor.is_refreshing(p));
            Some((
                hwnd,
                s.config.providers.unwrap_or_default(),
                s.snapshot.clone(),
                s.monitor.page.clone(),
                refreshing,
                s.last_setup_progress.clone(),
                reset_focus,
            ))
        });
        if let Some((hwnd, settings, snapshot, page, refreshing, progress, reset_focus)) = data {
            setup::render(
                hwnd,
                settings,
                &snapshot,
                &page,
                refreshing,
                progress.as_deref(),
                reset_focus,
            );
        }
    }

    fn open_setup() {
        let window = APP.with(|cell| {
            let mut guard = cell.borrow_mut();
            let s = guard.as_mut()?;
            s.popup_pinned = false;
            s.popup_deferred = false;
            s.setup_pending = false;
            s.setup
        });
        if let Some(window) = window {
            hide_popup();
            hide_welcome();
            unsafe {
                let _ = ShowWindow(window, SW_SHOW);
                let _ = SetForegroundWindow(window);
            }
            render_setup(true);
        }
    }

    fn setup_action(cmd: u32) {
        let close = APP.with(|cell| {
            let mut guard = cell.borrow_mut();
            let s = guard.as_mut()?;
            let window = s.setup?;
            if !unsafe { IsWindowVisible(window) }.as_bool() {
                return None;
            }
            match (cmd, &s.monitor.page) {
                (setup::CLOSE, _) => {
                    s.monitor.cancel();
                    save_config_if_not_demo(s);
                    return Some(window);
                }
                (setup::BACK, _) => s.monitor.cancel(),
                (setup::CONTINUE, Page::Prompt(p, issue, failed)) => {
                    let action = match issue {
                        Issue::Install => Action::Install,
                        Issue::Login | Issue::OtherAccount => Action::Login,
                        Issue::Retry(_) => *failed,
                    };
                    s.monitor.connect(*p, action);
                }
                (_, Page::List) => {
                    let base = if cmd >= setup::STOP {
                        setup::STOP
                    } else {
                        setup::CONNECT
                    };
                    let p = *Provider::ALL.get((cmd - base) as usize)?;
                    if base == setup::STOP && s.config.providers.unwrap_or_default().enabled(p) {
                        s.monitor
                            .disconnect(p, &mut s.config, &s.config_path, &mut s.snapshot);
                    } else {
                        s.monitor.connect(p, Action::Read);
                    }
                }
                _ => {}
            }
            None
        });
        if let Some(window) = close {
            unsafe {
                let _ = ShowWindow(window, SW_HIDE);
            }
        } else {
            publish(false);
        }
    }

    fn poll_jobs() {
        let (result, progressed, first_run) = APP
            .with(|cell| {
                let mut guard = cell.borrow_mut();
                let s = guard.as_mut()?;
                let result = s
                    .monitor
                    .poll(&mut s.config, &s.config_path, &mut s.snapshot);
                let progressed = s.monitor.progress() != s.last_setup_progress
                    && s.setup
                        .is_some_and(|w| unsafe { IsWindowVisible(w) }.as_bool());
                // First run: ask only for what detection did not find; else show what it found.
                let mut first_run = None;
                if s.first_detect && !s.monitor.detecting() {
                    s.first_detect = false;
                    let settings = s.config.providers.unwrap_or_default();
                    let missing = Provider::ALL.into_iter().any(|p| !settings.enabled(p));
                    if s.hidden_for_fullscreen {
                        s.setup_pending = missing;
                    } else {
                        first_run = Some(missing);
                    }
                }
                Some((result, progressed, first_run))
            })
            .unwrap_or_default();
        if let Some(connected) = result {
            publish(connected);
        } else if progressed {
            render_setup(false);
        }
        match first_run {
            Some(true) => open_setup(),
            Some(false) => publish(true),
            None => {}
        }
    }

    fn publish(connected: bool) {
        let data = APP.with(|cell| {
            let mut guard = cell.borrow_mut();
            let s = guard.as_mut()?;
            s.display_snapshot = s.compute_display_snapshot();
            let tooltip = tray_tooltip(&s.config, &s.display_snapshot);
            let coat = s.config.coat();
            if let Some(tray) = s.tray.as_mut() {
                tray.update(coat, &tooltip);
            }
            if connected {
                s.hover_grace_ticks = 75;
                s.popup_deferred = is_customize_open() && can_show_popup(s.hidden_for_fullscreen);
            }
            Some((s.display_snapshot.clone(), s.setup?))
        });
        if let Some((snapshot, window)) = data {
            update_popup_snapshot(snapshot);
            if connected {
                unsafe {
                    let _ = ShowWindow(window, SW_HIDE);
                }
            } else if unsafe { IsWindowVisible(window) }.as_bool() {
                render_setup(false);
            }
            if connected || is_popup_visible() {
                show_popup_for_current_cat();
            }
        }
    }

    fn apply_import() {
        let usage = collect_local(Provider::Antigravity);
        if usage.metrics.is_empty() {
            return;
        }
        let ok = APP.with(|cell| {
            let mut guard = cell.borrow_mut();
            let Some(s) = guard.as_mut() else {
                return false;
            };
            if s.demo_mode {
                return false;
            }
            s.monitor.cancel();
            s.monitor
                .accept(usage, true, &mut s.config, &s.config_path, &mut s.snapshot)
        });
        if !ok {
            open_setup();
        }
        publish(ok);
    }

    pub fn enable_import(had_snapshot: bool) -> std::io::Result<()> {
        let path = app_data_dir().join("config.json");
        let mut config = AppConfig::load_from(&path);
        let mut settings = config
            .providers
            .unwrap_or_else(|| initial_settings(path.is_file() || had_snapshot));
        settings.antigravity = AntigravityMode::Manual;
        save_selection(&mut config, &path, settings)?;
        unsafe {
            if let Ok(hwnd) = FindWindowW(w!("TokenKittyPetWindow"), w!("TokenKitty")) {
                let _ = PostMessageW(Some(hwnd), WM_IMPORTED, WPARAM(0), LPARAM(0));
            }
        }
        Ok(())
    }

    impl AppState {
        fn compute_display_snapshot(&self) -> UsageSnapshot {
            if self.demo_mode {
                self.snapshot.clone()
            } else {
                self.snapshot
                    .for_display(self.config.providers.unwrap_or_default())
            }
        }

        fn set_frame(&mut self, coat: CatCoat, sprite_id: SpriteId, flip: bool) {
            self.current_frame = SpriteFrame::render(coat, sprite_id, flip);
            self.hit_frame = hit_area(&self.current_frame, coat, sprite_id, flip);
            self.last_coat = coat;
            self.last_sprite_id = sprite_id;
            self.last_flip = flip;
        }
    }

    fn hit_area(
        frame: &SpriteFrame,
        coat: CatCoat,
        sprite_id: SpriteId,
        flip: bool,
    ) -> SpriteFrame {
        let standing = sprite_id.standing_pose();
        if standing == sprite_id {
            frame.clone()
        } else {
            frame.over(&SpriteFrame::render(coat, standing, flip))
        }
    }

    fn save_config_if_not_demo(state: &AppState) {
        if !state.demo_mode {
            let _ = state.config.save_to(&state.config_path);
        }
    }

    fn popup_cat(config: &AppConfig) -> PopupCat {
        let coat = config.coat();
        PopupCat {
            name: config.display_name(),
            subtitle: coat.label().to_string(),
            face: SpriteFrame::face_pixels(coat),
        }
    }

    fn tray_tooltip(config: &AppConfig, snapshot: &UsageSnapshot) -> String {
        format!("{} — {}", config.display_name(), snapshot.summary_line())
    }

    /// Opens "Personalizar gatinho" right above the cat (bottom edge where the popup would be).
    fn open_customize_for_current_cat() {
        let args = APP.with(|cell| {
            cell.borrow_mut().as_mut().map(|s| {
                s.popup_pinned = false;
                let coat = s.config.coat();
                let custom = matches!(coat, CatCoat::Custom(_));
                let origin = compute_popup_origin(
                    s.actor.x,
                    s.actor.y,
                    customize::WINDOW_WIDTH,
                    customize::window_height(custom),
                    s.work_area,
                );
                (s.hwnd, s.config.cat_name.clone(), coat, origin)
            })
        });
        if let Some((hwnd, name, coat, origin)) = args {
            hide_popup();
            hide_welcome();
            open_customize(hwnd, &name, coat, origin);
        }
    }

    /// Applies the values saved in "Personalizar gatinho" to the cat, tray, popup and config.
    fn apply_customization(result: customize::CustomizeResult) {
        let mut present = None;
        let mut cat = None;
        APP.with(|cell| {
            let mut guard = cell.borrow_mut();
            let Some(s) = guard.as_mut() else {
                return;
            };
            s.config.cat_name = result.name;
            s.config.set_coat(result.coat);
            save_config_if_not_demo(s);
            let coat = s.config.coat();
            let sprite_id = s.actor.current_sprite(s.display_snapshot.tiredness());
            let flip = s.actor.flip_horizontal();
            s.set_frame(coat, sprite_id, flip);
            let tooltip = tray_tooltip(&s.config, &s.display_snapshot);
            if let Some(tray) = s.tray.as_mut() {
                tray.update(coat, &tooltip);
            }
            cat = Some(popup_cat(&s.config));
            present = Some((s.hwnd, s.actor.x, s.actor.y, s.current_frame.clone()));
        });
        if let Some(cat) = cat {
            update_popup_cat(cat);
        }
        if let Some((h, x, y, frame)) = present {
            let _ = present_layered_frame(h, x, y, &frame);
        }
    }

    /// Marks the first-run balloon as seen and optionally jumps to "Personalizar gatinho".
    fn finish_welcome(open_editor: bool) {
        APP.with(|cell| {
            if let Some(s) = cell.borrow_mut().as_mut() {
                s.welcome_active = false;
                s.config.onboarding_done = true;
                save_config_if_not_demo(s);
            }
        });
        close_welcome();
        if open_editor {
            open_customize_for_current_cat();
        }
    }

    fn pack_point_lparam(pt: POINT) -> LPARAM {
        let x = (pt.x as i16 as u16) as usize;
        let y = (pt.y as i16 as u16) as usize;
        LPARAM((x | (y << 16)) as isize)
    }

    fn unpack_point_lparam(lparam: LPARAM) -> POINT {
        POINT {
            x: (lparam.0 & 0xFFFF) as i16 as i32,
            y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
        }
    }

    fn client_lparam_to_screen(hwnd: HWND, lparam: LPARAM) -> POINT {
        let mut pt = unpack_point_lparam(lparam);
        unsafe {
            let _ = ClientToScreen(hwnd, &mut pt);
        }
        pt
    }

    fn primary_button_down_msg() -> u32 {
        unsafe {
            if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
                WM_RBUTTONDOWN
            } else {
                WM_LBUTTONDOWN
            }
        }
    }

    fn primary_button_up_msg() -> u32 {
        unsafe {
            if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
                WM_RBUTTONUP
            } else {
                WM_LBUTTONUP
            }
        }
    }

    fn is_primary_mouse_button_down() -> bool {
        unsafe {
            let vk = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
                VK_RBUTTON
            } else {
                VK_LBUTTON
            };
            (GetAsyncKeyState(i32::from(vk.0)) as u16 & 0x8000) != 0
        }
    }

    /// Low-level mouse hook capturing press, move, and release in the exact same OS input stream.
    /// Does not intercept clicks on other windows; `WM_LBUTTONDOWN` on our window claims the gesture.
    unsafe extern "system" fn drag_mouse_hook(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code >= 0 && lparam.0 != 0 {
            let msg = wparam.0 as u32;
            let info = unsafe { *(lparam.0 as *const MSLLHOOKSTRUCT) };
            let pt = (info.pt.x, info.pt.y);
            if msg == primary_button_down_msg() {
                APP.with(|cell| {
                    if let Some(s) = cell.borrow_mut().as_mut() {
                        s.ll_stream.on_down(pt, info.time);
                    }
                });
            } else if msg == WM_MOUSEMOVE {
                APP.with(|cell| {
                    if let Some(s) = cell.borrow_mut().as_mut()
                        && s.ll_stream.on_move()
                        && s.pointer_down
                    {
                        unsafe {
                            let _ = PostMessageW(
                                Some(s.hwnd),
                                WM_DRAG_POINTER_MOVE,
                                WPARAM(0),
                                pack_point_lparam(info.pt),
                            );
                        }
                    }
                });
            } else if msg == primary_button_up_msg() {
                APP.with(|cell| {
                    if let Some(s) = cell.borrow_mut().as_mut()
                        && s.ll_stream.on_up(pt)
                        && s.pointer_down
                    {
                        unsafe {
                            let _ = PostMessageW(
                                Some(s.hwnd),
                                WM_DRAG_POINTER_UP,
                                WPARAM(0),
                                pack_point_lparam(info.pt),
                            );
                        }
                    }
                });
            }
        }
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }

    fn update_pointer_drag(
        s: &mut AppState,
        screen_pt: POINT,
    ) -> Option<(HWND, i32, i32, SpriteFrame)> {
        let dx = screen_pt.x - s.drag_start_screen.x;
        let dy = screen_pt.y - s.drag_start_screen.y;
        if !s.dragging && (dx.abs() >= 4 || dy.abs() >= 4) {
            s.dragging = true;
            s.popup_pinned = false;
            s.actor.grab_by_scruff();
        }
        if !s.dragging {
            return None;
        }
        // Compute scruff-anchored origin; update facing first so the anchor mirrors cleanly when flipping.
        let (x0, y0) = scruff_anchored_origin(screen_pt.x, screen_pt.y, s.actor.flip_horizontal());
        s.actor.drag_to(x0, y0);
        let (x_final, y_final) =
            scruff_anchored_origin(screen_pt.x, screen_pt.y, s.actor.flip_horizontal());
        s.actor.x = x_final;
        s.actor.y = y_final;

        let sprite_id = s.actor.current_sprite(s.display_snapshot.tiredness());
        let flip = s.actor.flip_horizontal();
        if sprite_id != s.last_sprite_id || flip != s.last_flip {
            s.set_frame(s.config.coat(), sprite_id, flip);
        }
        Some((s.hwnd, s.actor.x, s.actor.y, s.current_frame.clone()))
    }

    fn finish_pointer_gesture(release_screen_pt: Option<POINT>) {
        let mut present = None;
        let mut restore_timer_hwnd = None;
        APP.with(|cell| {
            let mut guard = cell.borrow_mut();
            let Some(s) = guard.as_mut() else {
                return;
            };
            if !s.pointer_down {
                return;
            }
            if let Some(pt) = release_screen_pt {
                let _ = update_pointer_drag(s, pt);
            }
            s.pointer_down = false;
            restore_timer_hwnd = Some(s.hwnd);
            if s.dragging {
                s.dragging = false;
                s.actor.release_from_scruff(s.rail);
                s.config.last_x = Some(s.actor.x);
                save_config_if_not_demo(s);
            } else {
                s.actor.pet();
            }
            let sprite_id = s.actor.current_sprite(s.display_snapshot.tiredness());
            let flip = s.actor.flip_horizontal();
            s.set_frame(s.config.coat(), sprite_id, flip);
            present = Some((s.hwnd, s.actor.x, s.actor.y, s.current_frame.clone()));
        });
        if let Some(hwnd) = restore_timer_hwnd {
            unsafe {
                SetTimer(Some(hwnd), TIMER_TICK_ID, TICK_INTERVAL_MS, None);
            }
        }
        if let Some((h, x, y, frame)) = present {
            let _ = present_layered_frame(h, x, y, &frame);
        }
    }

    fn handle_tick() {
        // Reconcile fullscreen state periodically even when hidden or when the foreground window
        // toggles fullscreen in place (e.g. F11 or YouTube fullscreen) without changing HWND.
        let need_fs_reconcile = APP.with(|cell| {
            let mut guard = cell.borrow_mut();
            let Some(s) = guard.as_mut() else {
                return false;
            };
            if s.pointer_down {
                return false;
            }
            if s.fullscreen_check_countdown <= 1 {
                s.fullscreen_check_countdown = FULLSCREEN_RECONCILE_TICKS;
                true
            } else {
                s.fullscreen_check_countdown -= 1;
                false
            }
        });
        if need_fs_reconcile {
            handle_foreground_changed();
        }

        // Safety fallback while pointer_down is active (the active WH_MOUSE_LL hook already delivers
        // exact move and release coordinates). Never apply live cursor coordinates after button-up,
        // so post-release movement cannot turn a pet click into a drag or shift the drop position.
        let (pointer_down, has_mouse_hook) = APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map_or((false, false), |s| (s.pointer_down, s.mouse_hook.is_some()))
        });
        if pointer_down {
            if !is_primary_mouse_button_down() {
                finish_pointer_gesture(None);
                return;
            }
            if !has_mouse_hook {
                let mut screen_pt = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut screen_pt);
                }
                let present = APP.with(|cell| {
                    cell.borrow_mut()
                        .as_mut()
                        .and_then(|s| update_pointer_drag(s, screen_pt))
                });
                if let Some((h, x, y, frame)) = present {
                    hide_popup();
                    hide_welcome();
                    let _ = present_layered_frame(h, x, y, &frame);
                }
            }
            return;
        }

        let mut present: Option<(HWND, i32, i32, SpriteFrame)> = None;
        let mut should_show_popup = false;
        let mut should_hide_popup = false;
        let mut welcome_at: Option<(HWND, i32, i32, RectI)> = None;
        let editor_open = is_customize_open();

        APP.with(|cell| {
            let mut guard = cell.borrow_mut();
            let Some(s) = guard.as_mut() else {
                return;
            };
            if s.hidden_for_fullscreen {
                return;
            }

            let popup_hover = is_mouse_inside_popup();
            // While "Personalizar gatinho" is open the popup stays closed (it would cover the editor).
            let hovering_any = !editor_open && (s.mouse_over_cat || popup_hover || s.popup_pinned);

            if editor_open {
                if is_popup_visible() {
                    should_hide_popup = true;
                }
            } else if s.popup_deferred {
                s.popup_deferred = false;
                s.hover_grace_ticks = 75;
                should_show_popup = !is_popup_visible();
            } else if hovering_any {
                s.hover_grace_ticks = 8; // ~480ms bridge across the 10px gap between cat and popup
                if !is_popup_visible() {
                    should_show_popup = true;
                }
            } else if s.hover_grace_ticks > 0 {
                s.hover_grace_ticks -= 1;
                if s.hover_grace_ticks == 0 && is_popup_visible() {
                    should_hide_popup = true;
                }
            } else if is_popup_visible() {
                should_hide_popup = true;
            }

            let prev_x = s.actor.x;
            let prev_y = s.actor.y;
            let tiredness = s.display_snapshot.tiredness();
            // The cat sits still while the welcome balloon points at it.
            s.actor
                .tick(s.rail, tiredness, hovering_any || s.welcome_active);

            let sprite_id = s.actor.current_sprite(tiredness);
            let flip = s.actor.flip_horizontal();
            let coat = s.config.coat();
            let frame_changed =
                sprite_id != s.last_sprite_id || flip != s.last_flip || coat != s.last_coat;

            if frame_changed {
                s.set_frame(coat, sprite_id, flip);
            }

            if frame_changed || s.actor.x != prev_x || s.actor.y != prev_y {
                present = Some((s.hwnd, s.actor.x, s.actor.y, s.current_frame.clone()));
            }

            // The balloon yields to the popup, the editor and the provider setup, then comes back.
            let popup_will_show = should_show_popup || (is_popup_visible() && !should_hide_popup);
            let setup_open = s
                .setup
                .is_some_and(|w| unsafe { IsWindowVisible(w) }.as_bool());
            if s.welcome_active
                && !popup_will_show
                && !editor_open
                && !setup_open
                && !s.setup_pending
                && !s.first_detect
            {
                welcome_at = Some((
                    s.hwnd,
                    head_screen_x(s.actor.x, flip),
                    s.actor.y,
                    s.work_area,
                ));
            }
        });

        if let Some((hwnd, x, y, frame)) = present {
            let _ = present_layered_frame(hwnd, x, y, &frame);
        }
        if should_show_popup {
            show_popup_for_current_cat();
        } else if should_hide_popup {
            hide_popup();
        }
        match welcome_at {
            Some((owner, head_x, cat_top, work)) => show_welcome(owner, head_x, cat_top, work),
            None if is_welcome_visible() => hide_welcome(),
            None => {}
        }
    }

    fn handle_foreground_changed() {
        let mut hide_now = None;
        let mut show_now = None;

        APP.with(|cell| {
            let mut guard = cell.borrow_mut();
            let Some(s) = guard.as_mut() else {
                return;
            };
            let fs = should_hide_for_fullscreen(
                s.demo_mode,
                s.config.hide_on_fullscreen,
                is_foreground_fullscreen(s.hwnd),
            );
            if fs && !s.hidden_for_fullscreen {
                s.hidden_for_fullscreen = true;
                s.popup_pinned = false;
                s.popup_deferred = false;
                hide_now = Some(s.hwnd);
            } else if !fs {
                let was_hidden = s.hidden_for_fullscreen;
                s.hidden_for_fullscreen = false;
                show_now = Some((s.hwnd, was_hidden, s.setup_pending));
            }
        });

        if let Some(hwnd) = hide_now {
            hide_popup();
            hide_welcome();
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        } else if let Some((hwnd, was_hidden, setup_pending)) = show_now {
            unsafe {
                if was_hidden {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
                ensure_topmost_no_activate(hwnd);
            }
            if setup_pending {
                open_setup();
            }
        }
    }

    unsafe extern "system" fn foreground_event_hook(
        _hook: HWINEVENTHOOK,
        _event: u32,
        _hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _id_event_thread: u32,
        _dwms_event_time: u32,
    ) {
        APP.with(|cell| {
            if let Some(s) = cell.borrow().as_ref() {
                unsafe {
                    let _ = PostMessageW(Some(s.hwnd), WM_FOREGROUND_CHANGED, WPARAM(0), LPARAM(0));
                }
            }
        });
    }

    unsafe extern "system" fn pet_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_NCHITTEST => {
                let mut pt = POINT {
                    x: (lparam.0 & 0xFFFF) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                };
                unsafe {
                    let _ = ScreenToClient(hwnd, &mut pt);
                }
                let hit = APP.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .is_some_and(|s| s.dragging || s.hit_frame.hit_test(pt.x, pt.y))
                });
                LRESULT(if hit {
                    HTCLIENT as isize
                } else {
                    HTTRANSPARENT as isize
                })
            }
            WM_TIMER => {
                if wparam.0 == TIMER_TICK_ID {
                    poll_jobs();
                    handle_tick();
                } else if wparam.0 == TIMER_REFRESH_ID {
                    refresh();
                } else if wparam.0 == TIMER_EXIT_ID {
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let mut need_track = false;
                let mut present = None;
                let screen_pt = client_lparam_to_screen(hwnd, lparam);

                APP.with(|cell| {
                    let mut guard = cell.borrow_mut();
                    let Some(s) = guard.as_mut() else {
                        return;
                    };
                    if !s.mouse_over_cat {
                        s.mouse_over_cat = true;
                        need_track = true;
                    }
                    if s.pointer_down && s.mouse_hook.is_none() {
                        present = update_pointer_drag(s, screen_pt);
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
                if let Some((h, x, y, frame)) = present {
                    hide_popup();
                    hide_welcome();
                    let _ = present_layered_frame(h, x, y, &frame);
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                APP.with(|cell| {
                    if let Some(s) = cell.borrow_mut().as_mut() {
                        s.mouse_over_cat = false;
                    }
                });
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let fallback_pt = client_lparam_to_screen(hwnd, lparam);
                let msg_time = unsafe { GetMessageTime() as u32 };
                let mut already_released = None;
                APP.with(|cell| {
                    if let Some(s) = cell.borrow_mut().as_mut() {
                        let ((sx, sy), released) = s
                            .ll_stream
                            .claim_press((fallback_pt.x, fallback_pt.y), msg_time);
                        s.pointer_down = true;
                        s.dragging = false;
                        s.drag_start_screen = POINT { x: sx, y: sy };
                        already_released = released.map(|(x, y)| POINT { x, y });
                    }
                });
                if let Some(rel_pt) = already_released {
                    // Button was pressed and released (possibly outside the sprite) before WM_LBUTTONDOWN ran.
                    finish_pointer_gesture(Some(rel_pt));
                } else {
                    unsafe {
                        SetTimer(Some(hwnd), TIMER_TICK_ID, DRAG_TICK_INTERVAL_MS, None);
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let release_pt = client_lparam_to_screen(hwnd, lparam);
                finish_pointer_gesture(Some(release_pt));
                LRESULT(0)
            }
            WM_DRAG_POINTER_MOVE => {
                let screen_pt = unpack_point_lparam(lparam);
                let present = APP.with(|cell| {
                    cell.borrow_mut().as_mut().and_then(|s| {
                        if s.pointer_down {
                            update_pointer_drag(s, screen_pt)
                        } else {
                            None
                        }
                    })
                });
                if let Some((h, x, y, frame)) = present {
                    hide_popup();
                    hide_welcome();
                    let _ = present_layered_frame(h, x, y, &frame);
                }
                LRESULT(0)
            }
            WM_DRAG_POINTER_UP => {
                let release_pt = unpack_point_lparam(lparam);
                finish_pointer_gesture(Some(release_pt));
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                show_menu(hwnd);
                LRESULT(0)
            }
            WM_TRAY_ICON => {
                let mouse_msg = (lparam.0 & 0xFFFF) as u32;
                if mouse_msg == WM_RBUTTONUP {
                    show_menu(hwnd);
                } else if mouse_msg == WM_LBUTTONUP {
                    let mut toggle_to_show = false;
                    APP.with(|cell| {
                        if let Some(s) = cell.borrow_mut().as_mut()
                            && can_show_popup(s.hidden_for_fullscreen)
                        {
                            s.popup_pinned = !is_popup_visible();
                            toggle_to_show = s.popup_pinned;
                        }
                    });
                    if toggle_to_show {
                        show_popup_for_current_cat();
                    } else {
                        hide_popup();
                    }
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                let cmd = (wparam.0 & 0xFFFF) as u32;
                if cmd == CMD_REFRESH_NOW {
                    refresh();
                } else if cmd == crate::tray::CMD_PROVIDERS {
                    open_setup();
                } else if (setup::CONNECT..=setup::CLOSE).contains(&cmd) {
                    setup_action(cmd);
                } else if cmd == CMD_IMPORT_ANTIGRAVITY {
                    if let Some(src) = pick_antigravity_json_file(hwnd) {
                        let dst = antigravity_snapshot_path();
                        match import_antigravity_file(&src, &dst) {
                            Ok(_) => apply_import(),
                            Err(err) => {
                                let msg: Vec<u16> = format!(
                                    "Não foi possível importar a cota do Antigravity:\n{err}"
                                )
                                .encode_utf16()
                                .chain(std::iter::once(0))
                                .collect();
                                unsafe {
                                    MessageBoxW(
                                        Some(hwnd),
                                        PCWSTR(msg.as_ptr()),
                                        w!("TokenKitty"),
                                        MB_OK | MB_ICONWARNING,
                                    );
                                }
                            }
                        }
                    }
                } else if cmd == CMD_TOGGLE_POPUP {
                    let mut show = false;
                    APP.with(|cell| {
                        if let Some(s) = cell.borrow_mut().as_mut()
                            && can_show_popup(s.hidden_for_fullscreen)
                        {
                            s.popup_pinned = !is_popup_visible();
                            show = s.popup_pinned;
                        }
                    });
                    if show {
                        show_popup_for_current_cat();
                    } else {
                        hide_popup();
                    }
                } else if cmd == CMD_TOGGLE_FULLSCREEN {
                    APP.with(|cell| {
                        if let Some(s) = cell.borrow_mut().as_mut() {
                            s.config.hide_on_fullscreen = !s.config.hide_on_fullscreen;
                            save_config_if_not_demo(s);
                        }
                    });
                    handle_foreground_changed();
                } else if cmd == CMD_TOGGLE_AUTOSTART {
                    APP.with(|cell| {
                        if let Some(s) = cell.borrow_mut().as_mut() {
                            s.config.auto_start = !s.config.auto_start;
                            set_windows_autostart(s.config.auto_start);
                            save_config_if_not_demo(s);
                        }
                    });
                } else if cmd == CMD_QUIT {
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_IMPORTED => {
                let config = AppConfig::load_from(&app_data_dir().join("config.json"));
                if config
                    .providers
                    .is_some_and(|p| p.antigravity == AntigravityMode::Manual)
                {
                    apply_import();
                }
                LRESULT(0)
            }
            WM_POPUP_EDIT_CAT => {
                open_customize_for_current_cat();
                LRESULT(0)
            }
            WM_CUSTOMIZE_SAVED => {
                if let Some(result) = take_customize_result() {
                    apply_customization(result);
                }
                LRESULT(0)
            }
            WM_WELCOME_DONE => {
                finish_welcome(wparam.0 == WELCOME_NAME_IT);
                LRESULT(0)
            }
            WM_FOREGROUND_CHANGED => {
                handle_foreground_changed();
                LRESULT(0)
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                let (rail, work_area) = query_primary_taskbar_and_work_area();
                let mut present = None;
                APP.with(|cell| {
                    if let Some(s) = cell.borrow_mut().as_mut() {
                        s.rail = rail;
                        s.work_area = work_area;
                        if !s.dragging {
                            s.actor.x = rail.clamp_x(s.actor.x);
                            s.actor.y = rail.cat_y();
                            present = Some((s.hwnd, s.actor.x, s.actor.y, s.current_frame.clone()));
                        }
                    }
                });
                if let Some((h, x, y, frame)) = present {
                    let _ = present_layered_frame(h, x, y, &frame);
                }
                if is_popup_visible() {
                    show_popup_for_current_cat();
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                hide_popup();
                close_welcome();
                // Release the editor's Direct2D objects before CoUninitialize, like the popup's.
                close_customize();
                let mut hook_to_remove = None;
                APP.with(|cell| {
                    if let Some(s) = cell.borrow_mut().as_mut() {
                        hook_to_remove = s.mouse_hook.take();
                    }
                });
                if let Some(mh) = hook_to_remove {
                    unsafe {
                        let _ = UnhookWindowsHookEx(mh);
                    }
                }
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_TICK_ID);
                    let _ = KillTimer(Some(hwnd), TIMER_EXIT_ID);
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }
}

#[cfg(windows)]
pub use imp::{LaunchOptions, enable_import, run_app};

#[cfg(test)]
mod tests {
    use super::*;
    use tokenkitty_core::behavior::TaskbarRail;
    use tokenkitty_core::sprite::{SPRITE_SIZE, SpriteFrame};

    #[test]
    fn borderless_fullscreen_rect_covers_monitor() {
        let monitor = ScreenRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let borderless = ScreenRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let maximized_with_taskbar = ScreenRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };

        assert!(borderless.covers(monitor));
        assert!(!maximized_with_taskbar.covers(monitor));
    }

    #[test]
    fn fullscreen_policy_honors_preference_and_gates_popup() {
        // S4: launching in fullscreen with preference disabled must NOT hide the pet.
        assert!(!should_hide_for_fullscreen(false, false, true));
        // Preference enabled + fullscreen -> hide pet and block popup (S5).
        let hidden = should_hide_for_fullscreen(false, true, true);
        assert!(hidden);
        assert!(!can_show_popup(hidden));
        // Demo mode never hides.
        assert!(!should_hide_for_fullscreen(true, true, true));
    }

    #[test]
    fn scruff_anchor_positions_cursor_on_neck_both_directions() {
        // S6: dragging anchors neck directly at cursor and mirrors when facing left.
        assert_eq!(scruff_anchored_origin(500, 400, false), (471, 373));
        assert_eq!(scruff_anchored_origin(500, 400, true), (466, 373));
    }

    #[test]
    fn ll_pointer_stream_preserves_release_point_when_wm_lbuttondown_is_delayed() {
        let mut stream = LlPointerStream::default();
        // Fast press on sprite, move off sprite, release — AND a second press arrives
        // at the hook before the pet handles the first WM_LBUTTONDOWN.
        stream.on_down((612, 1016), 1_000);
        assert!(stream.on_move());
        assert!(stream.on_up((880, 760)));
        // Post-release cursor drift is ignored.
        assert!(!stream.on_move());
        // Second press starts nearby (at t = 1_300) before the first WM_LBUTTONDOWN is claimed.
        stream.on_down((614, 1016), 1_300);

        let (start, already_released) = stream.claim_press((612, 1016), 1_005);
        assert_eq!(start, (612, 1016));
        assert_eq!(already_released, Some((880, 760)));

        // Claiming the second press still sees it as currently held (`None`).
        let (start2, rel2) = stream.claim_press((614, 1016), 1_302);
        assert_eq!(start2, (614, 1016));
        assert_eq!(rel2, None);

        // Unrelated press far away is never claimed by a synthetic WM_LBUTTONDOWN.
        stream.on_up((614, 1016));
        stream.on_down((100, 100), 2_000);
        stream.on_up((100, 100));
        let (syn_start, syn_rel) = stream.claim_press((620, 1010), 2_005);
        assert_eq!(syn_start, (620, 1010));
        assert_eq!(syn_rel, None);
    }

    #[test]
    fn sprite_frame_dimensions_match_layered_window_size() {
        let frame = SpriteFrame::empty();
        assert_eq!(
            frame.to_premultiplied_bgra().len(),
            SPRITE_SIZE * SPRITE_SIZE * 4
        );
    }

    #[test]
    fn taskbar_rail_defaults_are_sane() {
        let rail = TaskbarRail {
            left: 0,
            right: 1920,
            taskbar_top: 1032,
        };
        assert_eq!(rail.cat_y(), 1032 - SPRITE_SIZE as i32);
    }
}
