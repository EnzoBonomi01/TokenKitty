use crate::breed::Rgba;

/// AI subscription providers monitored by TokenKitty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Provider {
    Claude,
    Codex,
    Antigravity,
}

impl Provider {
    pub const ALL: [Self; 3] = [Self::Claude, Self::Codex, Self::Antigravity];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
        }
    }

    pub const fn dashboard_url(self) -> &'static str {
        match self {
            Self::Claude => "https://claude.ai/settings/usage",
            Self::Codex => "https://chatgpt.com/codex/settings/usage",
            Self::Antigravity => "https://antigravity.google",
        }
    }
}

/// Progress bar semantic color matching Figma (`03 · Popup de limites` legend):
/// - `< 60%`: `#4c8dff` (blue)
/// - `60%..=85%`: `#f0a92b` (amber)
/// - `> 85%`: `#ef5a5a` (red)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarTone {
    Normal,
    Warning,
    Critical,
}

impl BarTone {
    pub fn from_percent(percent: f32) -> Self {
        let p = percent.clamp(0.0, 100.0);
        if p > 85.0 {
            Self::Critical
        } else if p >= 60.0 {
            Self::Warning
        } else {
            Self::Normal
        }
    }

    pub const fn color(self) -> Rgba {
        match self {
            Self::Normal => Rgba::rgb(0x4c, 0x8d, 0xff),
            Self::Warning => Rgba::rgb(0xf0, 0xa9, 0x2b),
            Self::Critical => Rgba::rgb(0xef, 0x5a, 0x5a),
        }
    }
}

/// Cat tiredness level matching Figma (`02 · Gato` thresholds):
/// - `< 60%`: Normal
/// - `60%..=85%`: Cansado
/// - `> 85% && < 100%`: Exausto
/// - `>= 100%`: Dormindo (até resetar)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TirednessLevel {
    Normal,
    Tired,
    Exhausted,
    Sleeping,
}

impl TirednessLevel {
    pub fn from_usage_percent(percent: f32) -> Self {
        let p = percent.clamp(0.0, 100.0);
        if p >= 100.0 {
            Self::Sleeping
        } else if p > 85.0 {
            Self::Exhausted
        } else if p >= 60.0 {
            Self::Tired
        } else {
            Self::Normal
        }
    }

    pub const fn label_pt(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Tired => "Cansado",
            Self::Exhausted => "Exausto",
            Self::Sleeping => "Dormindo",
        }
    }

    pub const fn dot_color(self) -> Rgba {
        match self {
            Self::Normal => Rgba::rgb(0x4c, 0x8d, 0xff),
            Self::Tired => Rgba::rgb(0xf0, 0xa9, 0x2b),
            Self::Exhausted | Self::Sleeping => Rgba::rgb(0xef, 0x5a, 0x5a),
        }
    }
}

/// Identifies whether a metric belongs to the provider's native models or a third-party
/// model pool (such as Antigravity's shared "Claude and GPT models" bucket).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MetricPool {
    #[default]
    Native,
    ThirdParty {
        claude: bool,
        codex: bool,
    },
}

impl MetricPool {
    /// Returns `true` when at least one direct provider covered by this third-party pool
    /// is already connected.
    pub const fn overlapped_by(self, providers: crate::config::Providers) -> bool {
        match self {
            Self::Native => false,
            Self::ThirdParty { claude, codex } => {
                (claude && providers.claude) || (codex && providers.codex)
            }
        }
    }
}

/// One usage progress row inside a provider section (e.g., "Sessão de 5 horas" or "Semanal").
#[derive(Debug, Clone, PartialEq)]
pub struct LimitMetric {
    pub label: String,
    pub short_name: String,
    pub used_percent: f32,
    pub reset_display: String,
    pub pool: MetricPool,
}

impl LimitMetric {
    pub fn new(
        label: impl Into<String>,
        short_name: impl Into<String>,
        used_percent: f32,
        reset_display: impl Into<String>,
    ) -> Self {
        Self {
            label: label.into(),
            short_name: short_name.into(),
            used_percent: used_percent.clamp(0.0, 100.0),
            reset_display: reset_display.into(),
            pool: MetricPool::Native,
        }
    }

    pub const fn with_pool(mut self, pool: MetricPool) -> Self {
        self.pool = pool;
        self
    }

    pub fn tone(&self) -> BarTone {
        BarTone::from_percent(self.used_percent)
    }

