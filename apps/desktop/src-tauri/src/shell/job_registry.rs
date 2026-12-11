//! Concurrent job orchestration connecting quarantine records, verdict cache, backend and tray UI.

use crate::config::{
    save_history_to, AnalysisSnapshot, HistoryEntry, QuarantineStatus, SessionFile, SessionPhase,
    VerdictDecision, VerdictMessage, DEFAULT_DESKTOP_SENDER, MAX_HISTORY_ENTRIES,
};
use crate::core::quarantine_rules::{action_for_verdict, VerdictAction};
use crate::shell::quarantine_store::{
    now_epoch_ms, purge_record, release_record, write_record_sidecar, QuarantineRecord,
};
use crate::shell::tray_shell::{
    send_notification, set_tray_state, show_main_window, TrayVisualState,
};
use crate::shell::verdict_client::{
    default_verdict_deadline, load_auth_token, run_remote_analysis, AnalysisSubmission,
    VerdictOutcome,
};
use crate::DesktopRuntime;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn derive_tray_state(jobs: &[AnalysisSnapshot]) -> TrayVisualState {
    if jobs.iter().any(|job| job.phase == SessionPhase::Analyzing) {
        return TrayVisualState::Analyzing;
    }
    if jobs.iter().any(|job| {
        job.verdict
            .as_ref()
            .map(|v| v.final_decision == VerdictDecision::Blocked)
            .unwrap_or(false)
    }) {
        return TrayVisualState::Blocked;
    }
    if jobs.iter().any(|job| {
        job.timed_out
            || job
                .verdict
                .as_ref()
                .map(|v| v.final_decision == VerdictDecision::Warning)
                .unwrap_or(false)
    }) {
        return TrayVisualState::Warning;
    }
    if jobs.iter().any(|job| {
        job.verdict
            .as_ref()
            .map(|v| v.final_decision == VerdictDecision::Allowed)
            .unwrap_or(false)
    }) {
        return TrayVisualState::Allowed;
    }
    TrayVisualState::Idle
}

pub fn sync_tray_visual_state(app: &AppHandle) {
    let runtime = app.state::<DesktopRuntime>();
    let jobs = runtime
        .jobs
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    set_tray_state(app, derive_tray_state(&jobs));
}

fn append_history_entry(runtime: &DesktopRuntime, entry: HistoryEntry) {
    if let Ok(mut history) = runtime.history.lock() {
        history.insert(0, entry);
        history.truncate(MAX_HISTORY_ENTRIES);
        let _ = save_history_to(&runtime.data_dir, &history);
    }
}

fn update_job_snapshot<F>(runtime: &DesktopRuntime, key: &str, mut update: F)
where
    F: FnMut(&mut AnalysisSnapshot),
{
    if let Ok(mut jobs) = runtime.jobs.lock() {
        if let Some(job) = jobs.iter_mut().find(|item| {
            item.quarantine_id.as_deref() == Some(key) || item.job_id.as_deref() == Some(key)
        }) {
            update(job);
        }
    }
}

fn build_submission(
    api_base_url: String,
    file_name: String,
    file_bytes: Vec<u8>,
    origin_detail: String,
) -> AnalysisSubmission {
    AnalysisSubmission {
        api_base_url,
        jwt_token: load_auth_token(),
        subject: format!("Download: {file_name}"),
        file_name,
        file_bytes,
        sender: DEFAULT_DESKTOP_SENDER.to_string(),
        body_text: origin_detail,
    }
}

