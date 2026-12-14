//! A focusable, modeless setup window. The hover popup cannot own an interactive login.
use crate::agy::{Action, Issue};
use crate::monitor::Page;
use tokenkitty_core::config::{AntigravityMode, Providers};
use tokenkitty_core::usage::{Provider, ProviderUsage, UsageSnapshot};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

pub const CONNECT: u32 = 1200;
pub const STOP: u32 = 1210;
pub const CONTINUE: u32 = 1220;
pub const BACK: u32 = 1221;
pub const CLOSE: u32 = 1222;
const TITLE: u32 = 100;
const INFO: u32 = 101;
const NAME: u32 = 110;
const STATUS: u32 = 120;
const BACKGROUND: COLORREF = COLORREF(0x252120);

fn font(size: i32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        )
    }
}

pub fn create(pet: HWND) -> windows::core::Result<HWND> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        let class = w!("TokenKittyProviders");
        let wc = WNDCLASSW {
            hInstance: module.into(),
            lpszClassName: class,
            lpfnWndProc: Some(window_proc),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: CreateSolidBrush(BACKGROUND),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let dpi = GetDpiForSystem();
        let px = |n: i32| n * dpi as i32 / 96;
        let style = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let mut rect = RECT {
            right: px(394),
            bottom: px(302),
            ..Default::default()
        };
        AdjustWindowRectExForDpi(&mut rect, style, false, WINDOW_EX_STYLE::default(), dpi)?;
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!("TokenKitty · Provedores"),
            style,
            (GetSystemMetrics(SM_CXSCREEN) - width) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - height) / 2,
            width,
            height,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, pet.0 as isize);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&1i32 as *const i32).cast(),
            4,
        );
        let regular = font(px(14), 400);
        let bold = font(px(15), 600);
        let heading = font(px(19), 600);
        let control = |id: u32, x, y, width, height, face: HFONT| -> windows::core::Result<()> {
            let (kind, flags) = if id >= CONNECT {
                (w!("BUTTON"), WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32))
            } else {
                (w!("STATIC"), WINDOW_STYLE::default())
            };
            let c = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                kind,
                w!(""),
                WS_CHILD | flags,
                px(x),
                px(y),
                px(width),
                px(height),
                Some(hwnd),
                Some(HMENU(id as usize as *mut _)),
                Some(module.into()),
                None,
            )?;
            SendMessageW(c, WM_SETFONT, Some(WPARAM(face.0 as usize)), None);
            Ok(())
        };
        control(TITLE, 20, 17, 354, 30, heading)?;
        control(INFO, 20, 54, 354, 58, regular)?;
        for i in 0..3 {
            let y = 113 + 60 * i as i32;
            control(NAME + i, 20, y, 140, 22, bold)?;
            control(STATUS + i, 20, y + 22, 136, 21, regular)?;
            control(CONNECT + i, 157, y, 105, 34, regular)?;
            control(STOP + i, 268, y, 106, 34, regular)?;
        }
        control(CONTINUE, 166, 140, 208, 40, bold)?;
        control(BACK, 20, 140, 136, 40, regular)?;
        Ok(hwnd)
    }
}

fn set(hwnd: HWND, id: u32, text: &str) {
    unsafe {
        if let Ok(child) = GetDlgItem(Some(hwnd), id as i32) {
            let wide: Vec<_> = text.encode_utf16().chain([0]).collect();
            let _ = SetWindowTextW(child, PCWSTR(wide.as_ptr()));
            let _ = ShowWindow(
                child,
                if text.is_empty() {
                    SW_HIDE
                } else {
                    SW_SHOWNOACTIVATE
                },
            );
        }
    }
}

fn row_state(
    active: bool,
    manual: bool,
    refreshing: bool,
    usage: Option<&ProviderUsage>,
) -> (&'static str, &'static str) {
    if !active {
        // A provider nobody connected yet is being looked for on this PC.
        return (
            if refreshing {
                "Procurando…"
            } else {
                "Não conectado"
            },
            "",
        );
    }
    if manual {
        return ("Importação manual", "Automático");
    }
    let failed = usage.is_some_and(|u| u.status_note.is_some());
    let has_metrics = usage.is_some_and(|u| !u.metrics.is_empty());
    if refreshing && (!has_metrics || failed) {
        ("Consultando…", "")
    } else if failed {
        ("Verificar conexão", "Reconectar")
    } else {
        ("Monitorando", "")
    }
}

