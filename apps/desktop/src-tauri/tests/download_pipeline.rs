//! End-to-end Rust integration tests exercising real OS file watching, quarantine, cache and WS verdict flow.

use charon_desktop_lib::config::{VerdictDecision, VerdictMessage, MAX_UPLOAD_BYTES};
use charon_desktop_lib::core::quarantine_rules::{
    action_for_verdict, quarantine_dir_for, VerdictAction,
};
use charon_desktop_lib::core::verdict_cache::VerdictCache;
use charon_desktop_lib::shell::download_watcher::{start_watcher_on_dirs, WatchOutcome};
use charon_desktop_lib::shell::quarantine_store::{
    purge_record, quarantine_file, recover_quarantine_dir, release_record, write_record_sidecar,
    ApprovedReleases,
};
use charon_desktop_lib::shell::verdict_client::{
    run_remote_analysis, AnalysisSubmission, VerdictOutcome,
};
use futures_util::SinkExt;
use notify::RecursiveMode;
use std::fs::{self, OpenOptions};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

fn create_temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("charon-it-{label}-{}", Uuid::new_v4()));
    fs::create_dir_all(&dir).expect("create temp integration dir");
    fs::canonicalize(&dir).unwrap_or(dir)
}

async fn spawn_verdict_server(
    decision: VerdictDecision,
    explanation: Option<&'static str>,
) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let upload_count = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&upload_count);

    tokio::spawn(async move {
        for _ in 0..8 {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let decision = decision.clone();
            let counter = Arc::clone(&counter);
            tokio::spawn(async move {
                let mut peek_buf = [0u8; 512];
                let n = stream.peek(&mut peek_buf).await.unwrap_or(0);
                let head = String::from_utf8_lossy(&peek_buf[..n]).to_string();

                if head.starts_with("POST /api/v1/analyze") {
                    counter.fetch_add(1, Ordering::SeqCst);
                    let mut sink = vec![0u8; 16384];
                    let _ = stream.read(&mut sink).await;
                    let body = r#"{"job_id":"33333333-3333-3333-3333-333333333333"}"#;
                    let resp = format!(
                        "HTTP/1.1 202 Accepted\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                } else if head.starts_with("GET /api/v1/ws/") {
                    if let Ok(mut ws) = accept_async(stream).await {
                        let verdict = VerdictMessage {
                            job_id: "33333333-3333-3333-3333-333333333333".to_string(),
                            final_decision: decision,
                            user_explanation: explanation.map(str::to_string),
                            technical_summary: None,
                            timestamp: "2026-12-07T10:00:00Z".to_string(),
                        };
                        let payload = serde_json::to_string(&verdict).expect("json");
                        let _ = ws.send(Message::Text(payload.into())).await;
                    }
                }
            });
        }
    });

    (format!("http://{addr}"), upload_count)
}

