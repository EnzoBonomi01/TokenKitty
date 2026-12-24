//! Use the official CLI only. Authentication and its credentials stay with Antigravity.
use crate::cli;
use crate::collectors::{local_utc_offset_secs, now_unix_secs, parse_antigravity_cli_json};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
#[cfg(not(windows))]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tokenkitty_core::usage::ProviderUsage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Read,
    Install,
    Login,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    Install,
    Login,
    /// Signed in with an account whose plan limits the provider does not expose
    /// (an API key, for example). Signing in with the plan account fixes it.
    OtherAccount,
    Retry(String),
}

fn failed() -> Issue {
    Issue::Retry(
        "Não foi possível consultar os limites. Verifique a conexão e tente novamente.".into(),
    )
}

#[cfg(windows)]
fn find_cli() -> Option<PathBuf> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    [
        local.join("TokenKitty/bin/agy.exe"),
        local.join("agy/bin/agy.exe"),
    ]
    .into_iter()
    .chain(
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .filter(|d| d.is_absolute())
            .map(|d| d.join("agy.exe")),
    )
    .find(|p| p.is_file())
}

/// Where the copy TokenKitty installs lives, apart from the user's own CLI.
#[cfg(not(windows))]
fn private_dir() -> PathBuf {
    crate::collectors::app_data_dir().join("bin")
}

#[cfg(not(windows))]
fn find_cli() -> Option<PathBuf> {
    let private = private_dir().join("agy");
    if private.is_file() {
        Some(private)
    } else {
        cli::find("agy")
    }
}

/// What a connection is doing right now. The worker writes it, the setup window reads it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Find,
    Manifest,
    Download {
        done: u64,
        total: u64,
    },
    Verify,
    Save,
    Version,
    Login,
    Usage,
}

const MB: u64 = 1024 * 1024;

fn megabytes(done: u64, total: u64) -> String {
    let done = done / MB;
    if total > 0 {
        format!("{done} de {} MB", total.div_ceil(MB))
    } else {
        format!("{done} MB")
    }
}

impl Step {
    pub fn text(self) -> String {
        match self {
            Self::Find => concat!("Procurando o Antigravity CLI neste ", computer!(), "…").into(),
            Self::Manifest => "Buscando a versão mais recente do Antigravity CLI no Google…".into(),
            Self::Download { done, total } if total > 0 => format!(
                "Baixando o Antigravity CLI: {} ({}%).",
                megabytes(done, total),
                (done * 100 / total).min(100)
            ),
            Self::Download { done, total } => {
                format!("Baixando o Antigravity CLI: {}.", megabytes(done, total))
            }
            Self::Verify => "Verificando a integridade do download…".into(),
            Self::Save => "Salvando o Antigravity CLI na pasta do TokenKitty…".into(),
            Self::Version => "Conferindo a versão do Antigravity CLI…".into(),
            Self::Login => "Entrando… Conclua o login no navegador. O gato vai buscar seus limites automaticamente.".into(),
            Self::Usage => {
                concat!("Consultando os limites da conta ativa neste ", computer!(), "…").into()
            }
        }
    }

    // Reads one line the installer prints: `stage <name>`, `size <bytes>` or `got <bytes>`.
    fn after(self, line: &str) -> Self {
        let line = line.trim();
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        let total = match self {
            Self::Download { total, .. } => total,
            _ => 0,
        };
        match (key, value.parse::<i64>()) {
            ("stage", _) => match value {
                "manifest" => Self::Manifest,
                "download" => Self::Download { done: 0, total: 0 },
                "verify" => Self::Verify,
                "save" => Self::Save,
                _ => self,
            },
            // WebResponse.ContentLength is -1 when the server does not send it.
            ("size", Ok(n)) => Self::Download {
                done: 0,
                total: n.max(0) as u64,
            },
            ("got", Ok(n)) => Self::Download {
                done: n.max(0) as u64,
                total,
            },
            _ => self,
        }
    }
}

#[derive(Debug, Default)]
pub struct Progress(Mutex<Step>);

impl Progress {
    pub fn get(&self) -> Step {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set(&self, step: Step) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = step;
    }

