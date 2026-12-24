//! Use the official Claude Code CLI only. Login and its credentials stay with Claude Code.
use crate::agy::{Action, Issue, Progress, Step, run};
#[cfg(not(windows))]
use crate::cli;
#[cfg(target_os = "macos")]
use crate::collectors::read_claude_login;
use crate::collectors::{
    ClaudeRead, local_utc_offset_secs, now_unix_secs, read_claude, user_home_dir,
};
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use tokenkitty_core::usage::ProviderUsage;

const LOGIN_SECONDS: u64 = 180;

#[cfg(windows)]
fn find_cli() -> Option<PathBuf> {
    let native = user_home_dir().map(|home| home.join(".local/bin/claude.exe"));
    let npm = std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("npm/claude.cmd"));
    native
        .into_iter()
        .chain(npm)
        .chain(
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .filter(|d| d.is_absolute())
                .flat_map(|d| [d.join("claude.exe"), d.join("claude.cmd")]),
        )
        .find(|p| p.is_file())
}

#[cfg(not(windows))]
fn find_cli() -> Option<PathBuf> {
    cli::find("claude")
}

fn not_installed() -> Issue {
    Issue::Retry(
        concat!(
            "O gato lê os limites pelo Claude Code, que não foi encontrado neste ",
            computer!(),
            ". Instale o Claude Code e tente novamente."
        )
        .into(),
    )
}

fn not_finished() -> Issue {
    Issue::Retry("O login no Claude não foi concluído. Tente novamente.".into())
}

fn took_too_long() -> Issue {
    Issue::Retry("O login não foi concluído em 3 minutos. Tente novamente.".into())
}

/// `claude auth status --json` reports a sign-in that is not a claude.ai plan,
/// such as an Anthropic Console API key or a cloud provider.
fn signed_in_elsewhere(status: &str) -> bool {
    let Ok(status) = serde_json::from_str::<serde_json::Value>(status) else {
        return false;
    };
    let logged_in = status["loggedIn"].as_bool() == Some(true);
    let claude_ai = status["authMethod"].as_str() == Some("claude.ai");
    let first_party = status["apiProvider"]
        .as_str()
        .is_none_or(|provider| provider == "firstParty");
    logged_in && !(claude_ai && first_party)
}

fn sign_in_issue(owner: &Weak<()>) -> Issue {
    let Some(cli) = find_cli() else {
        return not_installed();
    };
    match run(&cli, &["auth", "status", "--json"], 15, owner, None) {
        Ok((_, output)) if signed_in_elsewhere(&output) => Issue::OtherAccount,
        _ => Issue::Login,
    }
}

// Runs in a console of its own: if the browser cannot hand the login back,
// the CLI asks the user to paste a code there.
#[cfg(windows)]
fn sign_in(cli: &Path, owner: &Weak<()>) -> Result<(), Issue> {
    use std::os::windows::process::CommandExt;
    if owner.upgrade().is_none() {
        return Err(not_finished());
    }
    let mut child = std::process::Command::new(cli)
        .args(["auth", "login", "--claudeai"])
        .current_dir(std::env::temp_dir())
        .creation_flags(0x0000_0010) // CREATE_NEW_CONSOLE
        .spawn()
        .map_err(|_| not_installed())?;
    let deadline = Instant::now() + Duration::from_secs(LOGIN_SECONDS);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => return Err(not_finished()),
            Ok(None) if Instant::now() < deadline && owner.strong_count() > 0 => {
                std::thread::sleep(Duration::from_millis(200));
            }
            waited => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match waited {
                    Ok(None) if owner.strong_count() > 0 => took_too_long(),
                    _ => not_finished(),
                });
            }
        }
    }
}

