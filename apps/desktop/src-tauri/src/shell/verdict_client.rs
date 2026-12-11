//! Async REST upload and WebSocket verdict client aligned with the 330s backend timeout.

use crate::config::{VerdictMessage, ANONYMOUS_TOKEN, VERDICT_TIMEOUT_SECS};
use futures_util::StreamExt;
use reqwest::multipart::{Form, Part};
use serde::Deserialize;
use std::time::Duration;
use tokio::time::timeout;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use url::Url;

const KEYRING_SERVICE: &str = "charon-desktop";
const KEYRING_ACCOUNT: &str = "jwt-token";
const WS_CLOSE_AUTH_FAILED: u16 = 4001;
const WS_CLOSE_TIMEOUT: u16 = 4008;
const HTTP_UPLOAD_TIMEOUT_SECS: u64 = 60;

#[derive(Debug, Clone)]
pub struct AnalysisSubmission {
    pub api_base_url: String,
    pub jwt_token: String,
    pub file_name: String,
    pub file_bytes: Vec<u8>,
    pub sender: String,
    pub subject: String,
    pub body_text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VerdictOutcome {
    Verdict {
        job_id: String,
        verdict: VerdictMessage,
    },
    TimedOut {
        job_id: String,
    },
}

#[derive(Debug, Deserialize)]
struct AnalyzeAccepted {
    job_id: String,
}

#[derive(Debug, Deserialize)]
struct ErrorDetail {
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ErrorBody {
    message: Option<String>,
    detail: Option<ErrorDetail>,
}

pub fn load_auth_token() -> String {
    if let Ok(env_token) = std::env::var("CHARON_JWT_TOKEN") {
        let trimmed = env_token.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }

    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT) {
        if let Ok(stored) = entry.get_password() {
            let trimmed = stored.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }

    ANONYMOUS_TOKEN.to_string()
}

pub fn build_websocket_url(
    api_base_url: &str,
    job_id: &str,
    jwt_token: &str,
) -> Result<String, String> {
    let trimmed = api_base_url.trim_end_matches('/');
    let mut parsed = Url::parse(&format!("{trimmed}/api/v1/ws/{job_id}"))
        .map_err(|err| format!("Invalid API base URL: {err}"))?;
    let ws_scheme = if parsed.scheme() == "https" {
        "wss"
    } else {
        "ws"
    };
    parsed
        .set_scheme(ws_scheme)
        .map_err(|_| "Failed to switch URL scheme to WebSocket".to_string())?;
    parsed.query_pairs_mut().append_pair("token", jwt_token);
    Ok(parsed.to_string())
}

fn extract_error_message(status: u16, body: &str) -> String {
    if let Ok(parsed) = serde_json::from_str::<ErrorBody>(body) {
        if let Some(msg) = parsed
            .message
            .or_else(|| parsed.detail.and_then(|d| d.message))
        {
            if !msg.trim().is_empty() {
                return msg;
            }
        }
    }
    format!("Analyze request failed ({status}).")
}

pub async fn submit_analysis(submission: AnalysisSubmission) -> Result<String, String> {
    let url = format!(
        "{}/api/v1/analyze",
        submission.api_base_url.trim_end_matches('/')
    );
    let file_part = Part::bytes(submission.file_bytes)
        .file_name(submission.file_name)
        .mime_str("application/pdf")
        .map_err(|err| format!("Invalid PDF MIME part: {err}"))?;

    let form = Form::new()
        .part("file", file_part)
        .text("sender", submission.sender)
        .text("subject", submission.subject)
        .text("body_text", submission.body_text);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(HTTP_UPLOAD_TIMEOUT_SECS))
        .build()
        .map_err(|err| format!("Failed to construct HTTP client: {err}"))?;

    let response = client
        .post(url)
        .bearer_auth(submission.jwt_token)
        .multipart(form)
        .send()
        .await
        .map_err(|err| format!("Failed to upload PDF for analysis: {err}"))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| format!("Failed to read analyze response: {err}"))?;

    if !status.is_success() {
        return Err(extract_error_message(status.as_u16(), &body));
    }

    let accepted: AnalyzeAccepted = serde_json::from_str(&body)
        .map_err(|err| format!("Invalid analyze response JSON: {err}"))?;
    Ok(accepted.job_id)
}

