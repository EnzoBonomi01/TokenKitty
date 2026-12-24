use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokenkitty_core::usage::{
    LimitMetric, MetricPool, Provider, ProviderUsage, format_reset_timestamp, parse_iso8601_unix,
};

static IMPORT_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Returns the Windows local timezone UTC offset in seconds (e.g., `-10800` for UTC-3).
#[cfg(windows)]
pub fn local_utc_offset_secs() -> i64 {
    use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    const TIME_ZONE_ID_DAYLIGHT: u32 = 2;
    unsafe {
        let mut tzi = TIME_ZONE_INFORMATION::default();
        let id = GetTimeZoneInformation(&mut tzi);
        let bias_mins = if id == TIME_ZONE_ID_DAYLIGHT {
            tzi.Bias + tzi.DaylightBias
        } else {
            tzi.Bias + tzi.StandardBias
        };
        // Windows `Bias` satisfies `UTC = local + Bias`, so `local = UTC - Bias`.
        -i64::from(bias_mins) * 60
    }
}

#[cfg(unix)]
pub fn local_utc_offset_secs() -> i64 {
    let now = now_unix_secs() as libc::time_t;
    unsafe {
        let mut local = std::mem::zeroed::<libc::tm>();
        if libc::localtime_r(&now, &mut local).is_null() {
            0
        } else {
            local.tm_gmtoff
        }
    }
}

pub fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

pub fn app_data_dir() -> PathBuf {
    let base = if cfg!(target_os = "macos") {
        user_home_dir().map(|home| home.join("Library/Application Support"))
    } else {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(user_home_dir)
    };
    base.unwrap_or_else(|| PathBuf::from("."))
        .join(APP_DIR_NAME)
}

const APP_DIR_NAME: &str = "TokenKitty";
/// Folder name used before the app was renamed from Limitten to TokenKitty.
const LEGACY_APP_DIR_NAME: &str = "Limitten";

/// Moves data a Limitten install left (config, imported quota, private CLI copy)
/// into the TokenKitty folders, so the rename keeps the user's cat and settings.
pub fn migrate_legacy_dirs() {
    for var in ["APPDATA", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(var) {
            migrate_legacy_dir(Path::new(&base));
        }
    }
}

fn migrate_legacy_dir(base: &Path) {
    let legacy = base.join(LEGACY_APP_DIR_NAME);
    let current = base.join(APP_DIR_NAME);
    if legacy.is_dir() && !current.exists() {
        let _ = std::fs::rename(&legacy, &current);
    }
}

pub fn collect_local(provider: Provider) -> ProviderUsage {
    let now = now_unix_secs();
    let offset = local_utc_offset_secs();
    if provider == Provider::Antigravity {
        return collect_antigravity(&antigravity_snapshot_path(), now, offset);
    }
    let Some(home) = user_home_dir() else {
        return ProviderUsage::unavailable(provider, "Diretório do usuário indisponível");
    };
    if provider == Provider::Claude {
        collect_claude(&home, now, offset)
    } else {
        collect_codex(&codex_home(&home), now, offset)
    }
}

/// Where the Codex CLI keeps its state: `CODEX_HOME` when set, like the CLI itself.
fn codex_home(home: &Path) -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".codex"))
}

fn format_plan_name(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pro" => "Pro".to_string(),
        "plus" => "Plus".to_string(),
        "max" => "Max".to_string(),
        "team" => "Team".to_string(),
        "enterprise" => "Enterprise".to_string(),
        "free" => "Free".to_string(),
        "" => String::new(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        }
    }
}

// ---------- Claude Collector ----------

#[derive(Debug, Deserialize)]
struct ClaudeCredentialsFile {
    #[serde(rename = "claudeAiOauth")]
    claude_ai_oauth: Option<ClaudeOauthBlock>,
}