    fn advance(&self, line: &str) {
        let mut step = self.0.lock().unwrap_or_else(|e| e.into_inner());
        *step = step.after(line);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    Spawn,
    Timeout,
    Cancelled,
}

// 287 MB at ~340 KB/s (measured on a real connection) takes about 14 minutes.
const INSTALL_SECONDS: u64 = 15 * 60;

fn install_failed(step: Step, stop: Option<Stop>) -> Issue {
    let timeout = stop == Some(Stop::Timeout);
    Issue::Retry(match step {
        _ if stop == Some(Stop::Spawn) => if cfg!(windows) {
            "Não foi possível abrir o PowerShell para instalar o Antigravity CLI."
        } else {
            "Não foi possível abrir o shell do sistema para instalar o Antigravity CLI."
        }
        .into(),
        Step::Find | Step::Manifest if timeout => "O Google não respondeu ao buscar a versão do Antigravity CLI. Verifique a conexão e tente novamente.".into(),
        Step::Find | Step::Manifest => "Não foi possível consultar a versão do Antigravity CLI no Google. Verifique a conexão e tente novamente.".into(),
        Step::Download { done, total } if timeout => format!(
            "O download não terminou no tempo limite de {} minutos e parou em {}. Tente novamente com uma conexão mais rápida.",
            INSTALL_SECONDS / 60,
            megabytes(done, total)
        ),
        Step::Download { done, total } => format!(
            "O download do Antigravity CLI falhou em {}. Verifique a conexão e tente novamente.",
            megabytes(done, total)
        ),
        Step::Verify => "O arquivo baixado não passou na verificação de integridade e foi descartado. Tente novamente.".into(),
        Step::Save => "Não foi possível gravar o Antigravity CLI na pasta do TokenKitty. Verifique a permissão de escrita e tente novamente.".into(),
        _ => "Não foi possível instalar o Antigravity CLI. Tente novamente.".into(),
    })
}

// The CLI was found but a command did not finish. Cancelled jobs are discarded anyway.
fn stopped(step: Step, stop: Stop) -> Issue {
    match (stop, step) {
        (Stop::Cancelled, _) => failed(),
        (Stop::Spawn, _) => Issue::Retry(
            "Não foi possível abrir o Antigravity CLI. Reinstale e tente novamente.".into(),
        ),
        (Stop::Timeout, Step::Login) => {
            Issue::Retry("O login não foi concluído em 3 minutos. Tente novamente.".into())
        }
        (Stop::Timeout, Step::Usage) => Issue::Retry(
            "O Antigravity CLI demorou demais para informar os limites. Tente novamente.".into(),
        ),
        (Stop::Timeout, _) => {
            Issue::Retry("O Antigravity CLI não respondeu. Tente novamente.".into())
        }
    }
}

// Closing the connection dialog drops the owner. Never leave a login blocking the UI
// or the three-minute refresh loop. Drain pipes concurrently so larger replies work.
// With `progress`, each stdout line advances it while the command still runs.
pub(crate) fn run(
    exe: &Path,
    args: &[&str],
    seconds: u64,
    owner: &Weak<()>,
    progress: Option<&Arc<Progress>>,
) -> Result<(ExitStatus, String), Stop> {
    if owner.upgrade().is_none() {
        return Err(Stop::Cancelled);
    }
    let mut child = cli::command(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| Stop::Spawn)?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let read = |pipe: Box<dyn Read + Send>, progress: Option<Arc<Progress>>| {
        std::thread::spawn(move || {
            let mut reader = BufReader::new(pipe.take(1024 * 1024));
            let mut text = String::new();
            let mut line = vec![];
            while reader.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                let chunk = String::from_utf8_lossy(&line);
                if let Some(progress) = &progress {
                    progress.advance(&chunk);
                }
                text.push_str(&chunk);
                line.clear();
            }
            text
        })
    };
    let out = read(Box::new(stdout), progress.cloned());
    let err = read(Box::new(stderr), None);
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let output = out.join().unwrap_or_default();
                let error = err.join().unwrap_or_default();
                return Ok((
                    status,
                    if output.trim().is_empty() {
                        error
                    } else {
                        output
                    },
                ));
            }
            Ok(None) if Instant::now() < deadline && owner.strong_count() > 0 => {
                std::thread::sleep(Duration::from_millis(100));
            }
            waited => {
                cli::stop(&mut child);
                // Terminating PowerShell also skips the installer's finally block.
                #[cfg(windows)]
                if args.contains(&"-Command")
                    && let Some(local) = std::env::var_os("LOCALAPPDATA")
                {
                    let tmp =
                        PathBuf::from(local).join(format!("TokenKitty/bin/agy-{}.tmp", child.id()));
                    let _ = std::fs::remove_file(tmp);
                }
                return Err(match waited {
                    Ok(None) if owner.strong_count() > 0 => Stop::Timeout,
                    Ok(None) => Stop::Cancelled,
                    _ => Stop::Spawn,
                });
            }
        }
    }
}

