use crate::agy::{self, Action, Issue, Progress, Step};
use crate::codex;
use crate::collectors::{
    antigravity_snapshot_path, app_data_dir, collect_local, now_unix_secs, user_home_dir,
};
use std::path::Path;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokenkitty_core::config::{AntigravityMode, AppConfig, Providers};
use tokenkitty_core::usage::{Provider, ProviderUsage, UsageSnapshot};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum Page {
    #[default]
    List,
    Working(Provider, Action),
    /// The action "Tentar novamente" runs: only the step that failed, never a finished download.
    Prompt(Provider, Issue, Action),
    SaveFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Started from the setup window. Its result drives the page.
    Connect,
    /// The three-minute read of a connected provider.
    Refresh,
    /// A silent read of a provider nobody connected yet. Success connects it, failure is ignored.
    Detect,
}

struct Job {
    provider: Provider,
    kind: Kind,
    owner: Arc<()>,
    progress: Arc<Progress>,
    handle: JoinHandle<Result<ProviderUsage, Issue>>,
}

#[derive(Default)]
pub struct Monitor {
    pub page: Page,
    jobs: Vec<Job>,
    /// Workers whose job is gone, with how long quitting may wait for each to clean up.
    stopping: Vec<(Duration, JoinHandle<Result<ProviderUsage, Issue>>)>,
}

// Preserve existing collectors on upgrade. Everything else is found by detection.
pub fn initial_settings(upgrade: bool) -> Providers {
    initial_settings_for(
        upgrade,
        user_home_dir().as_deref(),
        &antigravity_snapshot_path(),
    )
}

pub fn initial_settings_for(
    upgrade: bool,
    home: Option<&Path>,
    antigravity_snapshot: &Path,
) -> Providers {
    Providers {
        claude: upgrade && home.is_some_and(|h| h.join(".claude/.credentials.json").is_file()),
        codex: upgrade && home.is_some_and(|h| h.join(".codex/sessions").is_dir()),
        antigravity: if upgrade && antigravity_snapshot.is_file() {
            AntigravityMode::Manual
        } else {
            AntigravityMode::Off
        },
        ..Default::default()
    }
}

// Connected providers refresh. The rest are looked for, unless the user disconnected them.
fn background_kind(providers: Providers, provider: Provider) -> Option<Kind> {
    if providers.enabled(provider) {
        Some(Kind::Refresh)
    } else if providers.declined(provider) {
        None
    } else {
        Some(Kind::Detect)
    }
}

pub fn save_selection(
    config: &mut AppConfig,
    path: &Path,
    providers: Providers,
) -> std::io::Result<()> {
    let mut next = config.clone();
    next.providers = Some(providers);
    next.save_to(path)?;
    *config = next;
    Ok(())
}

/// Turns on the imported Antigravity quota from the command line.
pub fn enable_import(had_snapshot: bool) -> std::io::Result<()> {
    let path = app_data_dir().join("config.json");
    let mut config = AppConfig::load_from(&path);
    let mut settings = config
        .providers
        .unwrap_or_else(|| initial_settings(path.is_file() || had_snapshot));
    settings.antigravity = AntigravityMode::Manual;
    save_selection(&mut config, &path, settings)
}

fn update(snapshot: &mut UsageSnapshot, usage: ProviderUsage) {
    let previous = snapshot
        .providers
        .iter_mut()
        .find(|u| u.provider == usage.provider);
    match previous {
        Some(old) if usage.metrics.is_empty() && !old.metrics.is_empty() => {
            old.status_note = Some("Dados desatualizados · verifique a conexão".into());
        }
        Some(old) => *old = usage,
        None => {
            snapshot.providers.push(usage);
            snapshot.providers.sort_by_key(|u| u.provider as u8);
        }
    }
}

impl Monitor {
    /// A background read (refresh or detection) is running for this provider.
    pub fn is_refreshing(&self, provider: Provider) -> bool {
        self.jobs
            .iter()
            .any(|job| job.provider == provider && job.kind != Kind::Connect)
    }

    pub fn detecting(&self) -> bool {
        self.jobs.iter().any(|job| job.kind == Kind::Detect)
    }

