//! Use the official Codex CLI only. Login and its credentials stay with Codex:
//! TokenKitty never reads `auth.json`, it asks the CLI for the account's limits.
use crate::agy::{Action, Issue, Progress, Step, Stop, run};
use crate::cli;
use crate::collectors::{
    CodexRateLimits, codex_usage, collect_local, local_utc_offset_secs, now_unix_secs,
};
use serde::Deserialize;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use tokenkitty_core::usage::{Provider, ProviderUsage};

const LOGIN_SECONDS: u64 = 180;
const READ_SECONDS: u64 = 20;
const READ_ID: i64 = 2;

fn failed() -> Issue {
    Issue::Retry(
        "Não foi possível consultar os limites do Codex. Verifique a conexão e tente novamente."
            .into(),
    )
}

fn api_key() -> Issue {
    Issue::Retry(
        concat!(
            "O Codex deste ",
            computer!(),
            " entrou com uma chave de API, e os limites de uso só existem em contas ChatGPT. Num terminal, rode codex logout e depois codex login, e tente novamente."
        )
        .into(),
    )
}

/// npm packages that carry the native CLI, with the folder each one uses.
#[cfg(windows)]
const VENDORS: [(&str, &str); 2] = [
    ("codex-win32-x64", "x86_64-pc-windows-msvc"),
    ("codex-win32-arm64", "aarch64-pc-windows-msvc"),
];

/// The native `codex.exe`. npm only puts `codex.cmd` on PATH, and a script shim can be
/// neither started without a console nor stopped cleanly on a timeout.
#[cfg(windows)]
fn find_cli() -> Option<PathBuf> {
    let path: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|d| d.is_absolute())
        .collect();
    let npm = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("npm"));
    let installed = path.iter().map(|d| d.join("codex.exe"));
    let from_npm = path.iter().cloned().chain(npm).flat_map(|dir| {
        let scope = dir.join("node_modules").join("@openai");
        VENDORS.into_iter().flat_map(move |(package, triple)| {
            let bin = Path::new(package)
                .join("vendor")
                .join(triple)
                .join("bin")
                .join("codex.exe");
            [
                scope
                    .join("codex")
                    .join("node_modules")
                    .join("@openai")
                    .join(&bin),
                scope.join(bin),
            ]
        })
    });
    installed.chain(from_npm).find(|p| p.is_file())
}

/// The CLI the user installed, else the one the Codex app for macOS carries.
#[cfg(not(windows))]
fn find_cli() -> Option<PathBuf> {
    let app = PathBuf::from("/Applications/Codex.app/Contents/Resources/codex");
    cli::find("codex").or_else(|| app.is_file().then_some(app))
}

/// What a connection is doing, in the Codex words of the setup window.
pub fn step_text(step: Step) -> String {
    match step {
        Step::Find => concat!("Procurando o Codex CLI neste ", computer!(), "…").into(),
        Step::Login => "Entrando… Conclua o login com sua conta ChatGPT no navegador. O gato vai buscar seus limites automaticamente.".into(),
        other => other.text(),
    }
}

#[derive(Debug)]
enum Reply {
    Usage(ProviderUsage),
    Login,
    ApiKey,
    Failed,
}

#[derive(Deserialize)]
struct Message {
    id: Option<serde_json::Value>,
    result: Option<serde_json::Value>,
    error: Option<ErrorBody>,
}

#[derive(Deserialize)]
struct ErrorBody {
    message: Option<String>,
}

#[derive(Deserialize)]
struct LimitsResult {
    #[serde(rename = "rateLimits")]
    rate_limits: Option<CodexRateLimits>,
}

/// The answer to `account/rateLimits/read`, or `None` for any other line the server sends.
fn reply(line: &str, now_unix: i64, offset_secs: i64) -> Option<Reply> {
    let message: Message = serde_json::from_str(line).ok()?;
    if message.id.and_then(|id| id.as_i64()) != Some(READ_ID) {
        return None;
    }
    if let Some(error) = message.error {
        let text = error.message.unwrap_or_default().to_ascii_lowercase();
        return Some(if text.contains("chatgpt authentication required") {
            Reply::ApiKey
        } else if text.contains("authentication required") {
            Reply::Login
        } else {
            Reply::Failed
        });
    }
    let usage = message
        .result
        .and_then(|r| serde_json::from_value::<LimitsResult>(r).ok())
        .and_then(|r| r.rate_limits)
        .and_then(|rl| codex_usage(rl, now_unix, offset_secs));
    Some(usage.map_or(Reply::Failed, Reply::Usage))
}

/// Asks the CLI's app server for the live limits over stdin/stdout, then stops it.
fn read_limits(exe: &Path, owner: &Weak<()>) -> Result<Reply, Stop> {
    if owner.upgrade().is_none() {
        return Err(Stop::Cancelled);
    }
    let mut child = cli::command(exe)
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Stop::Spawn)?;
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let requests = [
        serde_json::json!({
            "id": 1,
            "method": "initialize",
            "params": {"clientInfo": {
                "name": "tokenkitty",
                "title": "TokenKitty",
                "version": env!("CARGO_PKG_VERSION"),
            }},
        }),
        serde_json::json!({"method": "initialized"}),
        serde_json::json!({"id": READ_ID, "method": "account/rateLimits/read"}),
    ]
    .map(|r| format!("{r}\n"))
    .concat();
    let sent = child
        .stdin
        .as_mut()
        .is_some_and(|stdin| stdin.write_all(requests.as_bytes()).is_ok() && stdin.flush().is_ok());
    let deadline = Instant::now() + Duration::from_secs(READ_SECONDS);
    let result = loop {
        if !sent {
            break Err(Stop::Spawn);
        }
        if owner.strong_count() == 0 {
            break Err(Stop::Cancelled);
        }
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            break Err(Stop::Timeout);
        };
        match rx.recv_timeout(left.min(Duration::from_millis(100))) {
            Ok(line) => {
                if let Some(reply) = reply(&line, now_unix_secs(), local_utc_offset_secs()) {
                    break Ok(reply);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            // The server quit without answering, e.g. a CLI without the app server.
            Err(RecvTimeoutError::Disconnected) => break Ok(Reply::Failed),
        }
    };
    cli::stop(&mut child);
    result
}