fn version(s: &str) -> Option<(u32, u32, u32)> {
    s.split_whitespace().find_map(|word| {
        let mut parts = word.trim_start_matches('v').split('.');
        Some((
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
        ))
    })
}

fn usage_error(response: &str, can_login: bool) -> Issue {
    let s = response.to_ascii_lowercase();
    if s.contains("api key") || s.contains("api_key") {
        return Issue::Retry("As cotas do plano exigem uma conta Google no Antigravity. Desative o modo chave de API e tente novamente.".into());
    }
    if [
        "authentication required",
        "not signed in",
        "not logged in",
        "unauthenticated",
        "please log in",
        "please sign in",
        "login required",
        "invalid_grant",
    ]
    .iter()
    .any(|m| s.contains(m))
    {
        return if can_login {
            Issue::Login
        } else {
            Issue::Install
        };
    }
    failed()
}

/// Downloads the official CLI from Google. The script reports each step on stdout.
#[cfg(windows)]
fn install(owner: &Weak<()>, progress: &Arc<Progress>) -> Result<(ExitStatus, String), Stop> {
    let shell = PathBuf::from(std::env::var_os("SystemRoot").ok_or(Stop::Spawn)?)
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    run(
        &shell,
        &[
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("install-agy.ps1"),
        ],
        INSTALL_SECONDS,
        owner,
        Some(progress),
    )
}

/// Downloads the official CLI from Google. The script reports each step on stdout.
#[cfg(not(windows))]
fn install(owner: &Weak<()>, progress: &Arc<Progress>) -> Result<(ExitStatus, String), Stop> {
    static RUNS: AtomicU64 = AtomicU64::new(0);
    let run_id = RUNS.fetch_add(1, Ordering::Relaxed);
    let dir = private_dir();
    // Unique, because a cancelled install may still be stopping when the next one starts.
    let staging = dir.join(format!("agy-{}-{run_id}.tmp", std::process::id()));
    let target = dir.join("agy");
    let result = run(
        Path::new("/bin/sh"),
        &[
            "-c",
            include_str!("install-agy.sh"),
            "install-agy",
            &staging.to_string_lossy(),
            &target.to_string_lossy(),
        ],
        INSTALL_SECONDS,
        owner,
        Some(progress),
    );
    // The script never gets to clean up when it is stopped, so do it here for every outcome.
    let _ = std::fs::remove_dir_all(staging);
    result
}

