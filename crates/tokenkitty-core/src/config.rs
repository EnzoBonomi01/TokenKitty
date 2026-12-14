use crate::breed::{CatBreed, CatCoat, format_hex_color, parse_hex_color};
use crate::usage::Provider;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Longest cat name accepted by "Personalizar gatinho" (Figma counter `n/16`).
pub const MAX_CAT_NAME_CHARS: usize = 16;

/// Name shown in the popup while the user has not named the cat yet.
pub const DEFAULT_CAT_NAME: &str = "Gatinho";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AntigravityMode {
    #[default]
    Off,
    Automatic,
    Manual,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Providers {
    pub claude: bool,
    pub codex: bool,
    pub antigravity: AntigravityMode,
    /// Providers the user disconnected. Automatic detection never turns these back on.
    pub declined: Declined,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Declined {
    pub claude: bool,
    pub codex: bool,
    pub antigravity: bool,
}

impl Providers {
    pub fn enabled(self, provider: Provider) -> bool {
        match provider {
            Provider::Claude => self.claude,
            Provider::Codex => self.codex,
            Provider::Antigravity => self.antigravity != AntigravityMode::Off,
        }
    }

    pub fn declined(self, provider: Provider) -> bool {
        match provider {
            Provider::Claude => self.declined.claude,
            Provider::Codex => self.declined.codex,
            Provider::Antigravity => self.declined.antigravity,
        }
    }

    pub fn set_declined(&mut self, provider: Provider, declined: bool) {
        match provider {
            Provider::Claude => self.declined.claude = declined,
            Provider::Codex => self.declined.codex = declined,
            Provider::Antigravity => self.declined.antigravity = declined,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub breed: CatBreed,
    /// `#RRGGBB` fur color chosen under "Outra cor"; overrides `breed` when valid.
    pub custom_color: Option<String>,
    pub cat_name: String,
    /// Set once the first-run welcome balloon was dismissed.
    pub onboarding_done: bool,
    pub hide_on_fullscreen: bool,
    pub auto_start: bool,
    pub last_x: Option<i32>,
    /// None until the first provider setup, including upgrades from the original widget.
    pub providers: Option<Providers>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            breed: CatBreed::GrayTabby,
            custom_color: None,
            cat_name: String::new(),
            onboarding_done: false,
            hide_on_fullscreen: true,
            auto_start: false,
            last_x: None,
            providers: None,
        }
    }
}

/// Trims, drops control characters and caps the name at [`MAX_CAT_NAME_CHARS`].
pub fn sanitize_cat_name(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_CAT_NAME_CHARS)
        .collect::<String>()
        .trim_end()
        .to_string()
}

impl AppConfig {
    /// The coat the cat is drawn with: the custom color when set and valid, else the breed.
    pub fn coat(&self) -> CatCoat {
        self.custom_color
            .as_deref()
            .and_then(parse_hex_color)
            .map_or(CatCoat::Breed(self.breed), CatCoat::Custom)
    }

    pub fn set_coat(&mut self, coat: CatCoat) {
        match coat {
            CatCoat::Breed(breed) => {
                self.breed = breed;
                self.custom_color = None;
            }
            CatCoat::Custom(color) => self.custom_color = Some(format_hex_color(color)),
        }
    }

    /// Name shown in the popup and tray tooltip; falls back to [`DEFAULT_CAT_NAME`].
    pub fn display_name(&self) -> String {
        let name = sanitize_cat_name(&self.cat_name);
        if name.is_empty() {
            DEFAULT_CAT_NAME.to_string()
        } else {
            name
        }
    }

    /// Loads configuration from disk, returning defaults if missing or unreadable.
    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(raw.trim_start_matches('\u{feff}')).unwrap_or_default()
    }

    /// Saves configuration atomically via sibling temp file + rename.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = serde_json::to_string_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config.json");
        let tmp = path.with_file_name(format!("{file_name}.{}.{seq}.tmp", std::process::id()));
        fs::write(&tmp, body)?;
        if let Err(err) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrips_and_recovers_from_corrupt_json() {
        let dir = std::env::temp_dir().join(format!("tokenkitty-cfg-test-{}", std::process::id()));
        let path = dir.join("config.json");

        let cfg = AppConfig {
            breed: CatBreed::Calico,
            custom_color: Some("#9B8CE0".into()),
            cat_name: "Lilás".into(),
            onboarding_done: true,
            hide_on_fullscreen: false,
            auto_start: true,
            last_x: Some(742),
            providers: Some(Providers {
                codex: true,
                antigravity: AntigravityMode::Automatic,
                ..Default::default()
            }),
        };
        cfg.save_to(&path).unwrap();
        assert_eq!(AppConfig::load_from(&path), cfg);

        fs::write(&path, "{ not valid json").unwrap();
        assert_eq!(AppConfig::load_from(&path), AppConfig::default());

        // S10: failed rename (destination is a directory) cleans up its temporary file.
        let dir_target = dir.join("as-dir");
        fs::create_dir_all(&dir_target).unwrap();
        assert!(cfg.save_to(&dir_target).is_err());
        let leftover_tmps: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftover_tmps.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_from_previous_version_gets_new_fields_defaulted() {
        let old = r#"{"breed":"tuxedo","hide_on_fullscreen":true,"auto_start":false,"last_x":10}"#;
        let cfg: AppConfig = serde_json::from_str(old).unwrap();
        assert_eq!(cfg.breed, CatBreed::Tuxedo);
        assert_eq!(cfg.custom_color, None);
        assert_eq!(cfg.cat_name, "");
        assert!(!cfg.onboarding_done);
        assert_eq!(cfg.coat(), CatCoat::Breed(CatBreed::Tuxedo));
        assert_eq!(cfg.display_name(), DEFAULT_CAT_NAME);

        let before_declined = r#"{"providers":{"claude":true,"codex":false,"antigravity":"off"}}"#;
        let providers = serde_json::from_str::<AppConfig>(before_declined)
            .unwrap()
            .providers
            .unwrap();
        assert!(providers.claude);
        assert!(!Provider::ALL.into_iter().any(|p| providers.declined(p)));
    }

    #[test]
    fn coat_switches_between_breed_and_custom_color() {
        let mut cfg = AppConfig::default();
        let lilac = crate::breed::Rgba::rgb(0x9b, 0x8c, 0xe0);
        cfg.set_coat(CatCoat::Custom(lilac));
        assert_eq!(cfg.custom_color.as_deref(), Some("#9B8CE0"));
        assert_eq!(cfg.coat(), CatCoat::Custom(lilac));

        cfg.set_coat(CatCoat::Breed(CatBreed::Black));
        assert_eq!(cfg.custom_color, None);
        assert_eq!(cfg.coat(), CatCoat::Breed(CatBreed::Black));

        // A hand-edited invalid color falls back to the breed instead of failing.
        cfg.custom_color = Some("roxo".into());
        assert_eq!(cfg.coat(), CatCoat::Breed(CatBreed::Black));
    }

    #[test]
    fn cat_name_is_trimmed_cleaned_and_capped() {
        assert_eq!(sanitize_cat_name("  Mingau \n"), "Mingau");
        assert_eq!(sanitize_cat_name("Mi\u{7}ngau"), "Mingau");
        assert_eq!(
            sanitize_cat_name("Bartolomeu Lindinho III"),
            "Bartolomeu Lindi"
        );
        assert_eq!(sanitize_cat_name("Lilás").chars().count(), 5);
        let mut cfg = AppConfig {
            cat_name: "   ".into(),
            ..AppConfig::default()
        };
        assert_eq!(cfg.display_name(), "Gatinho");
        cfg.cat_name = " Mingau ".into();
        assert_eq!(cfg.display_name(), "Mingau");
    }
}