    /// Claude rounds fractional usage up for display. Keep exact values for bars and thresholds.
    pub fn rounded_percent(&self, provider: Provider) -> u32 {
        let percent = self.used_percent.clamp(0.0, 100.0);
        match provider {
            Provider::Claude => percent.ceil() as u32,
            Provider::Codex | Provider::Antigravity => percent.round() as u32,
        }
    }
}

/// Collected state for one subscription provider.
#[derive(Debug, Clone, PartialEq)]
pub struct ProviderUsage {
    pub provider: Provider,
    pub plan: Option<String>,
    pub metrics: Vec<LimitMetric>,
    /// Honest empty/error message shown when no automatic reading is available.
    pub status_note: Option<String>,
}

impl ProviderUsage {
    pub fn unavailable(provider: Provider, note: impl Into<String>) -> Self {
        Self {
            provider,
            plan: None,
            metrics: Vec::new(),
            status_note: Some(note.into()),
        }
    }

    /// Hides Antigravity third-party pools whose providers are already connected directly,
    /// keeping the original metrics if hiding them would leave the section empty.
    pub fn filtered_for(&self, providers: crate::config::Providers) -> Self {
        if self.provider != Provider::Antigravity || self.metrics.is_empty() {
            return self.clone();
        }
        let filtered: Vec<LimitMetric> = self
            .metrics
            .iter()
            .filter(|m| !m.pool.overlapped_by(providers))
            .cloned()
            .collect();
        if filtered.is_empty() {
            return self.clone();
        }
        Self {
            provider: self.provider,
            plan: self.plan.clone(),
            metrics: filtered,
            status_note: self.status_note.clone(),
        }
    }
}

/// Complete snapshot displayed in the hover popup and driving the cat's tiredness state.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageSnapshot {
    pub providers: Vec<ProviderUsage>,
    pub updated_unix_secs: Option<i64>,
}

impl UsageSnapshot {
    pub fn loading(providers: crate::config::Providers) -> Self {
        Self {
            providers: Provider::ALL
                .into_iter()
                .filter(|p| providers.enabled(*p))
                .map(|p| ProviderUsage::unavailable(p, "Carregando limites…"))
                .collect(),
            updated_unix_secs: None,
        }
    }

    /// Exact sample numbers from Figma (`03 · Popup de limites`) for visual verification & `--demo`.
    pub fn demo_figma(now_unix_secs: i64) -> Self {
        Self {
            providers: vec![
                ProviderUsage {
                    provider: Provider::Claude,
                    plan: Some("Pro".to_string()),
                    metrics: vec![
                        LimitMetric::new("Sessão de 5 horas", "sessão", 23.0, "Reseta 16:50"),
                        LimitMetric::new("Semanal", "semanal", 13.0, "Reseta sex 09:00"),
                    ],
                    status_note: None,
                },
                ProviderUsage {
                    provider: Provider::Codex,
                    plan: Some("Plus".to_string()),
                    metrics: vec![
                        LimitMetric::new("Sessão de 5 horas", "sessão", 64.0, "Reseta 18:10"),
                        LimitMetric::new("Semanal", "semanal", 88.0, "Reseta seg 11:00"),
                    ],
                    status_note: None,
                },
                ProviderUsage {
                    provider: Provider::Antigravity,
                    plan: Some("Pro".to_string()),
                    metrics: vec![LimitMetric::new(
                        "Cota do modelo",
                        "cota",
                        41.0,
                        "Reseta 15:20",
                    )],
                    status_note: None,
                },
            ],
            updated_unix_secs: Some(now_unix_secs - 60),
        }
    }

    pub fn highest_metric(&self) -> Option<(Provider, &LimitMetric)> {
        self.providers
            .iter()
            .flat_map(|p| p.metrics.iter().map(move |m| (p.provider, m)))
            .max_by(|a, b| a.1.used_percent.total_cmp(&b.1.used_percent))
    }

    pub fn tiredness(&self) -> TirednessLevel {
        match self.highest_metric() {
            Some((_, m)) => TirednessLevel::from_usage_percent(m.used_percent),
            None => TirednessLevel::Normal,
        }
    }

