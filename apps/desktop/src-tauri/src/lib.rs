//! Tauri application setup, shared state and IPC command registration for Charon Desktop.

pub mod config;
pub mod core;
pub mod shell;

use crate::config::{
    app_data_dir, load_config_from, load_history_from, save_config_to, AnalysisSnapshot,
    DesktopConfig, DesktopStatePayload, HistoryEntry, QuarantineStatus, SessionFile, SessionPhase,
    Theme, MAIN_WINDOW_LABEL, STATE_EVENT_NAME,
};
use crate::core::pdf_filter::QUARANTINE_DIR_NAME;
use crate::core::verdict_cache::VerdictCache;
use crate::shell::download_watcher::{start_download_watcher, DownloadWatcherHandle, WatchOutcome};
use crate::shell::job_registry::{
    spawn_manual_bytes_analysis, spawn_quarantined_analysis, sync_tray_visual_state,
};
use crate::shell::quarantine_store::{
    now_epoch_ms, purge_record, quarantine_file, recover_quarantine_dir, release_record,
    ApprovedReleases, QuarantineRecord,
};
use crate::shell::tray_shell::{
    attach_window_hooks, hide_main_window as hide_window, install_tray,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

pub struct DesktopRuntime {
    pub data_dir: PathBuf,
    pub config: Mutex<DesktopConfig>,
    pub watcher_enabled: Arc<AtomicBool>,
    pub approved_releases: Arc<ApprovedReleases>,
    pub verdict_cache: Mutex<VerdictCache>,
    pub quarantine_records: Mutex<HashMap<String, QuarantineRecord>>,
    pub jobs: Mutex<Vec<AnalysisSnapshot>>,
    pub history: Mutex<Vec<HistoryEntry>>,
    pub watcher_handle: Mutex<Option<DownloadWatcherHandle>>,
}

impl DesktopRuntime {
    pub fn load(data_dir: PathBuf) -> Self {
        let config = load_config_from(&data_dir);
        let history = load_history_from(&data_dir);
        let watcher_enabled = Arc::new(AtomicBool::new(config.watcher_enabled));
        let mut recovered_map = HashMap::new();
        let mut recovered_jobs = Vec::new();

        for folder in &config.watched_folders {
            let quarantine_dir = PathBuf::from(folder).join(QUARANTINE_DIR_NAME);
            for record in recover_quarantine_dir(&quarantine_dir) {
                recovered_jobs.push(snapshot_from_record(&record));
                recovered_map.insert(record.id.clone(), record);
            }
        }

        Self {
            data_dir,
            config: Mutex::new(config),
            watcher_enabled,
            approved_releases: Arc::new(ApprovedReleases::new()),
            verdict_cache: Mutex::new(VerdictCache::new()),
            quarantine_records: Mutex::new(recovered_map),
            jobs: Mutex::new(recovered_jobs),
            history: Mutex::new(history),
            watcher_handle: Mutex::new(None),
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

        DesktopStatePayload {
            jobs,
            history,
            watcher_enabled: self.watcher_enabled.load(Ordering::Relaxed),
        }
    }

    pub fn emit_state(&self, app: &AppHandle) {
        let _ = app.emit(STATE_EVENT_NAME, self.snapshot_payload());
    }

    pub fn register_and_analyse(&self, record: QuarantineRecord, app: &AppHandle) {
        let snapshot = snapshot_from_record(&record);
        if let Ok(mut records) = self.quarantine_records.lock() {
            records.insert(record.id.clone(), record.clone());
        }
        if let Ok(mut jobs) = self.jobs.lock() {
            jobs.insert(0, snapshot);
        }
        self.emit_state(app);
        sync_tray_visual_state(app);
        spawn_quarantined_analysis(app.clone(), record);
    }

    pub fn record_failure(&self, name: String, size: u64, error: String, app: &AppHandle) {
        let snapshot = AnalysisSnapshot {
            phase: SessionPhase::Failed,
            file: Some(SessionFile { name, size }),
            started_at: Some(now_epoch_ms()),
            verdict: None,
            job_id: Some(uuid::Uuid::new_v4().to_string()),
            timed_out: false,
            error: Some(error),
            quarantine_id: None,
            quarantine_status: QuarantineStatus::None,
            released_path: None,
        };
        if let Ok(mut jobs) = self.jobs.lock() {
            jobs.insert(0, snapshot);
        }
        self.emit_state(app);
        sync_tray_visual_state(app);
    }
}

fn snapshot_from_record(record: &QuarantineRecord) -> AnalysisSnapshot {
    let phase = if record.verdict.is_some() {
        SessionPhase::Completed
    } else {
        SessionPhase::Analyzing
    };
    AnalysisSnapshot {
        phase,
        file: Some(SessionFile {
            name: record.original_name.clone(),
            size: record.size,
        }),
        started_at: Some(record.created_at_ms),
        verdict: record.verdict.clone(),
        job_id: record.verdict.as_ref().map(|v| v.job_id.clone()),
        timed_out: false,
        error: None,
        quarantine_id: Some(record.id.clone()),
        quarantine_status: QuarantineStatus::Quarantined,
        released_path: None,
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
    runtime.watcher_enabled.store(enabled, Ordering::Relaxed);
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
fn analyse_file_path(
    path: String,
    app: AppHandle,
    runtime: State<'_, DesktopRuntime>,
) -> Result<(), String> {
    let record = quarantine_file(&PathBuf::from(path))?;
    runtime.register_and_analyse(record, &app);
    Ok(())
}

#[tauri::command]
fn analyse_file_bytes(name: String, bytes: Vec<u8>, app: AppHandle) -> Result<(), String> {
    spawn_manual_bytes_analysis(app, name, bytes);
    Ok(())
}

#[tauri::command]
fn release_quarantined_file(
    quarantine_id: String,
    app: AppHandle,
    runtime: State<'_, DesktopRuntime>,
) -> Result<(), String> {
    let record = runtime
        .quarantine_records
        .lock()
        .map_err(|_| "Failed to lock quarantine records".to_string())?
        .remove(&quarantine_id)
        .ok_or_else(|| format!("Unknown quarantined item: {quarantine_id}"))?;

    let released = release_record(&record, &runtime.approved_releases)?;
    if let Ok(mut jobs) = runtime.jobs.lock() {
        if let Some(job) = jobs
            .iter_mut()
            .find(|item| item.quarantine_id.as_deref() == Some(quarantine_id.as_str()))
        {
            job.quarantine_status = QuarantineStatus::Released;
            job.released_path = Some(released.to_string_lossy().into_owned());
        }
    }
    runtime.emit_state(&app);
    sync_tray_visual_state(&app);
    Ok(())
}

#[tauri::command]
fn delete_quarantined_file(
    quarantine_id: String,
    app: AppHandle,
    runtime: State<'_, DesktopRuntime>,
) -> Result<(), String> {
    let record = runtime
        .quarantine_records
        .lock()
        .map_err(|_| "Failed to lock quarantine records".to_string())?
        .remove(&quarantine_id)
        .ok_or_else(|| format!("Unknown quarantined item: {quarantine_id}"))?;

    purge_record(&record)?;
    if let Ok(mut jobs) = runtime.jobs.lock() {
        jobs.retain(|item| item.quarantine_id.as_deref() != Some(quarantine_id.as_str()));
    }
    runtime.emit_state(&app);
    sync_tray_visual_state(&app);
    Ok(())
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
    sync_tray_visual_state(&app);
    Ok(())
}

fn handle_watch_outcome(outcome: WatchOutcome, app: &AppHandle) {
    let runtime = app.state::<DesktopRuntime>();
    match outcome {
        WatchOutcome::Ready(path) => match quarantine_file(&path) {
            Ok(record) => runtime.register_and_analyse(record, app),
            Err(err) => {
                if !path.exists() {
                    return;
                }
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("unknown.pdf")
                    .to_string();
                runtime.record_failure(name, 0, err, app);
            }
        },
        WatchOutcome::TooLarge { path, size, limit } => {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("oversized.pdf")
                .to_string();
            let mb = limit / (1024 * 1024);
            runtime.record_failure(
                name,
                size,
                format!("File exceeds the {mb} MB analysis limit."),
                app,
            );
        }
    }
}

fn resume_incomplete_quarantined(app: &AppHandle) {
    let runtime = app.state::<DesktopRuntime>();
    let pending: Vec<QuarantineRecord> = runtime
        .quarantine_records
        .lock()
        .map(|records| {
            records
                .values()
                .filter(|record| record.verdict.is_none())
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    for record in pending {
        spawn_quarantined_analysis(app.clone(), record);
    }
    sync_tray_visual_state(app);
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
            resume_incomplete_quarantined(app.handle());
            let state = app.state::<DesktopRuntime>();
            let watched = state
                .config
                .lock()
                .map(|cfg| cfg.watched_folders.clone())
                .unwrap_or_default();
            let app_for_watcher = app.handle().clone();
            if let Ok(handle) = start_download_watcher(
                &watched,
                Arc::clone(&state.watcher_enabled),
                Arc::clone(&state.approved_releases),
                move |outcome| handle_watch_outcome(outcome, &app_for_watcher),
            ) {
                if let Ok(mut slot) = state.watcher_handle.lock() {
                    *slot = Some(handle);
                }
            }
            if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
                let app_for_drop = app.handle().clone();
                attach_window_hooks(&window, move |paths| {
                    for path in paths {
                        if let Ok(bytes) = std::fs::read(&path) {
                            let name = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("dropped.pdf")
                                .to_string();
                            spawn_manual_bytes_analysis(app_for_drop.clone(), name, bytes);
                        }
                    }
                });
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
