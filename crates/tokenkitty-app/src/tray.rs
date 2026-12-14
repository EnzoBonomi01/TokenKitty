#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::path::PathBuf;
    use tokenkitty_core::breed::CatCoat;
    use tokenkitty_core::sprite::SpriteFrame;
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
        DeleteObject, GetDC, ReleaseDC,
    };
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, REG_SZ, RegCloseKey, RegDeleteValueW, RegOpenKeyW, RegSetValueExW,
    };
    use windows::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
        HICON, ICONINFO, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
        SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, TrackPopupMenu,
        WM_APP,
    };
    use windows::core::{PCWSTR, PWSTR, w};

    pub const WM_TRAY_ICON: u32 = WM_APP + 1;
    pub const TRAY_UID: u32 = 1;

    pub const CMD_REFRESH_NOW: u32 = 1100;
    pub const CMD_TOGGLE_POPUP: u32 = 1101;
    pub const CMD_TOGGLE_FULLSCREEN: u32 = 1102;
    pub const CMD_TOGGLE_AUTOSTART: u32 = 1103;
    pub const CMD_IMPORT_ANTIGRAVITY: u32 = 1104;
    pub const CMD_PROVIDERS: u32 = 1105;
    pub const CMD_QUIT: u32 = 1199;

    pub struct TrayController {
        hwnd: HWND,
        icon: Option<HICON>,
    }

    impl TrayController {
        pub fn new(hwnd: HWND, coat: CatCoat, tooltip: &str) -> Self {
            let icon = create_coat_hicon(coat);
            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: TRAY_UID,
                uFlags: NIF_MESSAGE
                    | NIF_TIP
                    | if icon.is_some() {
                        NIF_ICON
                    } else {
                        Default::default()
                    },
                uCallbackMessage: WM_TRAY_ICON,
                hIcon: icon.unwrap_or_default(),
                ..Default::default()
            };
            write_tip(&mut nid.szTip, tooltip);
            unsafe {
                let _ = Shell_NotifyIconW(NIM_ADD, &nid);
            }
            Self { hwnd, icon }
        }

        pub fn update(&mut self, coat: CatCoat, tooltip: &str) {
            let new_icon = create_coat_hicon(coat);
            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: TRAY_UID,
                uFlags: NIF_TIP
                    | if new_icon.is_some() {
                        NIF_ICON
                    } else {
                        Default::default()
                    },
                hIcon: new_icon.unwrap_or_default(),
                ..Default::default()
            };
            write_tip(&mut nid.szTip, tooltip);
            unsafe {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
            if let Some(old) = self.icon.take() {
                unsafe {
                    let _ = DestroyIcon(old);
                }
            }
            self.icon = new_icon;
        }
    }

    impl Drop for TrayController {
        fn drop(&mut self) {
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: TRAY_UID,
                ..Default::default()
            };
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            if let Some(icon) = self.icon.take() {
                unsafe {
                    let _ = DestroyIcon(icon);
                }
            }
        }
    }

    fn write_tip(dest: &mut [u16; 128], text: &str) {
        dest.fill(0);
        for (i, ch) in text.encode_utf16().take(127).enumerate() {
            dest[i] = ch;
        }
    }

    fn create_coat_hicon(coat: CatCoat) -> Option<HICON> {
        let bgra = SpriteFrame::tray_icon_32_bgra(coat);
        unsafe {
            let dc = GetDC(None);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 32,
                    biHeight: -32,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let color_bmp =
                CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            if !bits.is_null() {
                std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len());
            }
            let mask_bmp = CreateBitmap(32, 32, 1, 1, None);
            let info = ICONINFO {
                fIcon: true.into(),
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask_bmp,
                hbmColor: color_bmp,
            };
            let icon = CreateIconIndirect(&info).ok();
            let _ = DeleteObject(color_bmp.into());
            let _ = DeleteObject(mask_bmp.into());
            let _ = ReleaseDC(None, dc);
            icon
        }
    }

    /// Right-click menu. Name and color are edited only through the pencil on the popup's face.
    pub fn show_context_menu(
        hwnd: HWND,
        hide_on_fullscreen: bool,
        auto_start: bool,
        popup_visible: bool,
        demo: bool,
    ) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_TOGGLE_POPUP as usize,
                if popup_visible {
                    w!("Ocultar limites")
                } else {
                    w!("Mostrar limites")
                },
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_REFRESH_NOW as usize,
                w!("Atualizar limites agora"),
            );
            if !demo {
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    CMD_PROVIDERS as usize,
                    w!("Gerenciar provedores…"),
                );
                if let Ok(advanced) = CreatePopupMenu() {
                    let _ = AppendMenuW(
                        advanced,
                        MF_STRING,
                        CMD_IMPORT_ANTIGRAVITY as usize,
                        w!("Importar cota do Antigravity (.json)…"),
                    );
                    let _ = AppendMenuW(menu, MF_POPUP, advanced.0 as usize, w!("Avançado"));
                }
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(
                menu,
                MF_STRING
                    | if hide_on_fullscreen {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                CMD_TOGGLE_FULLSCREEN as usize,
                w!("Ocultar em tela cheia"),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING | if auto_start { MF_CHECKED } else { MF_UNCHECKED },
                CMD_TOGGLE_AUTOSTART as usize,
                w!("Iniciar com o Windows"),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, CMD_QUIT as usize, w!("Sair"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                None,
                hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
        }
    }

    /// Opens a native Windows file picker to import an Antigravity quota JSON snapshot.
    pub fn pick_antigravity_json_file(owner: HWND) -> Option<PathBuf> {
        let mut buf = vec![0u16; 1024];
        let filter: Vec<u16> = "Arquivos JSON (*.json)\0*.json\0Todos os arquivos (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title: Vec<u16> = "Importar cota do Antigravity\0".encode_utf16().collect();
        let mut ofn = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: owner,
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: PWSTR(buf.as_mut_ptr()),
            nMaxFile: buf.len() as u32,
            lpstrTitle: PCWSTR(title.as_ptr()),
            Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
            ..Default::default()
        };
        let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
        if !ok {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let path = String::from_utf16_lossy(&buf[..end]);
        if path.is_empty() {
            None
        } else {
            Some(PathBuf::from(path))
        }
    }

    /// Updates `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\TokenKitty`.
    pub fn set_windows_autostart(enabled: bool) {
        unsafe {
            let mut key = HKEY::default();
            let subkey = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
            if RegOpenKeyW(HKEY_CURRENT_USER, subkey, &mut key).is_err() {
                return;
            }
            if enabled {
                if let Ok(exe) = std::env::current_exe() {
                    let quoted = format!("\"{}\"", exe.display());
                    let wide: Vec<u16> = quoted.encode_utf16().chain(std::iter::once(0)).collect();
                    let bytes = std::slice::from_raw_parts(
                        wide.as_ptr().cast::<u8>(),
                        wide.len() * std::mem::size_of::<u16>(),
                    );
                    let _ = RegSetValueExW(key, w!("TokenKitty"), None, REG_SZ, Some(bytes));
                }
            } else {
                let _ = RegDeleteValueW(key, w!("TokenKitty"));
            }
            let _ = RegCloseKey(key);
        }
    }

    /// Replaces the `Run\Limitten` value an install from before the rename left,
    /// keeping autostart on when it was on.
    pub fn migrate_legacy_autostart() {
        let had_legacy = unsafe {
            let mut key = HKEY::default();
            let subkey = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
            if RegOpenKeyW(HKEY_CURRENT_USER, subkey, &mut key).is_err() {
                return;
            }
            let removed = RegDeleteValueW(key, w!("Limitten")).is_ok();
            let _ = RegCloseKey(key);
            removed
        };
        if had_legacy {
            set_windows_autostart(true);
        }
    }
}

#[cfg(windows)]
pub use imp::{
    CMD_IMPORT_ANTIGRAVITY, CMD_PROVIDERS, CMD_QUIT, CMD_REFRESH_NOW, CMD_TOGGLE_AUTOSTART,
    CMD_TOGGLE_FULLSCREEN, CMD_TOGGLE_POPUP, TrayController, WM_TRAY_ICON,
    migrate_legacy_autostart, pick_antigravity_json_file, set_windows_autostart, show_context_menu,
};