pub fn collect(
    action: Action,
    owner: &Weak<()>,
    progress: &Arc<Progress>,
) -> Result<ProviderUsage, Issue> {
    if action == Action::Install {
        progress.set(Step::Manifest);
        match install(owner, progress) {
            Ok((status, _)) if status.success() => {}
            Ok(_) => return Err(install_failed(progress.get(), None)),
            Err(Stop::Cancelled) => return Err(failed()),
            Err(stop) => return Err(install_failed(progress.get(), Some(stop))),
        }
    }
    // Right after installing, a missing or broken CLI must not offer the same install again.
    let missing = || {
        if action == Action::Install {
            Issue::Retry(
                concat!(
                    "O Antigravity CLI foi baixado, mas não abriu neste ",
                    computer!(),
                    ". Tente novamente."
                )
                .into(),
            )
        } else {
            Issue::Install
        }
    };
    progress.set(Step::Find);
    let cli = find_cli().ok_or_else(missing)?;
    progress.set(Step::Version);
    let (status, output) =
        run(&cli, &["--version"], 8, owner, None).map_err(|stop| stopped(Step::Version, stop))?;
    if !status.success() {
        return Err(missing());
    }
    let v = version(&output).ok_or_else(missing)?;
    if v < (1, 5, 22) {
        return Err(missing());
    }
    let can_login = v >= (1, 5, 28);
    if action == Action::Login {
        if !can_login {
            return Err(Issue::Install);
        }
        progress.set(Step::Login);
        match run(&cli, &["login"], 180, owner, None) {
            Ok((status, _)) if status.success() => {}
            Ok(_) => {
                return Err(Issue::Retry(
                    "O login no Antigravity não foi concluído. Tente novamente.".into(),
                ));
            }
            Err(stop) => return Err(stopped(Step::Login, stop)),
        }
    }

    progress.set(Step::Usage);
    let (status, output) = run(&cli, &["usage", "--json"], 20, owner, None)
        .map_err(|stop| stopped(Step::Usage, stop))?;
    if status.success()
        && let Ok(usage) =
            parse_antigravity_cli_json(&output, now_unix_secs(), local_utc_offset_secs())
    {
        return Ok(usage);
    }
    let issue = usage_error(&output, can_login);
    if can_login
        && issue == failed()
        && !status.success()
        && let Ok((status, _)) = run(&cli, &["login", "--status"], 8, owner, None)
        && status.code() == Some(1)
    {
        return Err(Issue::Login);
    }
    Err(issue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_login_on_an_auth_error_with_browser_login_support() {
        assert_eq!(version("agy v1.5.30\n"), Some((1, 5, 30)));
        assert_eq!(usage_error("authentication required", true), Issue::Login);
        assert_eq!(
            usage_error("authentication required", false),
            Issue::Install
        );
        assert!(matches!(
            usage_error("connection failed", true),
            Issue::Retry(_)
        ));
        assert!(matches!(
            usage_error("Gemini API key", true),
            Issue::Retry(_)
        ));
    }

    #[test]
    fn installer_output_drives_visible_download_progress() {
        let progress = Progress::default();
        progress.set(Step::Manifest);
        assert!(progress.get().text().contains("Buscando a versão"));
        for line in [
            "stage download\r\n",
            "size 314572800\r\n",
            "got 100663296\r\n",
        ] {
            progress.advance(line);
        }
        assert_eq!(
            progress.get(),
            Step::Download {
                done: 96 * MB,
                total: 300 * MB
            }
        );
        assert_eq!(
            progress.get().text(),
            "Baixando o Antigravity CLI: 96 de 300 MB (32%)."
        );
        progress.advance("not a progress line\n");
        progress.advance("stage verify\n");
        assert_eq!(progress.get(), Step::Verify);

        // Servers without Content-Length report -1.
        progress.advance("size -1\n");
        progress.advance("got 5242880\n");
        assert_eq!(progress.get().text(), "Baixando o Antigravity CLI: 5 MB.");
    }

    #[test]
    fn each_install_step_explains_its_own_failure() {
        let text = |issue: Issue| match issue {
            Issue::Retry(text) => text,
            other => panic!("{other:?}"),
        };
        let partial = Step::Download {
            done: 96 * MB,
            total: 300 * MB,
        };
        assert!(text(install_failed(Step::Manifest, None)).contains("versão"));
        assert!(
            text(install_failed(partial, Some(Stop::Timeout)))
                .contains("não terminou no tempo limite de 15 minutos e parou em 96 de 300 MB")
        );
        assert!(text(install_failed(partial, None)).contains("falhou em 96 de 300 MB"));
        assert!(text(install_failed(Step::Verify, None)).contains("integridade"));
        assert!(text(install_failed(Step::Save, None)).contains("permissão"));
        assert!(
            text(install_failed(partial, Some(Stop::Spawn)))
                .contains("para instalar o Antigravity CLI")
        );
        assert!(text(stopped(Step::Login, Stop::Timeout)).contains("3 minutos"));
        assert!(text(stopped(Step::Usage, Stop::Timeout)).contains("demorou"));
    }
}
