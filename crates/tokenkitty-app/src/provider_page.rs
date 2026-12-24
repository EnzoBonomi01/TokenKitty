//! What the provider setup window says. Each platform shows it with its own controls.
use crate::agy::{Action, Issue};
use crate::monitor::Page;
use tokenkitty_core::config::{AntigravityMode, Providers};
use tokenkitty_core::usage::{Provider, ProviderUsage, UsageSnapshot};

// Button ids. `CONNECT + i` and `STOP + i` act on `Provider::ALL[i]`.
pub const CONNECT: u32 = 1200;
pub const STOP: u32 = 1210;
pub const CONTINUE: u32 = 1220;
pub const BACK: u32 = 1221;
pub const CLOSE: u32 = 1222;

/// One provider in the list. An empty text hides its control.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub name: &'static str,
    pub status: &'static str,
    pub action: &'static str,
    pub toggle: &'static str,
}

pub fn row(
    provider: Provider,
    providers: Providers,
    snapshot: &UsageSnapshot,
    refreshing: bool,
) -> Row {
    let active = providers.enabled(provider);
    let manual =
        provider == Provider::Antigravity && providers.antigravity == AntigravityMode::Manual;
    let usage = snapshot.providers.iter().find(|u| u.provider == provider);
    let (status, action) = row_state(active, manual, refreshing, usage);
    Row {
        name: provider.label(),
        status,
        action,
        toggle: if active { "Desconectar" } else { "Conectar" },
    }
}

fn row_state(
    active: bool,
    manual: bool,
    refreshing: bool,
    usage: Option<&ProviderUsage>,
) -> (&'static str, &'static str) {
    if !active {
        // A provider nobody connected yet is being looked for on this computer.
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

/// Google compresses the download for macOS.
const INSTALL_AGY: &str = if cfg!(target_os = "macos") {
    "O gato precisa do Antigravity CLI oficial do Google. Instalar uma cópia para o TokenKitty neste Mac? O download é de cerca de 120 MB."
} else {
    "O gato precisa do Antigravity CLI oficial do Google. Instalar uma cópia para o TokenKitty neste PC? O download é de cerca de 300 MB."
};

/// Everything outside the list. An empty text hides its control.
pub struct PageText<'a> {
    pub title: String,
    pub note: &'a str,
    pub primary: &'static str,
    pub secondary: &'static str,
}

pub fn page_text<'a>(page: &'a Page, progress: Option<&'a str>) -> PageText<'a> {
    let (title, note, primary, secondary) = match page {
        Page::List => (
            "O que o gato vai acompanhar?".to_owned(),
            concat!(
                "Ao conectar, o TokenKitty consulta os limites da conta ativa neste ",
                computer!(),
                " a cada 3 minutos."
            ),
            "",
            "",
        ),
        Page::Working(p, action) => {
            let fallback = match action {
                Action::Install if *p == Provider::Codex => {
                    concat!("Procurando o Codex CLI neste ", computer!(), "…")
                }
                Action::Install => {
                    "Instalando o Antigravity CLI do Google. Isso pode levar alguns minutos."
                }
                Action::Login => {
                    "Conclua o login no navegador. O gato vai buscar seus limites automaticamente."
                }
                Action::Read => concat!(
                    "Consultando os limites da conta ativa neste ",
                    computer!(),
                    "…"
                ),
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
                    concat!(
                        "O gato usa o Codex CLI oficial da OpenAI, que não foi encontrado neste ",
                        computer!(),
                        ". Instale com npm i -g @openai/codex num terminal e clique em Verificar de novo."
                    ),
                    "Verificar de novo",
                ),
                Issue::Login if *p == Provider::Codex => (
                    "Entre com sua conta ChatGPT no navegador. Assim que você entrar no Codex, o gato vai buscar seus limites.",
                    "Continuar com ChatGPT ↗",
                ),
                Issue::Install => (INSTALL_AGY, "Instalar e continuar"),
                Issue::Login if *p == Provider::Claude => (
                    "Entre com sua conta claude.ai (Pro ou Max) no navegador. Assim que o login terminar, o gato vai buscar seus limites.",
                    "Entrar com Claude ↗",
                ),
                Issue::Login => (
                    "Escolha sua conta Google no navegador. Assim que você entrar no Antigravity, o gato vai buscar seus limites.",
                    "Continuar com Google ↗",
                ),
                Issue::OtherAccount => (
                    concat!(
                        "O Claude Code deste ",
                        computer!(),
                        " usa uma chave de API ou outro provedor, sem os limites de 5 horas e semanal. Entre com sua conta claude.ai (Pro ou Max)."
                    ),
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
    PageText {
        title,
        note,
        primary,
        secondary,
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
