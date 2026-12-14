//! Use the official Claude Code CLI only. Login and its credentials stay with Claude Code.
use crate::agy::{Action, Issue, Progress, Step, run};
use crate::collectors::{
    ClaudeRead, local_utc_offset_secs, now_unix_secs, read_claude, user_home_dir,
};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use tokenkitty_core::usage::ProviderUsage;

const LOGIN_SECONDS: u64 = 180;
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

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

fn not_installed() -> Issue {
    Issue::Retry(
        "O gato lê os limites pelo Claude Code, que não foi encontrado neste PC. Instale o Claude Code e tente novamente.".into(),
    )
}

fn not_finished() -> Issue {
    Issue::Retry("O login no Claude não foi concluído. Tente novamente.".into())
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
fn sign_in(cli: &Path, owner: &Weak<()>) -> Result<(), Issue> {
    if owner.upgrade().is_none() {
        return Err(not_finished());
    }
    let mut child = Command::new(cli)
        .args(["auth", "login", "--claudeai"])
        .current_dir(std::env::temp_dir())
        .creation_flags(CREATE_NEW_CONSOLE)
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
                    Ok(None) if owner.strong_count() > 0 => Issue::Retry(
                        "O login não foi concluído em 3 minutos. Tente novamente.".into(),
                    ),
                    _ => not_finished(),
                });
            }
        }
    }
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
    match read_claude(&home, now_unix_secs(), local_utc_offset_secs()) {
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
}