#[derive(Debug, Deserialize)]
struct ClaudeOauthBlock {
    #[serde(rename = "accessToken")]
    access_token: Option<String>,
    #[serde(rename = "expiresAt")]
    expires_at: Option<i64>,
    #[serde(rename = "subscriptionType")]
    subscription_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ClaudeUsageApiResponse {
    five_hour: Option<ClaudeUsageBucket>,
    seven_day: Option<ClaudeUsageBucket>,
}

#[derive(Debug, Deserialize)]
struct ClaudeUsageBucket {
    utilization: Option<f32>,
    utilization_precise: Option<f32>,
    resets_at: Option<String>,
}

/// The result of reading the Claude Code login on this computer.
#[derive(Debug, PartialEq)]
pub enum ClaudeRead {
    Usage(ProviderUsage),
    /// No usable claude.ai login: no file, no OAuth block, no token, expired or rejected.
    SignIn,
    Failed(String),
}

pub const CLAUDE_SIGN_IN_NOTE: &str = "Entre no Claude Code com sua conta claude.ai";
const CLAUDE_UNAUTHORIZED: &str = "unauthorized";

pub fn read_claude(home: &Path, now_unix: i64, offset_secs: i64) -> ClaudeRead {
    let cred_path = home.join(".claude").join(".credentials.json");
    fs::read_to_string(&cred_path).map_or(ClaudeRead::SignIn, |raw| {
        read_claude_login(&raw, now_unix, offset_secs)
    })
}

/// Reads the limits with the login in `raw`, the JSON Claude Code saves.
pub fn read_claude_login(raw: &str, now_unix: i64, offset_secs: i64) -> ClaudeRead {
    let Some(oauth) = serde_json::from_str::<ClaudeCredentialsFile>(raw)
        .ok()
        .and_then(|parsed| parsed.claude_ai_oauth)
    else {
        return ClaudeRead::SignIn;
    };
    let plan = oauth
        .subscription_type
        .as_deref()
        .map(format_plan_name)
        .filter(|s| !s.is_empty());
    let Some(token) = oauth.access_token.filter(|t| !t.trim().is_empty()) else {
        return ClaudeRead::SignIn;
    };
    if oauth.expires_at.is_some_and(|ms| ms / 1000 <= now_unix) {
        return ClaudeRead::SignIn;
    }
    match fetch_claude_usage_json(&token) {
        Ok(body) => {
            let usage = parse_claude_usage_response(&body, plan, now_unix, offset_secs);
            match usage.status_note {
                Some(note) if usage.metrics.is_empty() => ClaudeRead::Failed(note),
                _ => ClaudeRead::Usage(usage),
            }
        }
        Err(note) if note == CLAUDE_UNAUTHORIZED => ClaudeRead::SignIn,
        Err(note) => ClaudeRead::Failed(note),
    }
}

fn collect_claude(home: &Path, now_unix: i64, offset_secs: i64) -> ProviderUsage {
    match read_claude(home, now_unix, offset_secs) {
        ClaudeRead::Usage(usage) => usage,
        ClaudeRead::SignIn => ProviderUsage::unavailable(Provider::Claude, CLAUDE_SIGN_IN_NOTE),
        ClaudeRead::Failed(note) => ProviderUsage::unavailable(Provider::Claude, note),
    }
}

pub fn parse_claude_usage_response(
    json_body: &str,
    plan: Option<String>,
    now_unix: i64,
    offset_secs: i64,
) -> ProviderUsage {
    let Ok(resp) = serde_json::from_str::<ClaudeUsageApiResponse>(json_body) else {
        return ProviderUsage {
            provider: Provider::Claude,
            plan,
            metrics: Vec::new(),
            status_note: Some("Resposta inesperada do Claude".to_string()),
        };
    };

    let mut metrics = Vec::new();
    if let Some(bucket) = resp.five_hour
        && let Some(pct) = bucket.utilization_precise.or(bucket.utilization)
    {
        let reset = bucket
            .resets_at
            .as_deref()
            .and_then(parse_iso8601_unix)
            .map_or_else(
                || "Janela 5h".to_string(),
                |ts| format_reset_timestamp(ts, now_unix, offset_secs),
            );
        metrics.push(LimitMetric::new("Sessão de 5 horas", "sessão", pct, reset));
    }
    if let Some(bucket) = resp.seven_day
        && let Some(pct) = bucket.utilization_precise.or(bucket.utilization)
    {
        let reset = bucket
            .resets_at
            .as_deref()
            .and_then(parse_iso8601_unix)
            .map_or_else(
                || "Janela 7d".to_string(),
                |ts| format_reset_timestamp(ts, now_unix, offset_secs),
            );
        metrics.push(LimitMetric::new("Semanal", "semanal", pct, reset));
    }

    if metrics.is_empty() {
        ProviderUsage {
            provider: Provider::Claude,
            plan,
            metrics,
            status_note: Some("Sem limites ativos no Claude".to_string()),
        }
    } else {
        ProviderUsage {
            provider: Provider::Claude,
            plan,
            metrics,
            status_note: None,
        }
    }
}

fn check_claude_status(status_code: u32) -> Result<(), String> {
    match status_code {
        200 => Ok(()),
        401 | 403 => Err(CLAUDE_UNAUTHORIZED.to_string()),
        429 => Err("Limite temporário de consulta (429)".to_string()),
        _ => Err(format!("Claude retornou HTTP {status_code}")),
    }
}

#[cfg(windows)]
fn fetch_claude_usage_json(access_token: &str) -> Result<String, String> {
    use windows::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_FLAG_SECURE,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpAddRequestHeaders,
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetTimeouts,
    };
    use windows::core::{PCWSTR, w};

    struct WinHttpGuard(*mut std::ffi::c_void);
    impl Drop for WinHttpGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    unsafe {
        let session = WinHttpOpen(
            w!("claude-code/2.1.0"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Err("Falha ao iniciar WinHTTP".to_string());
        }
        let _session_guard = WinHttpGuard(session);
        let _ = WinHttpSetTimeouts(session, 5_000, 5_000, 8_000, 8_000);

        let connect = WinHttpConnect(session, w!("api.anthropic.com"), 443, 0);
        if connect.is_null() {
            return Err("Sem conexão com api.anthropic.com".to_string());
        }
        let _connect_guard = WinHttpGuard(connect);

        let request = WinHttpOpenRequest(
            connect,
            w!("GET"),
            w!("/api/oauth/usage"),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            return Err("Falha ao criar requisição Claude".to_string());
        }
        let _request_guard = WinHttpGuard(request);

        let headers_utf16: Vec<u16> = format!(
            "Authorization: Bearer {access_token}\r\nanthropic-beta: oauth-2025-04-20\r\nContent-Type: application/json\r\n"
        )
        .encode_utf16()
        .collect();
        WinHttpAddRequestHeaders(request, &headers_utf16, WINHTTP_ADDREQ_FLAG_ADD)
            .map_err(|_| "Falha ao definir cabeçalhos HTTP".to_string())?;

        WinHttpSendRequest(request, None, None, 0, 0, 0)
            .map_err(|_| "Sem conexão com Claude".to_string())?;
        WinHttpReceiveResponse(request, std::ptr::null_mut())
            .map_err(|_| "Sem resposta do Claude".to_string())?;

        let mut status_code: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status_code as *mut u32).cast()),
            &mut status_len,
            std::ptr::null_mut(),
        );
        check_claude_status(status_code)?;

        let mut body = Vec::new();
        loop {
            let mut available: u32 = 0;
            WinHttpQueryDataAvailable(request, &mut available)
                .map_err(|_| "Erro ao ler resposta do Claude".to_string())?;
            if available == 0 {
                break;
            }
            let to_read = available.min(64 * 1024) as usize;
            let mut chunk = vec![0u8; to_read];
            let mut read_now: u32 = 0;
            WinHttpReadData(
                request,
                chunk.as_mut_ptr().cast(),
                to_read as u32,
                &mut read_now,
            )
            .map_err(|_| "Erro ao ler dados do Claude".to_string())?;
            if read_now == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read_now as usize]);
            if body.len() > 256 * 1024 {
                break;
            }
        }
        String::from_utf8(body).map_err(|_| "Resposta UTF-8 inválida do Claude".to_string())
    }
}