    /// What the connection on the current page is doing, while it runs.
    pub fn progress(&self) -> Option<String> {
        let Page::Working(provider, _) = self.page else {
            return None;
        };
        self.jobs
            .iter()
            .find(|job| job.provider == provider && job.kind == Kind::Connect)
            .map(|job| match provider {
                Provider::Codex => codex::step_text(job.progress.get()),
                _ => job.progress.get().text(),
            })
    }

    pub fn refresh(&mut self, providers: Providers) {
        for p in Provider::ALL {
            if self.jobs.iter().any(|job| job.provider == p) {
                continue;
            }
            if let Some(kind) = background_kind(providers, p) {
                self.start(
                    p,
                    Action::Read,
                    kind,
                    providers.antigravity == AntigravityMode::Manual,
                );
            }
        }
    }

    pub fn connect(&mut self, p: Provider, action: Action) {
        self.cancel();
        self.page = Page::Working(p, action);
        self.start(p, action, Kind::Connect, false);
    }

    /// Ends these jobs. Losing its owner makes a worker stop the CLI or download it started.
    fn stop(&mut self, which: impl Fn(&Job) -> bool) {
        self.stopping.retain(|(_, worker)| !worker.is_finished());
        for job in self.jobs.extract_if(.., |job| which(job)) {
            // Reading Claude's limits ends with a request that cannot be interrupted, but leaves
            // nothing behind.
            let background = job.provider == Provider::Claude && job.kind != Kind::Connect;
            let limit = Duration::from_secs(if background { 1 } else { 5 });
            drop(job.owner);
            self.stopping.push((limit, job.handle));
        }
    }

    fn start(&mut self, provider: Provider, action: Action, kind: Kind, manual: bool) {
        self.stop(|job| job.provider == provider);
        let owner = Arc::new(());
        let weak = Arc::downgrade(&owner);
        let progress = Arc::new(Progress::default());
        let shared = progress.clone();
        let handle = std::thread::spawn(move || {
            if provider == Provider::Antigravity && !manual {
                agy::collect(action, &weak, &shared)
            } else if provider == Provider::Claude {
                crate::claude::collect(action, &weak, &shared)
            } else if provider == Provider::Codex {
                codex::collect(action, &weak, &shared)
            } else {
                shared.set(Step::Usage);
                let usage = collect_local(provider);
                if usage.metrics.is_empty() {
                    Err(Issue::Retry(usage.status_note.unwrap_or_default()))
                } else {
                    Ok(usage)
                }
            }
        });
        self.jobs.push(Job {
            provider,
            kind,
            owner,
            progress,
            handle,
        });
    }

    pub fn cancel(&mut self) {
        self.stop(|job| job.kind == Kind::Connect);
        self.page = Page::List;
    }

