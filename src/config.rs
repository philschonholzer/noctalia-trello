use crate::i18n::tr;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use serde::Deserialize;

const MIN_INTERVAL: u64 = 60;
const MAX_INTERVAL: u64 = 3600;

#[derive(Debug, Default, Deserialize)]
struct Auth {
    api_key: Option<String>,
    token: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    #[serde(default = "default_interval")]
    refresh_interval: u64,
    open_command: Option<String>,
    #[serde(default)]
    auth: Auth,
    #[serde(default)]
    hidden_boards: Vec<String>,
}

fn default_interval() -> u64 {
    300
}

/// Legacy Trello API key and token. Without them the app uses the OAuth login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiKey {
    pub key: String,
    pub token: String,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub refresh_interval: Duration,
    pub open_command: Option<String>,
    pub api_key: Option<ApiKey>,
    /// Names of boards that are never shown, trimmed.
    pub hidden_boards: Vec<String>,
}

static OVERRIDE: OnceLock<PathBuf> = OnceLock::new();

/// Uses `path` instead of the default location (`--config`).
pub fn set_path(path: PathBuf) {
    let _ = OVERRIDE.set(path);
}

/// `--config`, else `$TRELLO_TRAY_CONFIG`, else `$XDG_CONFIG_HOME/trello-tray/config.toml`,
/// else `~/.config/trello-tray/config.toml` (also on macOS).
pub fn path() -> PathBuf {
    if let Some(p) = OVERRIDE.get() {
        return p.clone();
    }
    if let Some(p) = std::env::var_os("TRELLO_TRAY_CONFIG") {
        return PathBuf::from(p);
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
        .unwrap_or_default();
    base.join("trello-tray").join("config.toml")
}

pub fn load() -> Result<Config, String> {
    let path = path();
    let raw = std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "{} {}: {e}",
            tr("Cannot read", "Datei kann nicht gelesen werden:"),
            path.display()
        )
    })?;
    let raw: RawConfig = toml::from_str(&raw)
        .map_err(|e| format!("{} {}: {e}", tr("Invalid", "Ungültige Datei"), path.display()))?;

    let non_empty = |v: Option<String>| v.filter(|s| !s.trim().is_empty());
    let api_key = non_empty(std::env::var("TRELLO_API_KEY").ok()).or(non_empty(raw.auth.api_key));
    let token = non_empty(std::env::var("TRELLO_TOKEN").ok()).or(non_empty(raw.auth.token));
    let api_key = match (api_key, token) {
        (Some(key), Some(token)) => Some(ApiKey { key, token }),
        (None, None) => None,
        _ => {
            return Err(tr(
                "Set both auth.api_key and auth.token (or TRELLO_API_KEY and \
                        TRELLO_TOKEN), or remove them to log in with your browser.",
                "Setze auth.api_key und auth.token (oder TRELLO_API_KEY und \
                        TRELLO_TOKEN), oder entferne beide, um dich im Browser anzumelden.",
            )
            .into());
        }
    };

    let hidden_boards = raw
        .hidden_boards
        .iter()
        .map(|b| b.trim().to_owned())
        .filter(|b| !b.is_empty())
        .collect();

    Ok(Config {
        refresh_interval: Duration::from_secs(
            raw.refresh_interval.clamp(MIN_INTERVAL, MAX_INTERVAL),
        ),
        open_command: non_empty(raw.open_command),
        api_key,
        hidden_boards,
    })
}