    /// Header status line shown next to the colored dot in the popup.
    pub fn summary_line(&self) -> String {
        let level = self.tiredness();
        match self.highest_metric() {
            Some((provider, metric)) if metric.used_percent >= 60.0 => format!(
                "{} · {} {} em {}%",
                level.label_pt(),
                provider.label(),
                metric.short_name,
                metric.rounded_percent(provider)
            ),
            Some((provider, metric)) => format!(
                "{} · maior uso: {} em {}%",
                level.label_pt(),
                provider.label(),
                metric.rounded_percent(provider)
            ),
            None if self.providers.is_empty() => "Conecte um provedor para começar".to_string(),
            None => "Normal · aguardando limites".to_string(),
        }
    }

    pub fn updated_ago_text(&self, now_unix_secs: i64) -> String {
        let Some(ts) = self.updated_unix_secs else {
            return "atualizando...".to_string();
        };
        let elapsed = (now_unix_secs - ts).max(0);
        if elapsed < 45 {
            "atualizado agora".to_string()
        } else if elapsed < 3600 {
            let mins = ((elapsed + 30) / 60).max(1);
            format!("atualizado há {mins} min")
        } else {
            let hours = elapsed / 3600;
            format!("atualizado há {hours}h")
        }
    }

    /// Returns the snapshot projected for display and tiredness calculation, hiding
    /// Antigravity third-party pools whose providers are already connected directly.
    pub fn for_display(&self, providers: crate::config::Providers) -> Self {
        Self {
            providers: self
                .providers
                .iter()
                .map(|p| p.filtered_for(providers))
                .collect(),
            updated_unix_secs: self.updated_unix_secs,
        }
    }
}

/// Formats a Unix timestamp into Portuguese reset display using a local UTC offset in seconds.
/// Within ~22 hours: `"Reseta HH:MM"`; otherwise: `"Reseta <dia> HH:MM"` (e.g., `"Reseta sex 09:00"`).
pub fn format_reset_timestamp(reset_unix: i64, now_unix: i64, local_offset_secs: i64) -> String {
    if reset_unix <= now_unix {
        return "Reseta agora".to_string();
    }
    let local_secs = reset_unix + local_offset_secs;
    // Round to nearest minute so timestamps like `19:49:59.988Z` display cleanly as `16:50`.
    let rounded_local = local_secs + 30;
    let day_secs = rounded_local.rem_euclid(86_400);
    let hour = day_secs / 3600;
    let minute = (day_secs % 3600) / 60;

    let now_local_day = (now_unix + local_offset_secs).div_euclid(86_400);
    let reset_local_day = rounded_local.div_euclid(86_400);

    if reset_local_day == now_local_day || (reset_unix - now_unix) < 18 * 3600 {
        format!("Reseta {hour:02}:{minute:02}")
    } else {
        // 1970-01-01 was Thursday (index 4 where 0 = Sunday).
        let weekday = (reset_local_day + 4).rem_euclid(7);
        let day_abbr = match weekday {
            0 => "dom",
            1 => "seg",
            2 => "ter",
            3 => "qua",
            4 => "qui",
            5 => "sex",
            _ => "sáb",
        };
        format!("Reseta {day_abbr} {hour:02}:{minute:02}")
    }
}

/// Parses an RFC 3339 / ISO-8601 UTC or offset timestamp (e.g. `2026-12-13T19:49:59.988+00:00` or `...Z`)
/// into Unix seconds without pulling in heavy datetime crates.
pub fn parse_iso8601_unix(input: &str) -> Option<i64> {
    let s = input.trim();
    if s.len() < 19 {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: i64 = s.get(5..7)?.parse().ok()?;
    let day: i64 = s.get(8..10)?.parse().ok()?;
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let minute: i64 = s.get(14..16)?.parse().ok()?;
    let second: i64 = s.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }

    // Parse optional timezone suffix after fractional seconds.
    let rest = &s[19..];
    let tz_offset_secs = if let Some(pos) = rest.rfind(['Z', 'z', '+', '-']) {
        let tz = &rest[pos..];
        if tz.eq_ignore_ascii_case("z") {
            0
        } else {
            let sign = if tz.starts_with('-') { -1 } else { 1 };
            let tz_digits = &tz[1..];
            let (h_str, m_str) = if let Some((h, m)) = tz_digits.split_once(':') {
                (h, m)
            } else if tz_digits.len() == 4 {
                (&tz_digits[0..2], &tz_digits[2..4])
            } else {
                return None;
            };
            let th: i64 = h_str.parse().ok()?;
            let tm: i64 = m_str.parse().ok()?;
            sign * (th * 3600 + tm * 60)
        }
    } else {
        0
    };

    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - tz_offset_secs)
}

