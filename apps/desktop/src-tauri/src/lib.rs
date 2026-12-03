//! Tauri application setup, shared state and IPC command registration for Charon Desktop.

pub mod config;
pub mod shell;

use crate::config::{
    app_data_dir, load_config_from, load_history_from, save_config_to, AnalysisSnapshot,
    DesktopConfig, DesktopStatePayload, HistoryEntry, Theme, MAIN_WINDOW_LABEL, STATE_EVENT_NAME,
};
use crate::shell::tray_shell::{
    attach_window_hooks, hide_main_window as hide_window, install_tray,
};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

pub struct DesktopRuntime {
    pub data_dir: PathBuf,
    pub config: Mutex<DesktopConfig>,
    pub jobs: Mutex<Vec<AnalysisSnapshot>>,
    pub history: Mutex<Vec<HistoryEntry>>,
}

impl DesktopRuntime {
    pub fn load(data_dir: PathBuf) -> Self {
        let config = load_config_from(&data_dir);
        let history = load_history_from(&data_dir);
        Self {
            data_dir,
            config: Mutex::new(config),
            jobs: Mutex::new(Vec::new()),
            history: Mutex::new(history),
        }
    }

    pub fn snapshot_payload(&self) -> DesktopStatePayload {
        let jobs = self
            .jobs
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let history = self
            .history
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let watcher_enabled = self
            .config
            .lock()
            .map(|guard| guard.watcher_enabled)
            .unwrap_or(true);

        DesktopStatePayload {
            jobs,
            history,
            watcher_enabled,
        }
    }

    pub fn emit_state(&self, app: &AppHandle) {
        let _ = app.emit(STATE_EVENT_NAME, self.snapshot_payload());
    }
}

#[tauri::command]
fn get_desktop_config(runtime: State<'_, DesktopRuntime>) -> Result<DesktopConfig, String> {
    runtime
        .config
        .lock()
        .map(|guard| guard.clone())
        .map_err(|_| "Failed to read desktop configuration".to_string())
}

#[tauri::command]
fn get_desktop_state(runtime: State<'_, DesktopRuntime>) -> DesktopStatePayload {
    runtime.snapshot_payload()
}

#[tauri::command]
fn set_theme(theme: Theme, runtime: State<'_, DesktopRuntime>) -> Result<(), String> {
    let updated = {
        let mut guard = runtime
            .config
            .lock()
            .map_err(|_| "Failed to lock desktop configuration".to_string())?;
        guard.theme = theme;
        guard.clone()
    };
    save_config_to(&runtime.data_dir, &updated)
}

#[tauri::command]
fn set_watcher_enabled(
    enabled: bool,
    app: AppHandle,
    runtime: State<'_, DesktopRuntime>,
) -> Result<(), String> {
    let updated = {
        let mut guard = runtime
            .config
            .lock()
            .map_err(|_| "Failed to lock desktop configuration".to_string())?;
        guard.watcher_enabled = enabled;
        guard.clone()
    };
    save_config_to(&runtime.data_dir, &updated)?;
    runtime.emit_state(&app);
    Ok(())
}

#[tauri::command]
fn hide_main_window(app: AppHandle) {
    hide_window(&app);
}

#[tauri::command]
fn analyse_file_path(path: String) -> Result<(), String> {
    Err(format!(
        "Analysis pipeline not yet connected for path: {path}"
    ))
}

#[tauri::command]
fn analyse_file_bytes(name: String, _bytes: Vec<u8>) -> Result<(), String> {
    Err(format!(
        "Analysis pipeline not yet connected for file: {name}"
    ))
}

#[tauri::command]
fn release_quarantined_file(quarantine_id: String) -> Result<(), String> {
    Err(format!(
        "Quarantine store not yet connected for item: {quarantine_id}"
    ))
}

#[tauri::command]
fn delete_quarantined_file(quarantine_id: String) -> Result<(), String> {
    Err(format!(
        "Quarantine store not yet connected for item: {quarantine_id}"
    ))
}

#[tauri::command]
fn open_released_file(path: String, app: AppHandle) -> Result<(), String> {
    let canonical = std::fs::canonicalize(&path)
        .map_err(|err| format!("Refusing to open invalid path: {err}"))?;
    app.opener()
        .open_path(canonical.to_string_lossy().as_ref(), None::<&str>)
        .map_err(|err| format!("Failed to open file: {err}"))
}

#[tauri::command]
fn reveal_released_file(path: String, app: AppHandle) -> Result<(), String> {
    let canonical = std::fs::canonicalize(&path)
        .map_err(|err| format!("Refusing to reveal invalid path: {err}"))?;
    app.opener()
        .reveal_item_in_dir(&canonical)
        .map_err(|err| format!("Failed to reveal file: {err}"))
}

#[tauri::command]
fn dismiss_job(
    job_id: String,
    app: AppHandle,
    runtime: State<'_, DesktopRuntime>,
) -> Result<(), String> {
    let mut guard = runtime
        .jobs
        .lock()
        .map_err(|_| "Failed to lock jobs list".to_string())?;
    guard.retain(|job| {
        job.job_id.as_deref() != Some(job_id.as_str())
            && job.quarantine_id.as_deref() != Some(job_id.as_str())
    });
    drop(guard);
    runtime.emit_state(&app);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let runtime = DesktopRuntime::load(app_data_dir());

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .manage(runtime)
        .setup(|app| {
            install_tray(app.handle())?;
            if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
                attach_window_hooks(&window, |_paths| {});
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_desktop_config,
            get_desktop_state,
            set_theme,
            set_watcher_enabled,
            hide_main_window,
            analyse_file_path,
            analyse_file_bytes,
            release_quarantined_file,
            delete_quarantined_file,
            open_released_file,
            reveal_released_file,
            dismiss_job,
        ])
        .run(tauri::generate_context!())
        .expect("Failed to launch Charon desktop application");
}