async fn read_verdict_stream(ws_url: &str, job_id: &str) -> Result<VerdictOutcome, String> {
    let (mut socket, _) = connect_async(ws_url)
        .await
        .map_err(|err| format!("WebSocket connection failed: {err}"))?;

    while let Some(frame) = socket.next().await {
        match frame {
            Ok(Message::Text(payload)) => {
                let verdict: VerdictMessage = serde_json::from_str(payload.as_ref())
                    .map_err(|err| format!("Received invalid verdict JSON: {err}"))?;
                return Ok(VerdictOutcome::Verdict {
                    job_id: job_id.to_string(),
                    verdict,
                });
            }
            Ok(Message::Close(Some(close))) => {
                let code: u16 = close.code.into();
                if code == WS_CLOSE_TIMEOUT {
                    return Ok(VerdictOutcome::TimedOut {
                        job_id: job_id.to_string(),
                    });
                }
                if code == WS_CLOSE_AUTH_FAILED {
                    return Err("WebSocket authentication failed. Check JWT token.".to_string());
                }
                return Err(format!(
                    "Verdict channel closed before the verdict arrived (code {code})."
                ));
            }
            Ok(Message::Close(None)) => {
                return Err("Verdict channel closed before the verdict arrived.".to_string());
            }
            Ok(_) => {}
            Err(err) => return Err(format!("WebSocket stream error: {err}")),
        }
    }

    Err("Verdict channel ended without delivering a verdict.".to_string())
}

pub async fn run_remote_analysis(
    submission: AnalysisSubmission,
    deadline: Duration,
) -> Result<VerdictOutcome, String> {
    let api_base_url = submission.api_base_url.clone();
    let token = submission.jwt_token.clone();
    let job_id = submit_analysis(submission).await?;
    let ws_url = build_websocket_url(&api_base_url, &job_id, &token)?;

    match timeout(deadline, read_verdict_stream(&ws_url, &job_id)).await {
        Ok(result) => result,
        Err(_) => Ok(VerdictOutcome::TimedOut { job_id }),
    }
}