#[cfg(target_os = "macos")]
fn fetch_claude_usage_json(access_token: &str) -> Result<String, String> {
    let (status_code, body) = crate::macos::http::get(
        "https://api.anthropic.com/api/oauth/usage",
        &[
            ("User-Agent", "claude-code/2.1.0"),
            ("Authorization", &format!("Bearer {access_token}")),
            ("anthropic-beta", "oauth-2025-04-20"),
            ("Content-Type", "application/json"),
        ],
    )
    .ok_or("Sem conexão com Claude")?;
    check_claude_status(status_code)?;
    String::from_utf8(body).map_err(|_| "Resposta UTF-8 inválida do Claude".to_string())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn fetch_claude_usage_json(_access_token: &str) -> Result<String, String> {
    Err("Coleta HTTP indisponível neste sistema".to_string())
}

// ---------- Codex local fallback (session rollout JSONL) ----------
// The live read goes through the official CLI (`codex.rs`). These files only hold the
// limits from the last turn, and newer CLIs keep sessions elsewhere.

#[derive(Debug, Deserialize)]
struct CodexRolloutLine {
    payload: Option<CodexRolloutPayload>,
    rate_limits: Option<CodexRateLimits>,
}

#[derive(Debug, Deserialize)]
struct CodexRolloutPayload {
    rate_limits: Option<CodexRateLimits>,
}

/// Rollout files use snake_case; the CLI's `account/rateLimits/read` uses camelCase.
#[derive(Debug, Deserialize)]
pub struct CodexRateLimits {
    primary: Option<CodexBucket>,
    secondary: Option<CodexBucket>,
    #[serde(alias = "planType")]
    plan_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CodexBucket {
    #[serde(alias = "usedPercent")]
    used_percent: f32,
    #[serde(alias = "windowDurationMins")]
    window_minutes: Option<u32>,
    #[serde(alias = "resetsAt")]
    resets_at: Option<i64>,
}

/// A session file older than the five-hour window cannot tell the current limits.
const CODEX_FILE_MAX_AGE_SECS: i64 = 5 * 3600;
pub const CODEX_LOCAL_NOTE: &str = concat!("Dados do último uso do Codex neste ", computer!());

fn collect_codex(codex_home: &Path, now_unix: i64, offset_secs: i64) -> ProviderUsage {
    let sessions_root = codex_home.join("sessions");
    let mut files = Vec::new();
    collect_jsonl_files(&sessions_root, &mut files);
    files.sort_by_key(|a| std::cmp::Reverse(a.1));

    let fresh = |mtime: &SystemTime| {
        mtime
            .duration_since(UNIX_EPOCH)
            .is_ok_and(|d| now_unix - d.as_secs() as i64 <= CODEX_FILE_MAX_AGE_SECS)
    };
    for (path, _) in files.into_iter().take_while(|(_, m)| fresh(m)).take(12) {
        if let Ok(content) = fs::read_to_string(&path)
            && let Some(mut usage) = parse_codex_rollout_jsonl(&content, now_unix, offset_secs)
        {
            usage.status_note = Some(CODEX_LOCAL_NOTE.into());
            return usage;
        }
    }

    ProviderUsage::unavailable(Provider::Codex, "Sem sessões recentes do Codex")
}

fn collect_jsonl_files(dir: &Path, out: &mut Vec<(PathBuf, SystemTime)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_jsonl_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "jsonl")
            && let Ok(meta) = entry.metadata()
            && let Ok(mtime) = meta.modified()
        {
            out.push((path, mtime));
        }
    }
}

pub fn parse_codex_rollout_jsonl(
    content: &str,
    now_unix: i64,
    offset_secs: i64,
) -> Option<ProviderUsage> {
    for line in content.lines().rev() {
        if !line.contains("\"rate_limits\"") {
            continue;
        }
        let Ok(parsed) = serde_json::from_str::<CodexRolloutLine>(line) else {
            continue;
        };
        let Some(rl) = parsed
            .payload
            .and_then(|p| p.rate_limits)
            .or(parsed.rate_limits)
        else {
            continue;
        };
        if let Some(usage) = codex_usage(rl, now_unix, offset_secs) {
            return Some(usage);
        }
    }
    None
}