/// What `codex login status` says about the account, when that explains a failed read.
fn login_issue(code: Option<i32>, output: &str) -> Option<Issue> {
    let text = output.to_ascii_lowercase();
    if text.contains("api key") {
        Some(api_key())
    } else if code == Some(1) || text.contains("not logged in") {
        Some(Issue::Login)
    } else {
        None
    }
}

/// Limits from a session this computer ran in the last hours, marked as not live.
fn local() -> Option<ProviderUsage> {
    let usage = collect_local(Provider::Codex);
    (!usage.metrics.is_empty()).then_some(usage)
}

pub fn collect(
    action: Action,
    owner: &Weak<()>,
    progress: &Arc<Progress>,
) -> Result<ProviderUsage, Issue> {
    // TokenKitty never installs Codex. `Install` only looks for the CLI again.
    progress.set(Step::Find);
    let Some(cli) = find_cli() else {
        return local().ok_or(Issue::Install);
    };
    if action == Action::Login {
        progress.set(Step::Login);
        match run(&cli, &["login"], LOGIN_SECONDS, owner, None) {
            Ok((status, _)) if status.success() => {}
            Ok(_) => {
                return Err(Issue::Retry(
                    "O login no Codex não foi concluído. Tente novamente.".into(),
                ));
            }
            Err(Stop::Timeout) => {
                return Err(Issue::Retry(
                    "O login não foi concluído em 3 minutos. Tente novamente.".into(),
                ));
            }
            Err(Stop::Spawn) => {
                return Err(Issue::Retry(
                    "Não foi possível abrir o Codex CLI. Reinstale e tente novamente.".into(),
                ));
            }
            Err(Stop::Cancelled) => return Err(failed()),
        }
    }

    progress.set(Step::Usage);
    match read_limits(&cli, owner) {
        Ok(Reply::Usage(usage)) => return Ok(usage),
        Ok(Reply::Login) => return Err(Issue::Login),
        Ok(Reply::ApiKey) => return Err(api_key()),
        Err(Stop::Cancelled) => return Err(failed()),
        Ok(Reply::Failed) | Err(_) => {}
    }
    // Older CLIs may lack the read. Their login status still explains an account problem.
    if let Ok((status, output)) = run(&cli, &["login", "status"], 15, owner, None)
        && let Some(issue) = login_issue(status.code(), &output)
    {
        return Err(issue);
    }
    local().ok_or_else(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_797_170_000;

    #[test]
    fn reads_live_limits_from_the_cli_reply() {
        let line = r#"{"id":2,"result":{"rateLimits":{"limitId":"codex","primary":{"usedPercent":41,"windowDurationMins":300,"resetsAt":1797181424},"secondary":{"usedPercent":72,"windowDurationMins":10080,"resetsAt":1797715786},"credits":null,"planType":"pro"},"rateLimitsByLimitId":null}}"#;
        let Some(Reply::Usage(usage)) = reply(line, NOW, -3 * 3600) else {
            panic!("no usage");
        };
        assert_eq!(usage.plan.as_deref(), Some("Pro"));
        assert_eq!(usage.metrics[0].label, "Sessão de 5 horas");
        assert_eq!(usage.metrics[0].rounded_percent(usage.provider), 41);
        assert_eq!(usage.metrics[1].label, "Semanal");
        assert_eq!(usage.metrics[1].rounded_percent(usage.provider), 72);
        assert_eq!(usage.status_note, None);
    }

    #[test]
    fn account_errors_say_what_the_user_must_do() {
        let error = |message: &str| {
            reply(
                &format!(r#"{{"error":{{"code":-32600,"message":"{message}"}},"id":2}}"#),
                NOW,
                0,
            )
        };
        assert!(matches!(
            error("codex account authentication required to read rate limits"),
            Some(Reply::Login)
        ));
        assert!(matches!(
            error("chatgpt authentication required to read rate limits"),
            Some(Reply::ApiKey)
        ));
        assert!(matches!(error("upstream timeout"), Some(Reply::Failed)));
    }

    #[test]
    fn other_server_messages_are_not_the_answer() {
        assert!(reply(r#"{"id":1,"result":{"userAgent":"x"}}"#, NOW, 0).is_none());
        assert!(reply(r#"{"method":"remoteControl/status/changed"}"#, NOW, 0).is_none());
        assert!(reply("not json", NOW, 0).is_none());
        // An answer in a shape this version does not know must not hang the read.
        assert!(matches!(
            reply(r#"{"id":2,"result":{"rateLimits":"later"}}"#, NOW, 0),
            Some(Reply::Failed)
        ));
    }

    #[test]
    fn login_status_explains_the_account() {
        assert_eq!(login_issue(Some(1), "Not logged in\n"), Some(Issue::Login));
        assert_eq!(
            login_issue(Some(0), "API key configured - sk-test***\n"),
            Some(api_key())
        );
        assert_eq!(login_issue(Some(0), "Logged in using ChatGPT\n"), None);
    }

    #[test]
    fn progress_names_codex() {
        assert!(step_text(Step::Find).contains("Codex CLI"));
        assert!(step_text(Step::Login).contains("ChatGPT"));
        assert_eq!(step_text(Step::Usage), Step::Usage.text());
    }
}