// Runs in Terminal: if the browser cannot hand the login back, the CLI asks the user
// to paste a code there.
#[cfg(not(windows))]
fn sign_in(cli: &Path, owner: &Weak<()>) -> Result<(), Issue> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    static RUNS: AtomicU64 = AtomicU64::new(0);
    let run_id = RUNS.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("tokenkitty-login-{}-{run_id}", std::process::id()));
    let script = dir.join("login.command");
    let written = std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .and_then(|()| std::fs::write(&script, login_script(cli, &dir)))
        .and_then(|()| std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)));
    let opened = written.is_ok()
        && run(
            Path::new("/usr/bin/open"),
            &["-a", "Terminal", &script.to_string_lossy()],
            15,
            owner,
            None,
        )
        .is_ok_and(|(status, _)| status.success());
    let result = if opened {
        wait_for_login(&dir, owner, Duration::from_secs(LOGIN_SECONDS))
    } else {
        Err(Issue::Retry(
            "Não foi possível abrir o Terminal para entrar no Claude. Tente novamente.".into(),
        ))
    };
    let _ = std::fs::remove_dir_all(dir);
    result
}

/// Tells `dir` which process runs the login and, at the end, how it went.
#[cfg(not(windows))]
fn login_script(cli: &Path, dir: &Path) -> String {
    let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"));
    format!(
        "#!/bin/sh\ncd {} || exit 1\necho $$ > pid\n{} auth login --claudeai\necho $? > result\nmv result status\n",
        quote(dir),
        quote(cli),
    )
}