/// Howard Hinnant's civil-to-days algorithm (days since 1970-01-01).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiredness_and_bar_tone_match_exact_figma_thresholds() {
        assert_eq!(
            TirednessLevel::from_usage_percent(59.9),
            TirednessLevel::Normal
        );
        assert_eq!(
            TirednessLevel::from_usage_percent(60.0),
            TirednessLevel::Tired
        );
        assert_eq!(
            TirednessLevel::from_usage_percent(85.0),
            TirednessLevel::Tired
        );
        assert_eq!(
            TirednessLevel::from_usage_percent(85.1),
            TirednessLevel::Exhausted
        );
        assert_eq!(
            TirednessLevel::from_usage_percent(99.9),
            TirednessLevel::Exhausted
        );
        assert_eq!(
            TirednessLevel::from_usage_percent(100.0),
            TirednessLevel::Sleeping
        );

        assert_eq!(BarTone::from_percent(59.9), BarTone::Normal);
        assert_eq!(BarTone::from_percent(60.0), BarTone::Warning);
        assert_eq!(BarTone::from_percent(85.0), BarTone::Warning);
        assert_eq!(BarTone::from_percent(85.1), BarTone::Critical);
    }

    #[test]
    fn iso8601_and_pt_br_reset_formatting_match_claude_payload() {
        let now = parse_iso8601_unix("2026-12-13T16:40:00+00:00").unwrap();
        let five_h = parse_iso8601_unix("2026-12-13T19:50:00.988996+00:00").unwrap();
        let weekly = parse_iso8601_unix("2026-12-18T12:00:00.989016+00:00").unwrap();
        let brt_offset = -3 * 3600;

        assert_eq!(
            format_reset_timestamp(five_h, now, brt_offset),
            "Reseta 16:50"
        );
        assert_eq!(
            format_reset_timestamp(weekly, now, brt_offset),
            "Reseta sex 09:00"
        );
    }

    #[test]
    fn only_claude_rounds_fractional_usage_up() {
        let metric = LimitMetric::new("Semanal", "semanal", 15.2, "");
        assert_eq!(metric.rounded_percent(Provider::Claude), 16);
        assert_eq!(metric.rounded_percent(Provider::Codex), 15);
        assert_eq!(metric.rounded_percent(Provider::Antigravity), 15);
    }

    #[test]
    fn claude_summary_rounds_up_without_changing_tiredness() {
        let mut snap = UsageSnapshot::loading(crate::config::Providers {
            claude: true,
            ..Default::default()
        });
        snap.providers[0].metrics = vec![LimitMetric::new("Semanal", "semanal", 59.2, "")];
        assert_eq!(snap.summary_line(), "Normal · maior uso: Claude em 60%");

        snap.providers[0].metrics[0].used_percent = 99.1;
        assert_eq!(snap.summary_line(), "Exausto · Claude semanal em 100%");
    }

    #[test]
    fn demo_snapshot_summary_and_updated_ago() {
        let now = 1_797_180_000;
        let snap = UsageSnapshot::demo_figma(now);
        assert_eq!(snap.tiredness(), TirednessLevel::Exhausted);
        assert_eq!(snap.summary_line(), "Exausto · Codex semanal em 88%");
        assert_eq!(snap.updated_ago_text(now), "atualizado há 1 min");
    }

    fn antigravity_with_third_party(third_party_pct: f32) -> UsageSnapshot {
        let third_party = MetricPool::ThirdParty {
            claude: true,
            codex: true,
        };
        UsageSnapshot {
            providers: vec![ProviderUsage {
                provider: Provider::Antigravity,
                plan: None,
                metrics: vec![
                    LimitMetric::new("Gemini (5h)", "5h", 1.0, "Reseta 22:09"),
                    LimitMetric::new("Gemini (Semanal)", "semanal", 3.0, "Reseta ter 08:02"),
                    LimitMetric::new("Claude / GPT (5h)", "5h", third_party_pct, "Sem uso ativo")
                        .with_pool(third_party),
                    LimitMetric::new(
                        "Claude / GPT (Semanal)",
                        "semanal",
                        third_party_pct,
                        "Sem uso ativo",
                    )
                    .with_pool(third_party),
                ],
                status_note: None,
            }],
            updated_unix_secs: Some(1_797_180_000),
        }
    }

    #[test]
    fn antigravity_hides_third_party_pool_when_claude_or_codex_is_connected() {
        use crate::config::{AntigravityMode, Providers};

        let raw = antigravity_with_third_party(0.0);

        // Only Antigravity connected: show Gemini + Claude / GPT.
        let only_ag = Providers {
            antigravity: AntigravityMode::Automatic,
            ..Default::default()
        };
        assert_eq!(raw.for_display(only_ag).providers[0].metrics.len(), 4);

        // Claude connected, Codex connected, or both: hide Claude / GPT.
        for providers in [
            Providers {
                claude: true,
                antigravity: AntigravityMode::Automatic,
                ..Default::default()
            },
            Providers {
                codex: true,
                antigravity: AntigravityMode::Automatic,
                ..Default::default()
            },
            Providers {
                claude: true,
                codex: true,
                antigravity: AntigravityMode::Automatic,
                ..Default::default()
            },
        ] {
            let shown = raw.for_display(providers);
            let labels: Vec<&str> = shown.providers[0]
                .metrics
                .iter()
                .map(|m| m.label.as_str())
                .collect();
            assert_eq!(labels, vec!["Gemini (5h)", "Gemini (Semanal)"]);
        }

        // Disconnecting both restores the third-party buckets immediately from the raw snapshot.
        assert_eq!(raw.for_display(only_ag).providers[0].metrics.len(), 4);
    }

    #[test]
    fn hidden_antigravity_third_party_usage_does_not_affect_tiredness_even_above_zero() {
        use crate::config::{AntigravityMode, Providers};

        let raw = antigravity_with_third_party(95.0);
        let both = Providers {
            claude: true,
            codex: true,
            antigravity: AntigravityMode::Automatic,
            ..Default::default()
        };
        let shown = raw.for_display(both);
        assert_eq!(shown.providers[0].metrics.len(), 2);
        assert_eq!(shown.tiredness(), TirednessLevel::Normal);
        assert_eq!(
            shown.summary_line(),
            "Normal · maior uso: Antigravity em 3%"
        );
    }

    #[test]
    fn antigravity_keeps_metrics_if_hiding_third_party_would_empty_the_section() {
        use crate::config::{AntigravityMode, Providers};

        let third_party = MetricPool::ThirdParty {
            claude: true,
            codex: true,
        };
        let raw = UsageSnapshot {
            providers: vec![ProviderUsage {
                provider: Provider::Antigravity,
                plan: None,
                metrics: vec![
                    LimitMetric::new("Claude / GPT (5h)", "5h", 0.0, "Sem uso ativo")
                        .with_pool(third_party),
                ],
                status_note: None,
            }],
            updated_unix_secs: Some(1_797_180_000),
        };
        let both = Providers {
            claude: true,
            codex: true,
            antigravity: AntigravityMode::Automatic,
            ..Default::default()
        };
        let shown = raw.for_display(both);
        assert_eq!(shown.providers[0].metrics.len(), 1);
    }

    #[test]
    fn separate_third_party_pools_only_hide_their_matching_provider() {
        use crate::config::{AntigravityMode, Providers};

        let raw = UsageSnapshot {
            providers: vec![ProviderUsage {
                provider: Provider::Antigravity,
                plan: None,
                metrics: vec![
                    LimitMetric::new("Gemini (5h)", "5h", 10.0, "Reseta 22:00"),
                    LimitMetric::new("Claude (5h)", "5h", 0.0, "Sem uso ativo").with_pool(
                        MetricPool::ThirdParty {
                            claude: true,
                            codex: false,
                        },
                    ),
                    LimitMetric::new("GPT (5h)", "5h", 0.0, "Sem uso ativo").with_pool(
                        MetricPool::ThirdParty {
                            claude: false,
                            codex: true,
                        },
                    ),
                ],
                status_note: None,
            }],
            updated_unix_secs: Some(1_797_180_000),
        };

        let only_claude = Providers {
            claude: true,
            antigravity: AntigravityMode::Automatic,
            ..Default::default()
        };
        let shown = raw.for_display(only_claude);
        let labels: Vec<&str> = shown.providers[0]
            .metrics
            .iter()
            .map(|m| m.label.as_str())
            .collect();
        assert_eq!(labels, vec!["Gemini (5h)", "GPT (5h)"]);
    }
}