/// Turns one Codex rate-limit snapshot into the cat's metrics. `None` when it has no window.
pub fn codex_usage(rl: CodexRateLimits, now_unix: i64, offset_secs: i64) -> Option<ProviderUsage> {
    let plan = rl
        .plan_type
        .as_deref()
        .map(format_plan_name)
        .filter(|s| !s.is_empty());

    let mut metrics = Vec::new();
    if let Some(primary) = rl.primary {
        let (label, short) = match primary.window_minutes {
            Some(300) | None => ("Sessão de 5 horas".to_string(), "sessão".to_string()),
            Some(mins) if mins % 60 == 0 => (
                format!("Sessão de {} horas", mins / 60),
                "sessão".to_string(),
            ),
            Some(mins) => (format!("Janela ({mins} min)"), "sessão".to_string()),
        };
        let (pct, reset) = match primary.resets_at {
            Some(ts) if ts <= now_unix => (0.0, "Janela resetada".to_string()),
            Some(ts) => (
                primary.used_percent,
                format_reset_timestamp(ts, now_unix, offset_secs),
            ),
            None => (primary.used_percent, "Em andamento".to_string()),
        };
        metrics.push(LimitMetric::new(label, short, pct, reset));
    }
    if let Some(secondary) = rl.secondary {
        let (label, short) = match secondary.window_minutes {
            Some(10_080) | None => ("Semanal".to_string(), "semanal".to_string()),
            Some(mins) if mins % 1_440 == 0 => {
                (format!("{} dias", mins / 1_440), "semanal".to_string())
            }
            Some(mins) => (format!("Janela ({mins} min)"), "semanal".to_string()),
        };
        let (pct, reset) = match secondary.resets_at {
            Some(ts) if ts <= now_unix => (0.0, "Janela resetada".to_string()),
            Some(ts) => (
                secondary.used_percent,
                format_reset_timestamp(ts, now_unix, offset_secs),
            ),
            None => (secondary.used_percent, "Em andamento".to_string()),
        };
        metrics.push(LimitMetric::new(label, short, pct, reset));
    }

    (!metrics.is_empty()).then_some(ProviderUsage {
        provider: Provider::Codex,
        plan,
        metrics,
        status_note: None,
    })
}

// ---------- Antigravity CLI and manual snapshots ----------

#[derive(Debug, Deserialize)]
struct AntigravitySnapshotFile {
    plan: Option<String>,
    tier: Option<String>,
    metrics: Option<Vec<AntigravityMetricEntry>>,
    quotas: Option<Vec<AntigravityMetricEntry>>,
    models: Option<Vec<AntigravityMetricEntry>>,
    groups: Option<Vec<AntigravityGroup>>,
    data: Option<AntigravityDataEnvelope>,
    command: Option<AntigravityCommandEnvelope>,
}

#[derive(Debug, Deserialize)]
struct AntigravityCommandEnvelope {
    data: Option<AntigravityDataEnvelope>,
}

#[derive(Debug, Deserialize)]
struct AntigravityDataEnvelope {
    plan: Option<String>,
    tier: Option<String>,
    groups: Option<Vec<AntigravityGroup>>,
}

#[derive(Debug, Deserialize)]
struct AntigravityGroup {
    #[serde(alias = "displayName", alias = "group_name", alias = "name")]
    display_name: Option<String>,
    buckets: Option<Vec<AntigravityBucket>>,
}