fn apply_quarantined_verdict(
    app: &AppHandle,
    mut record: QuarantineRecord,
    job_id: String,
    verdict: Option<VerdictMessage>,
    timed_out: bool,
) {
    let runtime = app.state::<DesktopRuntime>();
    let decision = verdict
        .as_ref()
        .map(|v| v.final_decision.clone())
        .unwrap_or(VerdictDecision::Warning);
    let score = verdict
        .as_ref()
        .and_then(|v| v.technical_summary.as_ref())
        .and_then(|summary| summary.ml_layer_score);
    let action = action_for_verdict(&decision, timed_out);

    match action {
        VerdictAction::Release => {
            if let Some(ref clean_verdict) = verdict {
                if let Ok(mut cache) = runtime.verdict_cache.lock() {
                    cache.insert(
                        record.sha256.clone(),
                        clean_verdict.clone(),
                        now_epoch_secs(),
                    );
                }
            }
            match release_record(&record, &runtime.approved_releases) {
                Ok(released_path) => {
                    if let Ok(mut records) = runtime.quarantine_records.lock() {
                        records.remove(&record.id);
                    }
                    let released_str = released_path.to_string_lossy().into_owned();
                    update_job_snapshot(&runtime, &record.id, |job| {
                        job.phase = SessionPhase::Completed;
                        job.job_id = Some(job_id.clone());
                        job.verdict = verdict.clone();
                        job.timed_out = false;
                        job.quarantine_status = QuarantineStatus::Released;
                        job.released_path = Some(released_str.clone());
                    });
                    send_notification(
                        app,
                        "Charon — File cleared",
                        &format!("{} passed inspection and is ready.", record.original_name),
                    );
                }
                Err(err) => {
                    update_job_snapshot(&runtime, &record.id, |job| {
                        job.phase = SessionPhase::Failed;
                        job.error = Some(err.clone());
                    });
                }
            }
        }
        VerdictAction::Purge => {
            let _ = purge_record(&record);
            if let Ok(mut records) = runtime.quarantine_records.lock() {
                records.remove(&record.id);
            }
            update_job_snapshot(&runtime, &record.id, |job| {
                job.phase = SessionPhase::Completed;
                job.job_id = Some(job_id.clone());
                job.verdict = verdict.clone();
                job.timed_out = false;
                job.quarantine_status = QuarantineStatus::Deleted;
            });
            send_notification(
                app,
                "Charon — Threat blocked",
                &format!(
                    "{} was malicious and has been deleted.",
                    record.original_name
                ),
            );
            show_main_window(app);
        }
        VerdictAction::HoldForUser => {
            record.verdict = verdict.clone();
            let _ = write_record_sidecar(&record);
            if let Ok(mut records) = runtime.quarantine_records.lock() {
                records.insert(record.id.clone(), record.clone());
            }
            update_job_snapshot(&runtime, &record.id, |job| {
                job.phase = SessionPhase::Completed;
                job.job_id = Some(job_id.clone());
                job.verdict = verdict.clone();
                job.timed_out = timed_out;
                job.quarantine_status = QuarantineStatus::Quarantined;
            });
            send_notification(
                app,
                "Charon — Review required",
                &format!(
                    "{} is held in quarantine pending your decision.",
                    record.original_name
                ),
            );
            show_main_window(app);
        }
    }

    append_history_entry(
        &runtime,
        HistoryEntry {
            name: record.original_name,
            decision,
            score,
            time: now_epoch_ms(),
        },
    );
    runtime.emit_state(app);
    sync_tray_visual_state(app);
}

pub fn spawn_quarantined_analysis(app: AppHandle, record: QuarantineRecord) {
    tauri::async_runtime::spawn(async move {
        let runtime = app.state::<DesktopRuntime>();
        let cached = runtime
            .verdict_cache
            .lock()
            .ok()
            .and_then(|mut cache| cache.get(&record.sha256, now_epoch_secs()));

        if let Some(verdict) = cached {
            let job_id = verdict.job_id.clone();
            apply_quarantined_verdict(&app, record, job_id, Some(verdict), false);
            return;
        }

        let api_base_url = runtime
            .config
            .lock()
            .map(|cfg| cfg.api_base_url.clone())
            .unwrap_or_default();

        let bytes = match fs::read(&record.quarantine_path) {
            Ok(data) => data,
            Err(err) => {
                update_job_snapshot(&runtime, &record.id, |job| {
                    job.phase = SessionPhase::Failed;
                    job.error = Some(format!("Failed to read quarantined file: {err}"));
                });
                runtime.emit_state(&app);
                sync_tray_visual_state(&app);
                return;
            }
        };

        let origin = format!(
            "Intercepted local PDF download from {} (sha256: {})",
            record
                .original_path
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "unknown".to_string()),
            record.sha256
        );
        let submission =
            build_submission(api_base_url, record.original_name.clone(), bytes, origin);

        match run_remote_analysis(submission, default_verdict_deadline()).await {
            Ok(VerdictOutcome::Verdict { job_id, verdict }) => {
                apply_quarantined_verdict(&app, record, job_id, Some(verdict), false);
            }
            Ok(VerdictOutcome::TimedOut { job_id }) => {
                apply_quarantined_verdict(&app, record, job_id, None, true);
            }
            Err(err) => {
                update_job_snapshot(&runtime, &record.id, |job| {
                    job.phase = SessionPhase::Failed;
                    job.error = Some(err.clone());
                });
                runtime.emit_state(&app);
                sync_tray_visual_state(&app);
            }
        }
    });
}