#[tokio::test]
async fn benign_browser_download_rename_releases_cleanly_without_rescan_loop() {
    let dir = create_temp_dir("benign-loop");
    let enabled = Arc::new(AtomicBool::new(true));
    let approved = Arc::new(ApprovedReleases::new());
    let (tx, rx) = mpsc::channel();

    let _handle = start_watcher_on_dirs(
        vec![(dir.clone(), RecursiveMode::Recursive)],
        vec![dir.clone()],
        Arc::clone(&enabled),
        Arc::clone(&approved),
        move |outcome| {
            let _ = tx.send(outcome);
        },
    )
    .expect("start watcher");

    tokio::time::sleep(Duration::from_millis(200)).await;

    let temp_part = dir.join("invoice.pdf.crdownload");
    fs::write(&temp_part, b"%PDF-1.7 clean invoice").expect("write partial");
    assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());

    let final_pdf = dir.join("invoice.pdf");
    fs::rename(&temp_part, &final_pdf).expect("finalize browser download");

    let WatchOutcome::Ready(detected) = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("watcher detects finalised pdf")
    else {
        panic!("expected Ready outcome");
    };
    assert_eq!(detected.file_name().unwrap(), "invoice.pdf");

    let record = quarantine_file(&detected).expect("quarantine");
    assert!(!final_pdf.exists());
    assert!(record.quarantine_path.exists());

    let (base_url, uploads) = spawn_verdict_server(VerdictDecision::Allowed, None).await;
    let bytes = fs::read(&record.quarantine_path).expect("read quarantined");
    let outcome = run_remote_analysis(
        AnalysisSubmission {
            api_base_url: base_url,
            jwt_token: "anonymous".to_string(),
            file_name: record.original_name.clone(),
            file_bytes: bytes,
            sender: "desktop-agent@charon.local".to_string(),
            subject: "Download: invoice.pdf".to_string(),
            body_text: "Integration test".to_string(),
        },
        Duration::from_secs(5),
    )
    .await
    .expect("verdict");

    let VerdictOutcome::Verdict { verdict, .. } = outcome else {
        panic!("expected verdict");
    };
    assert_eq!(
        action_for_verdict(&verdict.final_decision, false),
        VerdictAction::Release
    );
    assert_eq!(uploads.load(Ordering::SeqCst), 1);

    let mut cache = VerdictCache::new();
    cache.insert(record.sha256.clone(), verdict, 1_000);
    assert!(cache.get(&record.sha256, 1_050).is_some());

    let released = release_record(&record, &approved).expect("release");
    assert_eq!(released, final_pdf);
    assert!(final_pdf.exists());

    assert!(rx.recv_timeout(Duration::from_millis(700)).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn malicious_pdf_is_purged_and_warning_pdf_survives_restart_until_override() {
    let dir = create_temp_dir("blocked-and-warning");
    let enabled = Arc::new(AtomicBool::new(true));
    let approved = Arc::new(ApprovedReleases::new());
    let (tx, rx) = mpsc::channel();

    let _handle = start_watcher_on_dirs(
        vec![(dir.clone(), RecursiveMode::Recursive)],
        vec![dir.clone()],
        Arc::clone(&enabled),
        Arc::clone(&approved),
        move |outcome| {
            let _ = tx.send(outcome);
        },
    )
    .expect("start watcher");

    tokio::time::sleep(Duration::from_millis(200)).await;

    let malware_path = dir.join("exploit.pdf");
    fs::write(&malware_path, b"%PDF-1.7 /JS /OpenAction").expect("write malware");
    let WatchOutcome::Ready(detected_malware) = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("detect malware")
    else {
        panic!("expected Ready");
    };
    let malware_record = quarantine_file(&detected_malware).expect("quarantine malware");
    let (block_url, _) = spawn_verdict_server(
        VerdictDecision::Blocked,
        Some("Malicious embedded JavaScript confirmed."),
    )
    .await;
    let VerdictOutcome::Verdict {
        verdict: block_verdict,
        ..
    } = run_remote_analysis(
        AnalysisSubmission {
            api_base_url: block_url,
            jwt_token: "anonymous".to_string(),
            file_name: malware_record.original_name.clone(),
            file_bytes: fs::read(&malware_record.quarantine_path).expect("read"),
            sender: "desktop-agent@charon.local".to_string(),
            subject: "Download: exploit.pdf".to_string(),
            body_text: "Integration test".to_string(),
        },
        Duration::from_secs(5),
    )
    .await
    .expect("blocked verdict")
    else {
        panic!("expected verdict");
    };
    assert_eq!(
        action_for_verdict(&block_verdict.final_decision, false),
        VerdictAction::Purge
    );
    purge_record(&malware_record).expect("purge malware");
    assert!(!malware_path.exists());
    assert!(!malware_record.quarantine_path.exists());

    let warning_path = dir.join("ambiguous.pdf");
    fs::write(&warning_path, b"%PDF-1.7 /URI http://unknown.test").expect("write warning");
    let WatchOutcome::Ready(detected_warning) = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("detect warning")
    else {
        panic!("expected Ready");
    };
    let mut warning_record = quarantine_file(&detected_warning).expect("quarantine warning");
    let (warn_url, _) = spawn_verdict_server(
        VerdictDecision::Warning,
        Some("Unverified external URI inside PDF."),
    )
    .await;
    let VerdictOutcome::Verdict {
        verdict: warn_verdict,
        ..
    } = run_remote_analysis(
        AnalysisSubmission {
            api_base_url: warn_url,
            jwt_token: "anonymous".to_string(),
            file_name: warning_record.original_name.clone(),
            file_bytes: fs::read(&warning_record.quarantine_path).expect("read"),
            sender: "desktop-agent@charon.local".to_string(),
            subject: "Download: ambiguous.pdf".to_string(),
            body_text: "Integration test".to_string(),
        },
        Duration::from_secs(5),
    )
    .await
    .expect("warning verdict")
    else {
        panic!("expected verdict");
    };
    assert_eq!(
        action_for_verdict(&warn_verdict.final_decision, false),
        VerdictAction::HoldForUser
    );
    warning_record.verdict = Some(warn_verdict);
    write_record_sidecar(&warning_record).expect("persist sidecar");

    let recovered = recover_quarantine_dir(&quarantine_dir_for(&warning_path));
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].id, warning_record.id);
    assert_eq!(
        recovered[0].verdict.as_ref().unwrap().final_decision,
        VerdictDecision::Warning
    );

    let released = release_record(&recovered[0], &approved).expect("user allow anyway");
    assert_eq!(released, warning_path);
    assert!(warning_path.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn watcher_respects_pause_ignores_non_pdfs_catches_disguised_magic_and_rejects_oversized() {
    let dir = create_temp_dir("filters");
    let enabled = Arc::new(AtomicBool::new(false));
    let approved = Arc::new(ApprovedReleases::new());
    let (tx, rx) = mpsc::channel();

    let _handle = start_watcher_on_dirs(
        vec![(dir.clone(), RecursiveMode::Recursive)],
        vec![dir.clone()],
        Arc::clone(&enabled),
        Arc::clone(&approved),
        move |outcome| {
            let _ = tx.send(outcome);
        },
    )
    .expect("start watcher");

    std::thread::sleep(Duration::from_millis(200));

    fs::write(dir.join("ignored_while_paused.pdf"), b"%PDF-1.7 paused").expect("write");
    assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());

    enabled.store(true, Ordering::SeqCst);

    fs::write(dir.join("notes.txt"), b"plain text file").expect("write txt");
    assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());

    let disguised = dir.join("disguised.bin");
    fs::write(&disguised, b"%PDF-1.7 disguised payload").expect("write disguised");
    let WatchOutcome::Ready(detected) = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("detect disguised pdf")
    else {
        panic!("expected Ready for disguised pdf");
    };
    assert_eq!(detected.file_name().unwrap(), "disguised.bin");

    let oversized = dir.join("huge.pdf");
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&oversized)
        .expect("open sparse pdf");
    file.set_len(MAX_UPLOAD_BYTES + 1024)
        .expect("set sparse len");
    drop(file);

    let outcome = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("detect oversized pdf");
    assert!(matches!(outcome, WatchOutcome::TooLarge { .. }));

    let _ = fs::remove_dir_all(&dir);
}