pub fn default_verdict_deadline() -> Duration {
    Duration::from_secs(VERDICT_TIMEOUT_SECS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::VerdictDecision;
    use futures_util::SinkExt;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_async;
    use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
    use tokio_tungstenite::tungstenite::protocol::CloseFrame;

    #[test]
    fn builds_ws_and_wss_urls_with_token_query() {
        assert_eq!(
            build_websocket_url("http://localhost:8000/", "job-1", "tok").unwrap(),
            "ws://localhost:8000/api/v1/ws/job-1?token=tok"
        );
        assert_eq!(
            build_websocket_url("https://charon.example.com", "job-2", "abc").unwrap(),
            "wss://charon.example.com/api/v1/ws/job-2?token=abc"
        );
    }

    async fn spawn_mock_backend(mode: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        tokio::spawn(async move {
            for _ in 0..6 {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut peek_buf = [0u8; 512];
                    let n = stream.peek(&mut peek_buf).await.unwrap_or(0);
                    let head = String::from_utf8_lossy(&peek_buf[..n]).to_string();

                    if head.starts_with("POST /api/v1/analyze") {
                        let mut sink = vec![0u8; 8192];
                        let _ = stream.read(&mut sink).await;
                        let body = r#"{"job_id":"11111111-1111-1111-1111-111111111111"}"#;
                        let resp = format!(
                            "HTTP/1.1 202 Accepted\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                    } else if head.starts_with("GET /api/v1/ws/") {
                        if let Ok(mut ws) = accept_async(stream).await {
                            match mode {
                                "allowed" => {
                                    let verdict = VerdictMessage {
                                        job_id: "11111111-1111-1111-1111-111111111111".to_string(),
                                        final_decision: VerdictDecision::Allowed,
                                        user_explanation: Some("Clean invoice".to_string()),
                                        technical_summary: None,
                                        timestamp: "2026-12-03T12:00:00Z".to_string(),
                                    };
                                    let text = serde_json::to_string(&verdict).unwrap();
                                    let _ = ws.send(Message::Text(text.into())).await;
                                }
                                "timeout" => {
                                    let frame = CloseFrame {
                                        code: CloseCode::from(WS_CLOSE_TIMEOUT),
                                        reason: "Verdict timeout".into(),
                                    };
                                    let _ = ws.send(Message::Close(Some(frame))).await;
                                }
                                _ => {
                                    let frame = CloseFrame {
                                        code: CloseCode::from(WS_CLOSE_AUTH_FAILED),
                                        reason: "Invalid token".into(),
                                    };
                                    let _ = ws.send(Message::Close(Some(frame))).await;
                                }
                            }
                        }
                    }
                });
            }
        });

        format!("http://{addr}")
    }

    fn sample_submission(api_base_url: String, name: &str) -> AnalysisSubmission {
        AnalysisSubmission {
            api_base_url,
            jwt_token: "anonymous".to_string(),
            file_name: name.to_string(),
            file_bytes: b"%PDF-1.7 sample".to_vec(),
            sender: "desktop-agent@charon.local".to_string(),
            subject: format!("Download: {name}"),
            body_text: "Intercepted local PDF download.".to_string(),
        }
    }

    #[tokio::test]
    async fn streams_verdicts_concurrently_for_three_pdfs() {
        let base_url = spawn_mock_backend("allowed").await;
        let tasks = ["a.pdf", "b.pdf", "c.pdf"].into_iter().map(|name| {
            let sub = sample_submission(base_url.clone(), name);
            tokio::spawn(run_remote_analysis(sub, Duration::from_secs(5)))
        });

        for task in tasks {
            let outcome = task.await.unwrap().unwrap();
            match outcome {
                VerdictOutcome::Verdict { verdict, .. } => {
                    assert_eq!(verdict.final_decision, VerdictDecision::Allowed);
                }
                VerdictOutcome::TimedOut { .. } => panic!("unexpected timeout"),
            }
        }
    }

    #[tokio::test]
    async fn handles_backend_4008_timeout_and_4001_auth_failure() {
        let timeout_url = spawn_mock_backend("timeout").await;
        let timeout_outcome = run_remote_analysis(
            sample_submission(timeout_url, "slow.pdf"),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        assert!(matches!(timeout_outcome, VerdictOutcome::TimedOut { .. }));

        let auth_url = spawn_mock_backend("auth").await;
        let auth_err = run_remote_analysis(
            sample_submission(auth_url, "unauth.pdf"),
            Duration::from_secs(5),
        )
        .await
        .unwrap_err();
        assert!(auth_err.contains("authentication failed"));
    }

    #[tokio::test]
    async fn surfaces_http_400_error_detail_and_client_deadline_timeout() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut sink = vec![0u8; 4096];
                let _ = stream.read(&mut sink).await;
                let body =
                    r#"{"detail":{"error":"FILE_TOO_LARGE","message":"File exceeds 35 MB"}}"#;
                let resp = format!(
                    "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });

        let err = submit_analysis(sample_submission(format!("http://{addr}"), "big.pdf"))
            .await
            .unwrap_err();
        assert_eq!(err, "File exceeds 35 MB");

        let slow_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let slow_addr = slow_listener.local_addr().unwrap();
        tokio::spawn(async move {
            for _ in 0..2 {
                let Ok((mut stream, _)) = slow_listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut peek_buf = [0u8; 256];
                    let n = stream.peek(&mut peek_buf).await.unwrap_or(0);
                    let head = String::from_utf8_lossy(&peek_buf[..n]).to_string();
                    if head.starts_with("POST") {
                        let mut sink = vec![0u8; 4096];
                        let _ = stream.read(&mut sink).await;
                        let body = r#"{"job_id":"22222222-2222-2222-2222-222222222222"}"#;
                        let resp = format!(
                            "HTTP/1.1 202 Accepted\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                    } else if let Ok(_ws) = accept_async(stream).await {
                        tokio::time::sleep(Duration::from_secs(5)).await;
                    }
                });
            }
        });

        let outcome = run_remote_analysis(
            sample_submission(format!("http://{slow_addr}"), "hang.pdf"),
            Duration::from_millis(80),
        )
        .await
        .unwrap();
        assert!(matches!(outcome, VerdictOutcome::TimedOut { .. }));
    }

    #[test]
    fn rejects_invalid_base_url_and_extracts_fallback_error_messages() {
        assert!(build_websocket_url("not a url", "job-1", "tok").is_err());
        assert_eq!(
            extract_error_message(500, r#"{"message":"Storage unavailable"}"#),
            "Storage unavailable"
        );
        assert_eq!(
            extract_error_message(503, "non-json gateway error"),
            "Analyze request failed (503)."
        );
    }
}
