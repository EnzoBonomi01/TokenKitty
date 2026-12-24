#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Other systems only run the tests of the shared modules.
#![cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]

/// How the texts call the computer they run on, for use inside `concat!`.
#[cfg(target_os = "macos")]
macro_rules! computer {
    () => {
        "Mac"
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! computer {
    () => {
        "PC"
    };
}

mod agy;
mod claude;
mod cli;
mod codex;
mod collectors;
mod customize;
#[cfg(target_os = "macos")]
mod macos;
mod monitor;
mod pet;
mod popup;
mod provider_page;
#[cfg(windows)]
mod provider_window;
#[cfg(windows)]
mod tray;
mod ui;
mod welcome;
#[cfg(any(windows, test))]
mod win32;

use tokenkitty_core::breed::{CatBreed, Rgba, parse_hex_color};

#[derive(Debug, Default, PartialEq, Eq)]
struct CliArgs {
    demo: bool,
    breed: Option<CatBreed>,
    color: Option<Rgba>,
    name: Option<String>,
    show_popup: bool,
    welcome: bool,
    customize: bool,
    cat_x: Option<i32>,
    exit_after_ms: Option<u32>,
    import_antigravity: Option<std::path::PathBuf>,
}

fn parse_cli<I: IntoIterator<Item = String>>(args: I) -> CliArgs {
    let mut out = CliArgs::default();
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--demo" => out.demo = true,
            "--show-popup" => out.show_popup = true,
            "--welcome" => out.welcome = true,
            "--customize" => out.customize = true,
            "--breed" => {
                if let Some(val) = iter.next() {
                    out.breed = CatBreed::from_id(&val);
                }
            }
            "--color" => {
                if let Some(val) = iter.next() {
                    out.color = parse_hex_color(&val);
                }
            }
            "--name" => {
                if let Some(val) = iter.next() {
                    out.name = Some(val);
                }
            }
            "--cat-x" => {
                if let Some(val) = iter.next() {
                    out.cat_x = val.parse().ok();
                }
            }
            "--exit-after-ms" => {
                if let Some(val) = iter.next() {
                    out.exit_after_ms = val.parse().ok();
                }
            }
            "--import-antigravity" => {
                if let Some(val) = iter.next() {
                    out.import_antigravity = Some(std::path::PathBuf::from(val));
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(windows)]
fn acquire_single_instance_mutex() -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::core::w;

    unsafe {
        let handle = CreateMutexW(None, false, w!("Local\\TokenKittySingleInstance")).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = windows::Win32::Foundation::CloseHandle(handle);
            return None;
        }
        Some(handle)
    }
}

fn main() {
    let cli = parse_cli(std::env::args().skip(1));
    collectors::migrate_legacy_dirs();

    if let Some(src_path) = cli.import_antigravity.as_deref() {
        let dst = collectors::antigravity_snapshot_path();
        let had_snapshot = dst.is_file();
        if let Err(err) = collectors::import_antigravity_file(src_path, &dst) {
            eprintln!("Erro ao importar cota do Antigravity: {err}");
            std::process::exit(1);
        }
        if let Err(err) = monitor::enable_import(had_snapshot) {
            eprintln!("Não foi possível ativar a cota importada: {err}");
            std::process::exit(1);
        }
        #[cfg(windows)]
        win32::announce_import();
        #[cfg(target_os = "macos")]
        macos::announce_import();
        return;
    }

    #[cfg(windows)]
    {
        let _instance_guard = if cli.demo || cli.exit_after_ms.is_some() {
            None
        } else {
            match acquire_single_instance_mutex() {
                Some(h) => {
                    tray::migrate_legacy_autostart();
                    Some(h)
                }
                None => return,
            }
        };

        let opts = win32::LaunchOptions {
            demo: cli.demo,
            breed_override: cli.breed,
            color_override: cli.color,
            name_override: cli.name,
            show_popup_on_start: cli.show_popup,
            show_welcome: cli.welcome,
            open_customize: cli.customize,
            cat_x_override: cli.cat_x,
            exit_after_ms: cli.exit_after_ms,
        };
        let _ = win32::run_app(opts);

        if let Some(h) = _instance_guard {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(h);
            }
        }
    }

    #[cfg(target_os = "macos")]
    macos::run_app(cli);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_flags_for_demo_and_breed() {
        let parsed = parse_cli(vec![
            "--demo".into(),
            "--breed".into(),
            "calico".into(),
            "--show-popup".into(),
            "--cat-x".into(),
            "520".into(),
            "--exit-after-ms".into(),
            "3000".into(),
            "--import-antigravity".into(),
            "quota.json".into(),
        ]);
        assert_eq!(
            parsed,
            CliArgs {
                demo: true,
                breed: Some(CatBreed::Calico),
                show_popup: true,
                cat_x: Some(520),
                exit_after_ms: Some(3000),
                import_antigravity: Some(std::path::PathBuf::from("quota.json")),
                ..CliArgs::default()
            }
        );
    }

    #[test]
    fn parses_cli_flags_for_name_color_welcome_and_customize() {
        let parsed = parse_cli(vec![
            "--welcome".into(),
            "--customize".into(),
            "--name".into(),
            "Lilás".into(),
            "--color".into(),
            "#9b8ce0".into(),
        ]);
        assert_eq!(
            parsed,
            CliArgs {
                welcome: true,
                customize: true,
                name: Some("Lilás".into()),
                color: Some(Rgba::rgb(0x9b, 0x8c, 0xe0)),
                ..CliArgs::default()
            }
        );
        assert_eq!(parse_cli(vec!["--color".into(), "roxo".into()]).color, None);
    }
}