#[derive(Debug, Deserialize)]
struct AntigravityBucket {
    #[serde(alias = "bucketId", alias = "modelId", alias = "model_id")]
    bucket_id: Option<String>,
    window: Option<String>,
    label: Option<String>,
    #[serde(alias = "remainingFraction")]
    remaining_fraction: Option<f32>,
    #[serde(alias = "remainingPercent")]
    remaining_percent: Option<f32>,
    #[serde(alias = "usedPercent")]
    used_percent: Option<f32>,
    #[serde(alias = "resetTime", alias = "resetsAt")]
    reset_time: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AntigravityMetricEntry {
    label: Option<String>,
    name: Option<String>,
    model: Option<String>,
    used_percent: Option<f32>,
    remaining_percent: Option<f32>,
    #[serde(alias = "remainingFraction")]
    remaining_fraction: Option<f32>,
    #[serde(alias = "reset_time", alias = "resetTime")]
    resets_at: Option<String>,
    reset_display: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AntigravitySource {
    Cli,
    Manual,
}

fn pool_from_text(text: &str) -> MetricPool {
    let lower = text.to_ascii_lowercase();
    let claude = lower.contains("claude");
    let codex = lower.contains("gpt") || lower.contains("codex") || lower.contains("openai");
    if claude || codex {
        MetricPool::ThirdParty { claude, codex }
    } else {
        MetricPool::Native
    }
}

fn antigravity_bucket_pool(group_name: Option<&str>, bucket: &AntigravityBucket) -> MetricPool {
    if let Some(name) = group_name {
        let pool = pool_from_text(name);
        if pool != MetricPool::Native {
            return pool;
        }
    }
    if let Some(label) = bucket.label.as_deref() {
        let pool = pool_from_text(label);
        if pool != MetricPool::Native {
            return pool;
        }
    }
    if let Some(id) = bucket.bucket_id.as_deref() {
        let pool = pool_from_text(id);
        if pool != MetricPool::Native {
            return pool;
        }
        let lower = id.trim().to_ascii_lowercase();
        if lower == "3p" || lower.starts_with("3p-") || lower.starts_with("3p_") {
            return MetricPool::ThirdParty {
                claude: true,
                codex: true,
            };
        }
    }
    MetricPool::Native
}

fn format_antigravity_bucket_label(group_name: Option<&str>, bucket: &AntigravityBucket) -> String {
    if let Some(lbl) = bucket.label.as_deref().filter(|s| !s.trim().is_empty()) {
        return lbl.to_string();
    }
    let window_lower = bucket.window.as_deref().map(str::to_ascii_lowercase);
    let window_pt = match window_lower.as_deref() {
        Some("5h" | "five_hour" | "session") => Some("5h"),
        Some("weekly" | "7d" | "seven_day") => Some("Semanal"),
        Some(other) if !other.is_empty() => Some(other),
        _ => None,
    };
    let base = group_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| bucket.bucket_id.as_deref().filter(|s| !s.is_empty()))
        .unwrap_or("Cota do modelo");
    let short_base = if base.eq_ignore_ascii_case("Gemini Models") {
        "Gemini"
    } else if base.eq_ignore_ascii_case("Claude and GPT models") {
        "Claude / GPT"
    } else {
        base
    };
    match window_pt {
        Some(w) => format!("{short_base} ({w})"),
        None => short_base.to_string(),
    }
}

fn metric_from_reset(
    label: String,
    pct: f32,
    reset_display: Option<String>,
    resets_at: Option<&str>,
    now_unix: i64,
    offset_secs: i64,
    source: AntigravitySource,
) -> LimitMetric {
    let (effective_pct, reset) = if let Some(display) = reset_display {
        (pct, display)
    } else if let Some(ts) = resets_at.and_then(parse_iso8601_unix) {
        if ts <= 0 {
            // `agy usage --json` reports Unix epoch `1970-01-01T00:00:00Z` for untouched buckets.
            (pct, "Sem uso ativo".to_string())
        } else if ts <= now_unix {
            (0.0, "Janela resetada".to_string())
        } else {
            (pct, format_reset_timestamp(ts, now_unix, offset_secs))
        }
    } else {
        let fallback = match source {
            AntigravitySource::Cli if pct <= 0.0 => "Sem uso ativo",
            AntigravitySource::Cli => "Em andamento",
            AntigravitySource::Manual => "Cota importada",
        };
        (pct, fallback.to_string())
    };
    let short = if label.ends_with("(Semanal)") {
        "semanal"
    } else if label.ends_with("(5h)") {
        "5h"
    } else {
        "cota"
    };
    LimitMetric::new(label, short, effective_pct, reset)
}

pub fn parse_antigravity_cli_json(
    raw: &str,
    now_unix: i64,
    offset_secs: i64,
) -> Result<ProviderUsage, String> {
    parse_antigravity_json_with_source(raw, now_unix, offset_secs, AntigravitySource::Cli)
}

pub fn parse_antigravity_json(
    raw: &str,
    now_unix: i64,
    offset_secs: i64,
) -> Result<ProviderUsage, String> {
    parse_antigravity_json_with_source(raw, now_unix, offset_secs, AntigravitySource::Manual)
}

fn parse_antigravity_json_with_source(
    raw: &str,
    now_unix: i64,
    offset_secs: i64,
    source: AntigravitySource,
) -> Result<ProviderUsage, String> {
    let parsed =
        serde_json::from_str::<AntigravitySnapshotFile>(raw.trim_start_matches('\u{feff}'))
            .map_err(|_| "Arquivo de cota inválido".to_string())?;

    let envelope = parsed.command.and_then(|c| c.data).or(parsed.data);
    let plan = parsed
        .plan
        .or(parsed.tier)
        .or_else(|| {
            envelope
                .as_ref()
                .and_then(|d| d.plan.clone().or_else(|| d.tier.clone()))
        })
        .as_deref()
        .map(format_plan_name)
        .filter(|s| !s.is_empty());

    // 1) Official `agy usage --json` structure: `command.data.groups[].buckets[]` (or `data.groups` / `groups`).
    if let Some(groups) = envelope.and_then(|d| d.groups).or(parsed.groups) {
        let mut metrics = Vec::new();
        for group in groups {
            let group_name = group.display_name.as_deref();
            let mut group_metrics: Vec<LimitMetric> = group
                .buckets
                .unwrap_or_default()
                .into_iter()
                .filter_map(|bucket| {
                    let pct = bucket
                        .used_percent
                        .or_else(|| {
                            bucket
                                .remaining_fraction
                                .map(|f| ((1.0 - f) * 100.0).clamp(0.0, 100.0))
                        })
                        .or_else(|| {
                            bucket
                                .remaining_percent
                                .map(|rem| (100.0 - rem).clamp(0.0, 100.0))
                        })?;
                    let label = format_antigravity_bucket_label(group_name, &bucket);
                    let pool = antigravity_bucket_pool(group_name, &bucket);
                    Some(
                        metric_from_reset(
                            label,
                            pct,
                            None,
                            bucket.reset_time.as_deref(),
                            now_unix,
                            offset_secs,
                            source,
                        )
                        .with_pool(pool),
                    )
                })
                .collect();

            // The CLI may return the weekly window first. Match the other providers.
            group_metrics.sort_by_key(|m| m.label.ends_with("(Semanal)"));
            metrics.extend(group_metrics);
        }
        if !metrics.is_empty() {
            return Ok(ProviderUsage {
                provider: Provider::Antigravity,
                plan,
                metrics,
                status_note: None,
            });
        }
    }

    // 2) Flat TokenKitty snapshot / simplified `quotas` or `models` list.
    let entries = parsed
        .metrics
        .or(parsed.quotas)
        .or(parsed.models)
        .unwrap_or_default();

    let metrics: Vec<LimitMetric> = entries
        .into_iter()
        .filter_map(|entry| {
            let pct = entry
                .used_percent
                .or_else(|| {
                    entry
                        .remaining_fraction
                        .map(|f| ((1.0 - f) * 100.0).clamp(0.0, 100.0))
                })
                .or_else(|| {
                    entry
                        .remaining_percent
                        .map(|rem| (100.0 - rem).clamp(0.0, 100.0))
                })?;
            let label = entry
                .label
                .or(entry.name)
                .or(entry.model)
                .unwrap_or_else(|| "Cota do modelo".to_string());
            let pool = pool_from_text(&label);
            Some(
                metric_from_reset(
                    label,
                    pct,
                    entry.reset_display,
                    entry.resets_at.as_deref(),
                    now_unix,
                    offset_secs,
                    source,
                )
                .with_pool(pool),
            )
        })
        .collect();

    if metrics.is_empty() {
        return Err("Nenhuma métrica de cota encontrada no JSON".to_string());
    }

    Ok(ProviderUsage {
        provider: Provider::Antigravity,
        plan,
        metrics,
        status_note: None,
    })
}

/// Validates and imports a user-supplied Antigravity quota JSON file atomically using a unique temp file.
pub fn import_antigravity_file(src: &Path, dst: &Path) -> Result<ProviderUsage, String> {
    import_antigravity_file_at(src, dst, now_unix_secs(), local_utc_offset_secs())
}

pub fn import_antigravity_file_at(
    src: &Path,
    dst: &Path,
    now_unix: i64,
    offset_secs: i64,
) -> Result<ProviderUsage, String> {
    let raw = fs::read_to_string(src).map_err(|e| format!("Falha ao ler arquivo: {e}"))?;
    let usage = parse_antigravity_json(&raw, now_unix, offset_secs)?;
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Falha ao criar pasta: {e}"))?;
    }
    let seq = IMPORT_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = dst
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("antigravity-quota.json");
    let tmp = dst.with_file_name(format!("{file_name}.{}.{seq}.tmp", std::process::id()));
    fs::write(&tmp, &raw).map_err(|e| format!("Falha ao gravar arquivo temporário: {e}"))?;
    if let Err(e) = fs::rename(&tmp, dst) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Falha ao salvar cota importada: {e}"));
    }
    Ok(usage)
}