pub fn spawn_manual_bytes_analysis(app: AppHandle, name: String, bytes: Vec<u8>) {
    let runtime = app.state::<DesktopRuntime>();
    let temp_id = uuid::Uuid::new_v4().to_string();
    let snapshot = AnalysisSnapshot {
        phase: SessionPhase::Analyzing,
        file: Some(SessionFile {
            name: name.clone(),
            size: bytes.len() as u64,
        }),
        started_at: Some(now_epoch_ms()),
        verdict: None,
        job_id: Some(temp_id.clone()),
        timed_out: false,
        error: None,
        quarantine_id: None,
        quarantine_status: QuarantineStatus::None,
        released_path: None,
    };
    if let Ok(mut jobs) = runtime.jobs.lock() {
        jobs.insert(0, snapshot);
    }
    runtime.emit_state(&app);
    sync_tray_visual_state(&app);

    let api_base_url = runtime
        .config
        .lock()
        .map(|cfg| cfg.api_base_url.clone())
        .unwrap_or_default();

    tauri::async_runtime::spawn(async move {
        let runtime = app.state::<DesktopRuntime>();
        let submission = build_submission(
            api_base_url,
            name.clone(),
            bytes,
            "Manual file upload from Charon desktop window.".to_string(),
        );
        match run_remote_analysis(submission, default_verdict_deadline()).await {
            Ok(VerdictOutcome::Verdict { job_id, verdict }) => {
                let decision = verdict.final_decision.clone();
                let score = verdict
                    .technical_summary
                    .as_ref()
                    .and_then(|summary| summary.ml_layer_score);
                update_job_snapshot(&runtime, &temp_id, |job| {
                    job.phase = SessionPhase::Completed;
                    job.job_id = Some(job_id.clone());
                    job.verdict = Some(verdict.clone());
                    job.timed_out = false;
                });
                append_history_entry(
                    &runtime,
                    HistoryEntry {
                        name,
                        decision,
                        score,
                        time: now_epoch_ms(),
                    },
                );
            }
            Ok(VerdictOutcome::TimedOut { job_id }) => {
                update_job_snapshot(&runtime, &temp_id, |job| {
                    job.phase = SessionPhase::Completed;
                    job.job_id = Some(job_id.clone());
                    job.timed_out = true;
                });
                append_history_entry(
                    &runtime,
                    HistoryEntry {
                        name,
                        decision: VerdictDecision::Warning,
                        score: None,
                        time: now_epoch_ms(),
                    },
                );
            }
            Err(err) => {
                update_job_snapshot(&runtime, &temp_id, |job| {
                    job.phase = SessionPhase::Failed;
                    job.error = Some(err.clone());
                });
            }
        }
        runtime.emit_state(&app);
        sync_tray_visual_state(&app);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot_with(
        phase: SessionPhase,
        decision: Option<VerdictDecision>,
        timed_out: bool,
    ) -> AnalysisSnapshot {
        AnalysisSnapshot {
            phase,
            file: Some(SessionFile {
                name: "sample.pdf".to_string(),
                size: 1024,
            }),
            started_at: Some(100),
            verdict: decision.map(|final_decision| VerdictMessage {
                job_id: "job-1".to_string(),
                final_decision,
                user_explanation: None,
                technical_summary: None,
                timestamp: "2026-12-07T10:00:00Z".to_string(),
            }),
            job_id: Some("job-1".to_string()),
            timed_out,
            error: None,
            quarantine_id: None,
            quarantine_status: QuarantineStatus::None,
            released_path: None,
        }
    }

    #[test]
    fn derives_tray_state_by_highest_severity_precedence() {
        assert_eq!(derive_tray_state(&[]), TrayVisualState::Idle);
        assert_eq!(
            derive_tray_state(&[snapshot_with(
                SessionPhase::Completed,
                Some(VerdictDecision::Allowed),
                false
            )]),
            TrayVisualState::Allowed
        );
        assert_eq!(
            derive_tray_state(&[
                snapshot_with(
                    SessionPhase::Completed,
                    Some(VerdictDecision::Allowed),
                    false
                ),
                snapshot_with(SessionPhase::Completed, None, true),
            ]),
            TrayVisualState::Warning
        );
        assert_eq!(
            derive_tray_state(&[
                snapshot_with(
                    SessionPhase::Completed,
                    Some(VerdictDecision::Warning),
                    false
                ),
                snapshot_with(
                    SessionPhase::Completed,
                    Some(VerdictDecision::Blocked),
                    false
                ),
            ]),
            TrayVisualState::Blocked
        );
        assert_eq!(
            derive_tray_state(&[
                snapshot_with(
                    SessionPhase::Completed,
                    Some(VerdictDecision::Blocked),
                    false
                ),
                snapshot_with(SessionPhase::Analyzing, None, false),
            ]),
            TrayVisualState::Analyzing
        );
    }
}
