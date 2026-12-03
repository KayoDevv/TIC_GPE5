//! Shared constants, user settings persistence, and DTOs for the Charon desktop shell.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_API_BASE_URL: &str = "http://localhost:8000";
pub const MAX_UPLOAD_BYTES: u64 = 35 * 1024 * 1024;
pub const VERDICT_TIMEOUT_SECS: u64 = 340;
pub const VERDICT_CACHE_TTL_SECS: u64 = 7_200;
pub const MAX_HISTORY_ENTRIES: usize = 20;
pub const ANONYMOUS_TOKEN: &str = "anonymous";
pub const DEFAULT_DESKTOP_SENDER: &str = "desktop-agent@charon.local";
pub const STATE_EVENT_NAME: &str = "charon://state-updated";
pub const DRAG_STATE_EVENT_NAME: &str = "charon://drag-state";
pub const MAIN_WINDOW_LABEL: &str = "main";
const CONFIG_FILE_NAME: &str = "config.json";
const HISTORY_FILE_NAME: &str = "history.json";
const APP_DIR_NAME: &str = "charon-desktop";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VerdictDecision {
    Allowed,
    Blocked,
    Warning,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SessionPhase {
    Idle,
    Analyzing,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum QuarantineStatus {
    None,
    Quarantined,
    Released,
    Deleted,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TechnicalSummary {
    pub ml_layer_score: Option<i64>,
    pub sandbox_layer_iocs: Option<Vec<serde_json::Value>>,
    pub sandbox_layer_timeout: Option<bool>,
    pub llm_layer_malicious: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VerdictMessage {
    pub job_id: String,
    pub final_decision: VerdictDecision,
    pub user_explanation: Option<String>,
    pub technical_summary: Option<TechnicalSummary>,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionFile {
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisSnapshot {
    pub phase: SessionPhase,
    pub file: Option<SessionFile>,
    pub started_at: Option<u64>,
    pub verdict: Option<VerdictMessage>,
    pub job_id: Option<String>,
    pub timed_out: bool,
    pub error: Option<String>,
    pub quarantine_id: Option<String>,
    pub quarantine_status: QuarantineStatus,
    pub released_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryEntry {
    pub name: String,
    pub decision: VerdictDecision,
    pub score: Option<i64>,
    pub time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DesktopConfig {
    pub api_base_url: String,
    pub theme: Theme,
    pub watcher_enabled: bool,
    pub watched_folders: Vec<String>,
    pub app_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DesktopStatePayload {
    pub jobs: Vec<AnalysisSnapshot>,
    pub history: Vec<HistoryEntry>,
    pub watcher_enabled: bool,
}

impl Default for DesktopConfig {
    fn default() -> Self {
        Self {
            api_base_url: std::env::var("CHARON_API_BASE_URL")
                .unwrap_or_else(|_| DEFAULT_API_BASE_URL.to_string()),
            theme: Theme::Light,
            watcher_enabled: true,
            watched_folders: default_watched_folders(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }
}

pub fn default_watched_folders() -> Vec<String> {
    dirs::download_dir()
        .map(|path| vec![path.to_string_lossy().into_owned()])
        .unwrap_or_default()
}

pub fn app_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join(APP_DIR_NAME)
}

pub fn load_config_from(dir: &Path) -> DesktopConfig {
    let path = dir.join(CONFIG_FILE_NAME);
    let Ok(raw) = fs::read_to_string(&path) else {
        return DesktopConfig::default();
    };

    serde_json::from_str::<DesktopConfig>(&raw)
        .map(|mut config| {
            config.app_version = env!("CARGO_PKG_VERSION").to_string();
            config
        })
        .unwrap_or_default()
}

pub fn save_config_to(dir: &Path, config: &DesktopConfig) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|err| format!("Failed to create config directory: {err}"))?;
    let serialized = serde_json::to_string_pretty(config)
        .map_err(|err| format!("Failed to serialise desktop config: {err}"))?;
    fs::write(dir.join(CONFIG_FILE_NAME), serialized)
        .map_err(|err| format!("Failed to persist desktop config: {err}"))
}

pub fn load_history_from(dir: &Path) -> Vec<HistoryEntry> {
    let path = dir.join(HISTORY_FILE_NAME);
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };

    let mut entries = serde_json::from_str::<Vec<HistoryEntry>>(&raw).unwrap_or_default();
    entries.truncate(MAX_HISTORY_ENTRIES);
    entries
}

pub fn save_history_to(dir: &Path, history: &[HistoryEntry]) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|err| format!("Failed to create history directory: {err}"))?;
    let bounded: Vec<HistoryEntry> = history.iter().take(MAX_HISTORY_ENTRIES).cloned().collect();
    let serialized = serde_json::to_string_pretty(&bounded)
        .map_err(|err| format!("Failed to serialise history: {err}"))?;
    fs::write(dir.join(HISTORY_FILE_NAME), serialized)
        .map_err(|err| format!("Failed to persist history: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_and_reloads_desktop_config() {
        let dir = std::env::temp_dir().join(format!("charon-cfg-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let expected = DesktopConfig {
            theme: Theme::Dark,
            watcher_enabled: false,
            ..DesktopConfig::default()
        };

        save_config_to(&dir, &expected).expect("save config");
        let loaded = load_config_from(&dir);

        assert_eq!(loaded.theme, Theme::Dark);
        assert!(!loaded.watcher_enabled);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn caps_persisted_history_at_twenty_entries() {
        let dir = std::env::temp_dir().join(format!("charon-hist-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let entries: Vec<HistoryEntry> = (0..25)
            .map(|index| HistoryEntry {
                name: format!("sample-{index}.pdf"),
                decision: VerdictDecision::Allowed,
                score: Some(index as i64),
                time: index as u64,
            })
            .collect();

        save_history_to(&dir, &entries).expect("save history");
        let loaded = load_history_from(&dir);

        assert_eq!(loaded.len(), MAX_HISTORY_ENTRIES);
        assert_eq!(loaded[0].name, "sample-0.pdf");
        let _ = fs::remove_dir_all(&dir);
    }
}