    pub fn shutdown(&mut self) {
        self.stop(|_| true);
        // Let the workers clean up before the process exits.
        let started = Instant::now();
        while self
            .stopping
            .iter()
            .any(|(limit, worker)| started.elapsed() < *limit && !worker.is_finished())
        {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn disconnect(
        &mut self,
        p: Provider,
        config: &mut AppConfig,
        path: &Path,
        snapshot: &mut UsageSnapshot,
    ) {
        let mut next = config.providers.unwrap_or_default();
        match p {
            Provider::Claude => next.claude = false,
            Provider::Codex => next.codex = false,
            Provider::Antigravity => next.antigravity = AntigravityMode::Off,
        }
        next.set_declined(p, true);
        if save_selection(config, path, next).is_err() {
            self.page = Page::SaveFailed;
            return;
        }
        self.stop(|job| job.provider == p);
        snapshot.providers.retain(|usage| usage.provider != p);
        self.page = Page::List;
    }

    fn enable(
        &mut self,
        usage: ProviderUsage,
        manual: bool,
        config: &mut AppConfig,
        path: &Path,
        snapshot: &mut UsageSnapshot,
    ) -> std::io::Result<()> {
        let mut next = config.providers.unwrap_or_default();
        match usage.provider {
            Provider::Claude => next.claude = true,
            Provider::Codex => next.codex = true,
            Provider::Antigravity => {
                next.antigravity = if manual {
                    AntigravityMode::Manual
                } else {
                    AntigravityMode::Automatic
                }
            }
        }
        next.set_declined(usage.provider, false);
        save_selection(config, path, next)?;
        self.stop(|job| job.provider == usage.provider);
        snapshot.updated_unix_secs = Some(now_unix_secs());
        update(snapshot, usage);
        Ok(())
    }

    pub fn accept(
        &mut self,
        usage: ProviderUsage,
        manual: bool,
        config: &mut AppConfig,
        path: &Path,
        snapshot: &mut UsageSnapshot,
    ) -> bool {
        if self.enable(usage, manual, config, path, snapshot).is_err() {
            self.page = Page::SaveFailed;
            return false;
        }
        self.page = Page::List;
        true
    }

    // Called from the pet's timer. Only the UI thread commits results, and dropping
    // a job on cancel/disconnect makes a late completion unable to restore it.
    pub fn poll(
        &mut self,
        config: &mut AppConfig,
        path: &Path,
        snapshot: &mut UsageSnapshot,
    ) -> Option<bool> {
        let i = self.jobs.iter().position(|job| job.handle.is_finished())?;
        let job = self.jobs.swap_remove(i);
        let response = job
            .handle
            .join()
            .unwrap_or_else(|_| Err(Issue::Retry("Erro ao consultar os limites.".into())));
        match (job.kind, response) {
            (Kind::Connect, Ok(usage)) => {
                return Some(self.accept(usage, false, config, path, snapshot));
            }
            (Kind::Connect, Err(issue)) => {
                let retry = match job.progress.get() {
                    Step::Manifest | Step::Download { .. } | Step::Verify | Step::Save => {
                        Action::Install
                    }
                    Step::Login => Action::Login,
                    _ => Action::Read,
                };
                self.page = Page::Prompt(job.provider, issue, retry)
            }
            // Found on this computer. A failed save just means it is looked for again next time.
            (Kind::Detect, Ok(usage)) => {
                let _ = self.enable(usage, false, config, path, snapshot);
            }
            (Kind::Detect, Err(_)) => {}
            (Kind::Refresh, response) => {
                let usage = match response {
                    Ok(usage) => {
                        // Limits copied from an old local session are not a live update.
                        if usage.status_note.is_none() {
                            snapshot.updated_unix_secs = Some(now_unix_secs());
                        }
                        usage
                    }
                    Err(issue) => ProviderUsage::unavailable(
                        job.provider,
                        match issue {
                            Issue::Install if job.provider == Provider::Codex => {
                                "Codex CLI não encontrado · veja Provedores".into()
                            }
                            Issue::Install => "CLI indisponível · reconecte o Antigravity".into(),
                            Issue::Login => "Sessão expirada · conecte novamente".into(),
                            Issue::OtherAccount => "Conta sem plano · conecte novamente".into(),
                            Issue::Retry(note) if note.chars().count() <= 44 => note,
                            Issue::Retry(_) => "Falha na leitura · verifique em Provedores".into(),
                        },
                    ),
                };
                update(snapshot, usage);
            }
        }
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokenkitty_core::config::Declined;

    fn fake(provider: Provider, kind: Kind, result: Result<ProviderUsage, Issue>) -> Job {
        Job {
            provider,
            kind,
            owner: Arc::new(()),
            progress: Arc::new(Progress::default()),
            handle: std::thread::spawn(move || result),
        }
    }

    fn poll_all(
        monitor: &mut Monitor,
        config: &mut AppConfig,
        path: &Path,
        snapshot: &mut UsageSnapshot,
    ) {
        while !monitor.jobs.is_empty() {
            if monitor.poll(config, path, snapshot).is_none() {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }

    #[test]
    fn disconnect_persists_and_excludes_usage_from_the_cat() {
        let path =
            std::env::temp_dir().join(format!("tokenkitty-providers-{}.json", std::process::id()));
        let mut config = AppConfig::default();
        let mut monitor = Monitor::default();
        let mut snapshot = UsageSnapshot::loading(Providers::default());
        let usage = UsageSnapshot::demo_figma(20).providers.remove(2);
        assert!(monitor.accept(usage, false, &mut config, &path, &mut snapshot));
        assert_eq!(
            AppConfig::load_from(&path).providers.unwrap().antigravity,
            AntigravityMode::Automatic
        );
        assert_eq!(snapshot.highest_metric().unwrap().0, Provider::Antigravity);
        monitor.disconnect(Provider::Antigravity, &mut config, &path, &mut snapshot);
        let saved = AppConfig::load_from(&path).providers.unwrap();
        assert_eq!(
            saved,
            Providers {
                declined: Declined {
                    antigravity: true,
                    ..Default::default()
                },
                ..Default::default()
            }
        );
        assert!(snapshot.highest_metric().is_none());
        // A disconnected provider is neither refreshed nor detected again.
        assert_eq!(background_kind(saved, Provider::Antigravity), None);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn installed_providers_connect_without_a_click() {
        let path =
            std::env::temp_dir().join(format!("tokenkitty-detect-{}.json", std::process::id()));
        let mut config = AppConfig {
            providers: Some(Providers::default()),
            ..AppConfig::default()
        };
        let fresh = config.providers.unwrap();
        for p in Provider::ALL {
            assert_eq!(background_kind(fresh, p), Some(Kind::Detect));
        }

        let mut monitor = Monitor {
            page: Page::Prompt(Provider::Antigravity, Issue::Install, Action::Read),
            ..Monitor::default()
        };
        let mut snapshot = UsageSnapshot::loading(fresh);
        let mut demo = UsageSnapshot::demo_figma(20).providers;
        monitor
            .jobs
            .push(fake(Provider::Claude, Kind::Detect, Ok(demo.remove(0))));
        monitor
            .jobs
            .push(fake(Provider::Codex, Kind::Detect, Ok(demo.remove(0))));
        monitor.jobs.push(fake(
            Provider::Antigravity,
            Kind::Detect,
            Err(Issue::Install),
        ));
        assert!(monitor.detecting());
        poll_all(&mut monitor, &mut config, &path, &mut snapshot);

        let saved = AppConfig::load_from(&path).providers.unwrap();
        assert!(saved.claude && saved.codex);
        assert_eq!(saved.antigravity, AntigravityMode::Off);
        assert_eq!(
            background_kind(saved, Provider::Claude),
            Some(Kind::Refresh)
        );
        // What was not found still waits for the user, with no error shown for it.
        assert_eq!(
            background_kind(saved, Provider::Antigravity),
            Some(Kind::Detect)
        );
        assert!(
            !snapshot
                .providers
                .iter()
                .any(|u| u.provider == Provider::Antigravity)
        );
        assert_eq!(snapshot.providers.len(), 2);
        // Detection never takes over the page the user is looking at.
        assert_eq!(
            monitor.page,
            Page::Prompt(Provider::Antigravity, Issue::Install, Action::Read)
        );
        assert!(!monitor.detecting());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn reconnecting_clears_a_previous_disconnect() {
        let path =
            std::env::temp_dir().join(format!("tokenkitty-reconnect-{}.json", std::process::id()));
        let mut config = AppConfig::default();
        let mut monitor = Monitor::default();
        let mut snapshot = UsageSnapshot::loading(Providers::default());
        monitor.disconnect(Provider::Codex, &mut config, &path, &mut snapshot);
        assert!(config.providers.unwrap().declined(Provider::Codex));
        let usage = UsageSnapshot::demo_figma(20).providers.remove(1);
        assert!(monitor.accept(usage, false, &mut config, &path, &mut snapshot));
        assert!(!config.providers.unwrap().declined(Provider::Codex));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn retry_repeats_only_the_step_that_failed() {
        let retry_after = |step: Step| {
            let mut monitor = Monitor::default();
            let job = fake(
                Provider::Antigravity,
                Kind::Connect,
                Err(Issue::Retry("falhou".into())),
            );
            job.progress.set(step);
            monitor.jobs.push(job);
            let path = std::env::temp_dir().join("tokenkitty-retry-unused.json");
            poll_all(
                &mut monitor,
                &mut AppConfig::default(),
                &path,
                &mut UsageSnapshot::loading(Providers::default()),
            );
            match monitor.page {
                Page::Prompt(_, _, action) => action,
                other => panic!("{other:?}"),
            }
        };
        let partial = Step::Download {
            done: 96,
            total: 287,
        };
        assert_eq!(retry_after(partial), Action::Install);
        assert_eq!(retry_after(Step::Login), Action::Login);
        // Installed and signed in, only the read failed: never download or log in again.
        assert_eq!(retry_after(Step::Usage), Action::Read);
    }

    #[test]
    fn connection_progress_is_visible_while_it_runs() {
        let mut monitor = Monitor {
            page: Page::Working(Provider::Antigravity, Action::Install),
            ..Monitor::default()
        };
        assert_eq!(monitor.progress(), None);
        let job = fake(Provider::Antigravity, Kind::Connect, Err(Issue::Install));
        job.progress.set(Step::Download {
            done: 0,
            total: 300 * 1024 * 1024,
        });
        monitor.jobs.push(job);
        assert_eq!(
            monitor.progress().as_deref(),
            Some("Baixando o Antigravity CLI: 0 de 300 MB (0%).")
        );
        monitor.page = Page::List;
        assert_eq!(monitor.progress(), None);
    }

    #[test]
    fn failed_save_does_not_start_monitoring() {
        let mut config = AppConfig::default();
        let mut monitor = Monitor::default();
        let mut snapshot = UsageSnapshot::loading(Providers::default());
        let usage = UsageSnapshot::demo_figma(20).providers.remove(2);
        // A file cannot be a parent directory.
        let path = std::env::current_exe().unwrap().join("bad.json");
        assert!(!monitor.accept(usage, false, &mut config, &path, &mut snapshot));
        assert_eq!(monitor.page, Page::SaveFailed);
        assert!(config.providers.is_none());
        assert!(snapshot.providers.is_empty());
    }

    #[test]
    fn refresh_failure_keeps_previous_values() {
        let mut snapshot = UsageSnapshot::demo_figma(20);
        update(
            &mut snapshot,
            ProviderUsage::unavailable(Provider::Antigravity, "offline"),
        );
        let ag = &snapshot.providers[2];
        assert_eq!(ag.metrics[0].rounded_percent(ag.provider), 41);
        assert!(ag.status_note.as_ref().unwrap().contains("desatualizados"));
        assert_eq!(snapshot.updated_unix_secs, Some(-40));
    }

    #[test]
    fn cancelled_connection_cannot_enable_provider() {
        let mut monitor = Monitor::default();
        monitor.jobs.push(fake(
            Provider::Antigravity,
            Kind::Connect,
            Ok(UsageSnapshot::demo_figma(10).providers.remove(2)),
        ));
        monitor.cancel();
        assert!(monitor.jobs.is_empty());
        assert_eq!(monitor.page, Page::List);
    }

    /// Whether quitting waits for a job that was running, after `before` happened to it.
    fn quitting_waits(kind: Kind, before: impl FnOnce(&mut Monitor)) -> bool {
        let stopped = Arc::new(());
        let mut job = fake(Provider::Claude, kind, Err(Issue::Login));
        let (owner, held) = (Arc::downgrade(&job.owner), stopped.clone());
        job.handle = std::thread::spawn(move || {
            while owner.strong_count() > 0 {
                std::thread::sleep(Duration::from_millis(5));
            }
            // Stopping the CLI and removing its files takes a moment.
            std::thread::sleep(Duration::from_millis(100));
            drop(held);
            Err(Issue::Login)
        });
        let mut monitor = Monitor::default();
        monitor.jobs.push(job);
        before(&mut monitor);
        monitor.shutdown();
        Arc::strong_count(&stopped) == 1
    }

    #[test]
    fn quitting_waits_for_a_login_to_stop() {
        assert!(quitting_waits(Kind::Connect, |_| {}));
    }

    #[test]
    fn quitting_waits_for_a_login_cancelled_just_before() {
        assert!(quitting_waits(Kind::Connect, Monitor::cancel));
    }

    #[test]
    fn quitting_waits_for_a_background_read_to_stop() {
        assert!(quitting_waits(Kind::Refresh, |_| {}));
    }

    #[test]
    fn upgrade_signal_preserves_existing_sources() {
        let dir =
            std::env::temp_dir().join(format!("tokenkitty-upgrade-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".claude")).unwrap();
        std::fs::create_dir_all(dir.join(".codex/sessions")).unwrap();
        std::fs::write(dir.join(".claude/.credentials.json"), "{}").unwrap();
        let snapshot = dir.join("antigravity-quota.json");
        std::fs::write(&snapshot, "{}").unwrap();

        assert_eq!(
            initial_settings_for(true, Some(&dir), &snapshot),
            Providers {
                claude: true,
                codex: true,
                antigravity: AntigravityMode::Manual,
                ..Default::default()
            }
        );
        // A fresh install starts with nothing connected and nothing declined: detection decides.
        assert_eq!(
            initial_settings_for(false, Some(&dir), &snapshot),
            Providers::default()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