pub fn render(
    hwnd: HWND,
    providers: Providers,
    snapshot: &UsageSnapshot,
    page: &Page,
    refreshing: [bool; 3],
    progress: Option<&str>,
    reset_focus: bool,
) {
    let prev_focus = unsafe { GetFocus() };
    let had_focus = unsafe {
        !prev_focus.0.is_null() && (prev_focus == hwnd || IsChild(hwnd, prev_focus).as_bool())
    };
    let list = matches!(page, Page::List);
    for (idx, p) in Provider::ALL.into_iter().enumerate() {
        let i = idx as u32;
        let active = providers.enabled(p);
        let manual = p == Provider::Antigravity && providers.antigravity == AntigravityMode::Manual;
        let usage = snapshot.providers.iter().find(|u| u.provider == p);
        let (status, action) = if list {
            row_state(active, manual, refreshing[idx], usage)
        } else {
            ("", "")
        };
        set(hwnd, NAME + i, if list { p.label() } else { "" });
        set(hwnd, STATUS + i, status);
        set(hwnd, CONNECT + i, action);
        set(
            hwnd,
            STOP + i,
            if !list {
                ""
            } else if active {
                "Desconectar"
            } else {
                "Conectar"
            },
        );
    }
    let (title, note, primary, secondary) = match page {
        Page::List => (
            "O que o gato vai acompanhar?".to_owned(),
            "Ao conectar, o TokenKitty consulta os limites da conta ativa neste PC a cada 3 minutos.",
            "",
            "",
        ),
        Page::Working(p, action) => {
            let fallback = match action {
                Action::Install if *p == Provider::Codex => "Procurando o Codex CLI neste PC…",
                Action::Install => {
                    "Instalando o Antigravity CLI do Google. Isso pode levar alguns minutos."
                }
                Action::Login => {
                    "Conclua o login no navegador. O gato vai buscar seus limites automaticamente."
                }
                Action::Read => "Consultando os limites da conta ativa neste PC…",
            };
            (
                format!("Conectando {}", p.label()),
                progress.unwrap_or(fallback),
                "",
                "Cancelar",
            )
        }
        Page::Prompt(p, issue, _) => {
            let (message, button) = match issue {
                Issue::Install if *p == Provider::Codex => (
                    "O gato usa o Codex CLI oficial da OpenAI, que não foi encontrado neste PC. Instale com npm i -g @openai/codex num terminal e clique em Verificar de novo.",
                    "Verificar de novo",
                ),
                Issue::Login if *p == Provider::Codex => (
                    "Entre com sua conta ChatGPT no navegador. Assim que você entrar no Codex, o gato vai buscar seus limites.",
                    "Continuar com ChatGPT ↗",
                ),
                Issue::Install => (
                    "O gato precisa do Antigravity CLI oficial do Google. Instalar uma cópia para o TokenKitty neste PC? O download é de cerca de 300 MB.",
                    "Instalar e continuar",
                ),
                Issue::Login if *p == Provider::Claude => (
                    "Entre com sua conta claude.ai (Pro ou Max) no navegador. Assim que o login terminar, o gato vai buscar seus limites.",
                    "Entrar com Claude ↗",
                ),
                Issue::Login => (
                    "Escolha sua conta Google no navegador. Assim que você entrar no Antigravity, o gato vai buscar seus limites.",
                    "Continuar com Google ↗",
                ),
                Issue::OtherAccount => (
                    "O Claude Code deste PC usa uma chave de API ou outro provedor, sem os limites de 5 horas e semanal. Entre com sua conta claude.ai (Pro ou Max).",
                    "Entrar com Claude ↗",
                ),
                Issue::Retry(note) => (note.as_str(), "Tentar novamente"),
            };
            (p.label().to_owned(), message, button, "Voltar")
        }
        Page::SaveFailed => (
            "Configuração não salva".into(),
            "Verifique se você pode gravar na pasta do TokenKitty e tente novamente.",
            "",
            "Voltar",
        ),
    };
    set(hwnd, TITLE, &title);
    set(hwnd, INFO, note);
    set(hwnd, CONTINUE, primary);
    set(hwnd, BACK, secondary);
    unsafe {
        let mut bounds = RECT::default();
        let mut client = RECT::default();
        if GetWindowRect(hwnd, &mut bounds).is_ok() && GetClientRect(hwnd, &mut client).is_ok() {
            let height = if list { 302 } else { 202 };
            let border = bounds.bottom - bounds.top - client.bottom;
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                bounds.right - bounds.left,
                height * GetDpiForSystem() as i32 / 96 + border,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
            );
        }
        let _ = RedrawWindow(
            Some(hwnd),
            None,
            None,
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
        if GetForegroundWindow() == hwnd || had_focus {
            let focused = GetFocus();
            let keep_focus = !reset_focus
                && !focused.0.is_null()
                && IsChild(hwnd, focused).as_bool()
                && IsWindowVisible(focused).as_bool();
            if !keep_focus {
                let id = if list {
                    STOP
                } else if primary.is_empty() {
                    BACK
                } else {
                    CONTINUE
                };
                if let Ok(first) = GetDlgItem(Some(hwnd), id as i32) {
                    let _ = SetFocus(Some(first));
                }
            }
        }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ACTIVATE if (wp.0 & 0xffff) != 0 => {
                let focused = GetFocus();
                if focused.0.is_null()
                    || !IsChild(hwnd, focused).as_bool()
                    || !IsWindowVisible(focused).as_bool()
                {
                    let id = [CONTINUE, BACK, STOP]
                        .into_iter()
                        .find(|&id| {
                            GetDlgItem(Some(hwnd), id as i32)
                                .is_ok_and(|c| IsWindowVisible(c).as_bool())
                        })
                        .unwrap_or(STOP);
                    if let Ok(first) = GetDlgItem(Some(hwnd), id as i32) {
                        let _ = SetFocus(Some(first));
                    }
                }
                LRESULT(0)
            }
            WM_CLOSE | WM_COMMAND => {
                let id = if msg == WM_CLOSE || wp.0 == IDCANCEL.0 as usize {
                    CLOSE as usize
                } else {
                    wp.0 & 0xffff
                };
                let target = HWND(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut _);
                if (CONNECT as usize..=CLOSE as usize).contains(&id) {
                    let _ = PostMessageW(Some(target), WM_COMMAND, WPARAM(id), LPARAM(0));
                }
                LRESULT(0)
            }
            WM_CTLCOLORSTATIC => {
                let dc = HDC(wp.0 as *mut _);
                let id = GetDlgCtrlID(HWND(lp.0 as *mut _)) as u32;
                let muted = id == INFO || id >= STATUS;
                SetTextColor(
                    dc,
                    if muted {
                        COLORREF(0xc9c1bc)
                    } else {
                        COLORREF(0xf9f7f6)
                    },
                );
                SetBkColor(dc, BACKGROUND);
                SetDCBrushColor(dc, BACKGROUND);
                LRESULT(GetStockObject(DC_BRUSH).0 as isize)
            }
            WM_DRAWITEM => {
                let d = &*(lp.0 as *const DRAWITEMSTRUCT);
                let mut label = [0; 80];
                let len = GetWindowTextW(d.hwndItem, &mut label) as usize;
                let primary =
                    d.CtlID == CONTINUE || String::from_utf16_lossy(&label[..len]) == "Conectar";
                let focused = d.itemState.0 & (ODS_FOCUS.0 | ODS_SELECTED.0) != 0;
                let dc = d.hDC;
                SetDCBrushColor(dc, BACKGROUND);
                let brush = GetStockObject(DC_BRUSH);
                FillRect(dc, &d.rcItem, HBRUSH(brush.0));
                let old = SelectObject(dc, brush);
                let pen = SelectObject(dc, GetStockObject(NULL_PEN));
                SetDCBrushColor(
                    dc,
                    COLORREF(match (primary, focused) {
                        (true, true) => 0xffdbba,
                        (true, false) => 0xffbe91,
                        (false, true) => 0x635046,
                        (false, false) => 0x413936,
                    }),
                );
                let mut rect = d.rcItem;
                let _ = RoundRect(dc, 0, 0, rect.right, rect.bottom, 12, 12);
                SelectObject(dc, old);
                SelectObject(dc, pen);
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(
                    dc,
                    if primary {
                        COLORREF(0x341e10)
                    } else {
                        COLORREF(0xf7f1ed)
                    },
                );
                DrawTextW(
                    dc,
                    &mut label[..len],
                    &mut rect,
                    DT_CENTER | DT_SINGLELINE | DT_VCENTER,
                );
                LRESULT(1)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_read_shows_loading_without_reconnect_until_read_fails() {
        let loading = ProviderUsage::unavailable(Provider::Antigravity, "Carregando limites…");
        assert_eq!(
            row_state(true, false, true, Some(&loading)),
            ("Consultando…", "")
        );

        let failed = ProviderUsage::unavailable(Provider::Antigravity, "Sessão expirada");
        assert_eq!(
            row_state(true, false, false, Some(&failed)),
            ("Verificar conexão", "Reconectar")
        );

        let mut stale = UsageSnapshot::demo_figma(20).providers.remove(2);
        stale.status_note = Some("Dados desatualizados".into());
        assert_eq!(
            row_state(true, false, true, Some(&stale)),
            ("Consultando…", "")
        );
        assert_eq!(
            row_state(true, false, false, Some(&stale)),
            ("Verificar conexão", "Reconectar")
        );

        let healthy = UsageSnapshot::demo_figma(20).providers.remove(2);
        assert_eq!(
            row_state(true, false, true, Some(&healthy)),
            ("Monitorando", "")
        );
        assert_eq!(row_state(false, false, true, None), ("Procurando…", ""));
        assert_eq!(row_state(false, false, false, None), ("Não conectado", ""));
    }
}