#[cfg(not(windows))]
fn wait_for_login(dir: &Path, owner: &Weak<()>, limit: Duration) -> Result<(), Issue> {
    let read = |name: &str| -> Option<i32> {
        std::fs::read_to_string(dir.join(name))
            .ok()?
            .trim()
            .parse()
            .ok()
    };
    let deadline = Instant::now() + limit;
    loop {
        // Look for the process first: one that just ended has already written its status.
        let pid = read("pid");
        let closed = pid.is_some_and(|pid| unsafe { libc::kill(pid, 0) } != 0);
        match read("status") {
            Some(0) => return Ok(()),
            Some(_) => return Err(not_finished()),
            None if closed => return Err(not_finished()),
            None => {}
        }
        let cancelled = owner.strong_count() == 0;
        if cancelled || Instant::now() >= deadline {
            if let Some(pid) = pid {
                // Terminal's shell gives the script a process group of its own.
                unsafe {
                    let group = libc::getpgid(pid);
                    if group > 1 && group != libc::getpgrp() {
                        libc::kill(-group, libc::SIGTERM);
                    }
                }
            }
            return Err(if cancelled {
                not_finished()
            } else {
                took_too_long()
            });
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Reads the limits with the login Claude Code keeps on this computer.
#[cfg(not(target_os = "macos"))]
fn read_limits(home: &Path, _owner: &Weak<()>) -> ClaudeRead {
    read_claude(home, now_unix_secs(), local_utc_offset_secs())
}

/// On macOS the login is in the Keychain. The file other systems use is only there when
/// Claude Code could not write to the Keychain.
#[cfg(target_os = "macos")]
fn read_limits(home: &Path, owner: &Weak<()>) -> ClaudeRead {
    let (now, offset) = (now_unix_secs(), local_utc_offset_secs());
    let keychain = keychain_login(owner);
    if let Ok(Some(login)) = &keychain {
        let read = read_claude_login(login, now, offset);
        if read != ClaudeRead::SignIn {
            return read;
        }
    }
    match read_claude(home, now, offset) {
        ClaudeRead::SignIn if keychain.is_err() => {
            ClaudeRead::Failed("Libere o login do Claude nas Chaves do Mac".into())
        }
        read => read,
    }
}

/// The saved login, or `None` when Claude Code never signed in. Claude Code writes the item with
/// this same system tool, so macOS lets the tool read it back without asking the user.
#[cfg(target_os = "macos")]
fn keychain_login(owner: &Weak<()>) -> Result<Option<String>, ()> {
    const ITEM_NOT_FOUND: i32 = 44;
    let user = std::env::var("USER").unwrap_or_default();
    let mut args = vec![
        "find-generic-password",
        "-w",
        "-s",
        "Claude Code-credentials",
    ];
    if !user.is_empty() {
        args.extend(["-a", &user]);
    }
    match run(Path::new("/usr/bin/security"), &args, 60, owner, None) {
        Ok((status, login)) if status.success() => Ok(Some(keychain_text(login))),
        Ok((status, _)) if status.code() == Some(ITEM_NOT_FOUND) => Ok(None),
        _ => Err(()),
    }
}

/// `security` prints a value that has more than plain ASCII as bare hexadecimal digits.
#[cfg(any(target_os = "macos", test))]
fn keychain_text(printed: String) -> String {
    let digits = printed.trim_end();
    let byte = |i| u8::from_str_radix(digits.get(i..i + 2)?, 16).ok();
    (0..digits.len())
        .step_by(2)
        .map(byte)
        .collect::<Option<Vec<u8>>>()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or(printed)
}

pub fn collect(
    action: Action,
    owner: &Weak<()>,
    progress: &Arc<Progress>,
) -> Result<ProviderUsage, Issue> {
    if action == Action::Login {
        progress.set(Step::Login);
        sign_in(&find_cli().ok_or_else(not_installed)?, owner)?;
    }
    progress.set(Step::Usage);
    let home =
        user_home_dir().ok_or_else(|| Issue::Retry("Diretório do usuário indisponível".into()))?;
    match read_limits(&home, owner) {
        ClaudeRead::Usage(usage) => Ok(usage),
        ClaudeRead::Failed(note) => Err(Issue::Retry(note)),
        ClaudeRead::SignIn => Err(sign_in_issue(owner)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_claude_ai_plan_counts_as_the_right_account() {
        let plan = r#"{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty"}"#;
        assert!(!signed_in_elsewhere(plan));
        assert!(signed_in_elsewhere(
            r#"{"loggedIn":true,"authMethod":"api_key","apiProvider":"firstParty"}"#
        ));
        assert!(signed_in_elsewhere(
            r#"{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"bedrock"}"#
        ));
        // Nobody signed in, or an answer the app does not understand: offer the login.
        assert!(!signed_in_elsewhere(r#"{"loggedIn":false}"#));
        assert!(!signed_in_elsewhere("Not logged in"));
    }

    #[test]
    fn keychain_values_are_read_as_text_or_hexadecimal() {
        assert_eq!(keychain_text("{\"a\":1}\n".into()), "{\"a\":1}\n");
        assert_eq!(
            keychain_text("7b2261223a22c3a3227d\n".into()),
            "{\"a\":\"ã\"}"
        );
        assert_eq!(keychain_text(String::new()), "");
    }

    /// Runs the login script with a fake CLI, as Terminal would, and follows it.
    #[cfg(unix)]
    fn terminal_login(name: &str, fake_cli: &str, owner: Arc<()>) -> (Result<(), Issue>, String) {
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::process::CommandExt;
        // A space and a quote, as in "/Users/ana/João's Mac/claude".
        let dir = std::env::temp_dir().join(format!("tokenkitty's {name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cli = dir.join("fake claude");
        std::fs::write(&cli, format!("#!/bin/sh\necho \"$@\" > args\n{fake_cli}\n")).unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut terminal = std::process::Command::new("/bin/sh")
            .args(["-c", &login_script(&cli, &dir)])
            .process_group(0)
            .spawn()
            .unwrap();
        while !dir.join("args").is_file() {
            std::thread::sleep(Duration::from_millis(5));
        }
        let weak = Arc::downgrade(&owner);
        // Cancelled right away when the caller asks for a CLI that never ends.
        let owner = (!fake_cli.contains("sleep")).then_some(owner);
        let result = wait_for_login(&dir, &weak, Duration::from_secs(20));
        drop(owner);
        terminal.wait().unwrap();
        let args = std::fs::read_to_string(dir.join("args")).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        (result, args)
    }

    #[cfg(unix)]
    #[test]
    fn terminal_login_follows_the_cli_to_its_end() {
        let owner = || Arc::new(());
        let (result, args) = terminal_login("done", "exit 0", owner());
        assert_eq!(result, Ok(()));
        assert_eq!(args, "auth login --claudeai\n");
        assert_eq!(
            terminal_login("failed", "exit 1", owner()).0,
            Err(not_finished())
        );
        // Cancelling stops the script, else this would wait for the whole sleep.
        let started = Instant::now();
        assert_eq!(
            terminal_login("cancelled", "sleep 30", owner()).0,
            Err(not_finished())
        );
        assert!(started.elapsed() < Duration::from_secs(20));
    }
}