pub fn antigravity_snapshot_path() -> PathBuf {
    app_data_dir().join("antigravity-quota.json")
}

pub fn collect_antigravity(path: &Path, now_unix: i64, offset_secs: i64) -> ProviderUsage {
    let Ok(raw) = fs::read_to_string(path) else {
        return ProviderUsage::unavailable(Provider::Antigravity, "Arquivo de cota indisponível");
    };
    match parse_antigravity_json(&raw, now_unix, offset_secs) {
        Ok(mut usage) => {
            usage.status_note = Some("Importação manual · sem sincronização".into());
            usage
        }
        Err(note) => ProviderUsage::unavailable(Provider::Antigravity, note),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_claude_oauth_usage_shape() {
        let now = parse_iso8601_unix("2026-12-13T16:40:00+00:00").unwrap();
        let body = r#"{
            "five_hour": {"utilization": 3, "utilization_precise": 2.3, "resets_at": "2026-12-13T19:49:59.988996+00:00"},
            "seven_day": {"utilization": 16, "utilization_precise": 15.2, "resets_at": "2026-12-18T11:59:59.989016+00:00"}
        }"#;
        let usage = parse_claude_usage_response(body, Some("Pro".to_string()), now, -3 * 3600);
        assert_eq!(usage.plan.as_deref(), Some("Pro"));
        assert_eq!(usage.metrics.len(), 2);
        assert_eq!(usage.metrics[0].used_percent, 2.3);
        assert_eq!(usage.metrics[0].rounded_percent(usage.provider), 3);
        assert_eq!(usage.metrics[0].reset_display, "Reseta 16:50");
        assert_eq!(usage.metrics[1].used_percent, 15.2);
        assert_eq!(usage.metrics[1].rounded_percent(usage.provider), 16);
        assert_eq!(usage.metrics[1].reset_display, "Reseta sex 09:00");
    }

    #[test]
    fn parses_real_codex_rollout_jsonl_picking_latest_rate_limits() {
        let now = 1_797_170_000;
        let jsonl = concat!(
            "{\"payload\":{\"rate_limits\":{\"primary\":{\"used_percent\":12,\"window_minutes\":300,\"resets_at\":1797181424},\"secondary\":{\"used_percent\":10,\"window_minutes\":10080,\"resets_at\":1797715786},\"plan_type\":\"plus\"}}}\n",
            "{\"type\":\"other\"}\n",
            "{\"payload\":{\"rate_limits\":{\"primary\":{\"used_percent\":63,\"window_minutes\":300,\"resets_at\":1797181424},\"secondary\":{\"used_percent\":15,\"window_minutes\":10080,\"resets_at\":1797715786},\"plan_type\":\"plus\"}}}\n"
        );
        let usage = parse_codex_rollout_jsonl(jsonl, now, -3 * 3600).unwrap();
        assert_eq!(usage.plan.as_deref(), Some("Plus"));
        assert_eq!(usage.metrics.len(), 2);
        assert_eq!(usage.metrics[0].label, "Sessão de 5 horas");
        assert_eq!(usage.metrics[0].rounded_percent(usage.provider), 63);
        assert_eq!(usage.metrics[1].label, "Semanal");
        assert_eq!(usage.metrics[1].rounded_percent(usage.provider), 15);
    }

    #[test]
    fn expired_codex_window_resets_stale_percentage_to_zero() {
        let now_after_primary_reset = 1_797_182_000;
        let jsonl = "{\"payload\":{\"rate_limits\":{\"primary\":{\"used_percent\":63,\"window_minutes\":300,\"resets_at\":1797181424},\"secondary\":{\"used_percent\":15,\"window_minutes\":10080,\"resets_at\":1797715786},\"plan_type\":\"plus\"}}}\n";
        let usage = parse_codex_rollout_jsonl(jsonl, now_after_primary_reset, -3 * 3600).unwrap();
        assert_eq!(usage.metrics[0].rounded_percent(usage.provider), 0);
        assert_eq!(usage.metrics[0].reset_display, "Janela resetada");
        assert_eq!(usage.metrics[1].rounded_percent(usage.provider), 15);
    }

    #[test]
    fn codex_session_files_only_count_while_their_window_can_be_current() {
        let dir = std::env::temp_dir().join(format!("tokenkitty-codex-age-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let day = dir.join("sessions").join("2026").join("12").join("14");
        fs::create_dir_all(&day).unwrap();
        let file = day.join("rollout.jsonl");
        fs::write(&file, "{\"payload\":{\"rate_limits\":{\"primary\":{\"used_percent\":20,\"window_minutes\":300,\"resets_at\":4000000000},\"secondary\":{\"used_percent\":30,\"window_minutes\":10080,\"resets_at\":4000000000}}}}\n").unwrap();
        let written = fs::metadata(&file)
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;

        let recent = collect_codex(&dir, written + 60, 0);
        assert_eq!(recent.metrics.len(), 2);
        // Copied from a file, never presented as a live read.
        assert_eq!(recent.status_note.as_deref(), Some(CODEX_LOCAL_NOTE));

        let old = collect_codex(&dir, written + CODEX_FILE_MAX_AGE_SECS + 60, 0);
        assert!(old.metrics.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn gemini_reports_both_windows_without_assuming_a_plan() {
        let raw = r#"{"command":{"status":"success","data":{"groups":[
            {"display_name":"Gemini Models","buckets":[
                {"window":"weekly","remaining_fraction":0.19},
                {"window":"5h","remaining_fraction":0.95}
            ]}
        ]}}}"#;
        let usage = parse_antigravity_json(raw, 0, 0).unwrap();
        assert_eq!(usage.metrics.len(), 2);
        assert_eq!(usage.metrics[0].label, "Gemini (5h)");
        assert_eq!(usage.metrics[0].rounded_percent(usage.provider), 5);
        assert_eq!(usage.metrics[1].label, "Gemini (Semanal)");
        assert_eq!(usage.metrics[1].rounded_percent(usage.provider), 81);
        assert!(usage.plan.is_none());
    }

    #[test]
    fn claude_without_a_usable_login_asks_to_sign_in() {
        let home = std::env::temp_dir().join(format!("tokenkitty-claude-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let now = 1_797_170_000;
        assert_eq!(read_claude(&home, now, 0), ClaudeRead::SignIn);

        fs::create_dir_all(home.join(".claude")).unwrap();
        let cred = home.join(".claude/.credentials.json");
        for file in [
            "not json",
            "{}",
            r#"{"claudeAiOauth":{"subscriptionType":"pro"}}"#,
            r#"{"claudeAiOauth":{"accessToken":"  ","subscriptionType":"pro"}}"#,
            // Synthetic token that expired before `now`, so no request is made.
            r#"{"claudeAiOauth":{"accessToken":"test-token","expiresAt":1797160000000}}"#,
        ] {
            fs::write(&cred, file).unwrap();
            assert_eq!(read_claude(&home, now, 0), ClaudeRead::SignIn, "{file}");
        }
        let usage = collect_claude(&home, now, 0);
        assert_eq!(usage.status_note.as_deref(), Some(CLAUDE_SIGN_IN_NOTE));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn claude_http_status_says_what_the_user_must_do() {
        assert_eq!(check_claude_status(200), Ok(()));
        for rejected in [401, 403] {
            assert_eq!(
                check_claude_status(rejected),
                Err(CLAUDE_UNAUTHORIZED.to_string())
            );
        }
        assert!(check_claude_status(429).unwrap_err().contains("429"));
        // A redirect is never followed with the token, so it shows up as a failure too.
        assert!(check_claude_status(302).unwrap_err().contains("302"));
    }

    #[test]
    fn legacy_limitten_folder_moves_to_tokenkitty_once() {
        let base = std::env::temp_dir().join(format!("tokenkitty-migrate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("Limitten")).unwrap();
        fs::write(base.join("Limitten/config.json"), "{}").unwrap();

        migrate_legacy_dir(&base);
        assert!(!base.join("Limitten").exists());
        assert_eq!(
            fs::read_to_string(base.join("TokenKitty/config.json")).unwrap(),
            "{}"
        );

        // A TokenKitty folder that already exists is never overwritten.
        fs::create_dir_all(base.join("Limitten")).unwrap();
        fs::write(base.join("Limitten/config.json"), "old").unwrap();
        migrate_legacy_dir(&base);
        assert_eq!(
            fs::read_to_string(base.join("TokenKitty/config.json")).unwrap(),
            "{}"
        );
        assert!(base.join("Limitten").exists());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn antigravity_collector_handles_missing_and_valid_snapshot_file() {
        let dir = std::env::temp_dir().join(format!("tokenkitty-ag-test-{}", std::process::id()));
        let path = dir.join("antigravity-quota.json");
        let _ = fs::remove_dir_all(&dir);

        let missing = collect_antigravity(&path, 1_797_170_000, -3 * 3600);
        assert!(missing.metrics.is_empty());
        assert!(missing.status_note.is_some());

        fs::create_dir_all(&dir).unwrap();
        fs::write(
            &path,
            r#"{"plan":"Pro","metrics":[{"label":"Cota do modelo","used_percent":41,"reset_display":"Reseta 15:20"}]}"#,
        )
        .unwrap();
        let loaded = collect_antigravity(&path, 1_797_170_000, -3 * 3600);
        assert_eq!(loaded.metrics.len(), 1);
        assert_eq!(loaded.metrics[0].rounded_percent(loaded.provider), 41);
        assert_eq!(loaded.metrics[0].reset_display, "Reseta 15:20");

        // Fixed deterministic clock (S8) so tests never depend on wall-clock expiration.
        let fixed_now = parse_iso8601_unix("2026-12-13T16:40:00+00:00").unwrap();
        let brt = -3 * 3600;

        // Supports UTF-8 BOM + real `agy usage --json` nested `command.data.groups[].buckets[]`
        // with `remaining_fraction` and `reset_time` (plus untouched epoch buckets).
        let agy_src = dir.join("agy-usage.json");
        fs::write(
            &agy_src,
            "\u{feff}{\"command\":{\"status\":\"success\",\"data\":{\"groups\":[{\"display_name\":\"Gemini Models\",\"buckets\":[{\"bucket_id\":\"gemini-5h\",\"window\":\"5h\",\"remaining_fraction\":0.59,\"reset_time\":\"2026-12-13T18:20:00Z\"},{\"bucket_id\":\"gemini-weekly\",\"window\":\"weekly\",\"remaining_fraction\":1.0,\"reset_time\":\"1970-01-01T00:00:00Z\"}]},{\"display_name\":\"Claude and GPT models\",\"buckets\":[{\"bucket_id\":\"3p-weekly\",\"window\":\"weekly\",\"remaining_fraction\":0.12,\"reset_time\":\"2026-12-18T18:00:00Z\"}]}]}}}",
        )
        .unwrap();
        let imported = import_antigravity_file_at(&agy_src, &path, fixed_now, brt).unwrap();
        assert_eq!(imported.metrics.len(), 3);
        assert_eq!(imported.metrics[0].label, "Gemini (5h)");
        assert_eq!(imported.metrics[0].pool, MetricPool::Native);
        assert_eq!(imported.metrics[0].rounded_percent(imported.provider), 41);
        assert_eq!(imported.metrics[0].reset_display, "Reseta 15:20");
        assert_eq!(imported.metrics[1].label, "Gemini (Semanal)");
        assert_eq!(imported.metrics[1].pool, MetricPool::Native);
        assert_eq!(imported.metrics[1].reset_display, "Sem uso ativo");
        assert_eq!(imported.metrics[2].label, "Claude / GPT (Semanal)");
        assert_eq!(
            imported.metrics[2].pool,
            MetricPool::ThirdParty {
                claude: true,
                codex: true
            }
        );
        assert_eq!(imported.metrics[2].rounded_percent(imported.provider), 88);

        let bad_src = dir.join("bad.json");
        fs::write(&bad_src, "{bad").unwrap();
        assert!(import_antigravity_file_at(&bad_src, &path, fixed_now, brt).is_err());
        // Existing valid snapshot remains intact after failed import.
        let still_ok = collect_antigravity(&path, fixed_now, brt);
        assert_eq!(still_ok.metrics.len(), 3);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn antigravity_cli_missing_reset_and_pool_classification() {
        let raw = r#"{"command":{"status":"success","data":{"groups":[
            {"display_name":"Gemini Models","buckets":[
                {"bucket_id":"gemini-5h","window":"5h","remaining_fraction":0.95}
            ]},
            {"display_name":"Claude and GPT models","buckets":[
                {"bucket_id":"3p-5h","window":"5h","remaining_fraction":1.0},
                {"bucket_id":"3p-weekly","window":"weekly","remaining_fraction":1.0}
            ]}
        ]}}}"#;

        let cli = parse_antigravity_cli_json(raw, 1_797_170_000, -3 * 3600).unwrap();
        assert_eq!(cli.metrics.len(), 3);
        assert_eq!(cli.metrics[0].pool, MetricPool::Native);
        assert_eq!(cli.metrics[0].reset_display, "Em andamento");
        assert_eq!(
            cli.metrics[1].pool,
            MetricPool::ThirdParty {
                claude: true,
                codex: true
            }
        );
        assert_eq!(cli.metrics[1].reset_display, "Sem uso ativo");
        assert_eq!(cli.metrics[2].reset_display, "Sem uso ativo");

        let manual = parse_antigravity_json(raw, 1_797_170_000, -3 * 3600).unwrap();
        assert_eq!(manual.metrics[1].reset_display, "Cota importada");
    }
}
