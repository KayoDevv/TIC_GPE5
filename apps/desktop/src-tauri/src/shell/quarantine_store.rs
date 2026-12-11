//! Imperative quarantine store: atomic same-volume moves, sidecars, recovery and release loop guard.

use crate::config::VerdictMessage;
use crate::core::quarantine_rules::{
    quarantine_dir_for, quarantine_file_path, quarantine_meta_path, resolve_non_colliding_path,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

const APPROVED_RELEASE_TTL_SECS: u64 = 30;
const HASH_BUFFER_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QuarantineRecord {
    pub id: String,
    pub original_path: PathBuf,
    pub original_name: String,
    pub quarantine_path: PathBuf,
    pub meta_path: PathBuf,
    pub size: u64,
    pub sha256: String,
    pub created_at_ms: u64,
    pub verdict: Option<VerdictMessage>,
}

#[derive(Debug, Default)]
pub struct ApprovedReleases {
    entries: Mutex<HashMap<(PathBuf, String), Instant>>,
}

impl ApprovedReleases {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, path: PathBuf, sha256: String) {
        let Ok(mut guard) = self.entries.lock() else {
            return;
        };
        let expires = Instant::now() + Duration::from_secs(APPROVED_RELEASE_TTL_SECS);
        guard.insert((path, sha256), expires);
    }

    pub fn consume_if_approved(&self, path: &Path, sha256: &str) -> bool {
        let Ok(mut guard) = self.entries.lock() else {
            return false;
        };
        let now = Instant::now();
        guard.retain(|_, expires| *expires > now);
        guard
            .remove(&(path.to_path_buf(), sha256.to_string()))
            .is_some()
    }
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub fn compute_file_sha256(path: &Path) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|err| format!("Failed to open file for hashing: {err}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; HASH_BUFFER_BYTES];

    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|err| format!("Failed to read file for hashing: {err}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }

    Ok(hex::encode(hasher.finalize()))
}

pub fn quarantine_file(source: &Path) -> Result<QuarantineRecord, String> {
    let metadata =
        fs::metadata(source).map_err(|err| format!("Failed to stat candidate file: {err}"))?;
    let sha256 = compute_file_sha256(source)?;
    let original_name = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "Candidate file has no valid UTF-8 filename".to_string())?
        .to_string();

    let id = Uuid::new_v4().to_string();
    let quarantine_dir = quarantine_dir_for(source);
    fs::create_dir_all(&quarantine_dir)
        .map_err(|err| format!("Failed to create quarantine directory: {err}"))?;

    let quarantine_path = quarantine_file_path(&quarantine_dir, &id);
    let meta_path = quarantine_meta_path(&quarantine_dir, &id);

    fs::rename(source, &quarantine_path)
        .map_err(|err| format!("Failed to atomically move file to quarantine: {err}"))?;

    let record = QuarantineRecord {
        id,
        original_path: source.to_path_buf(),
        original_name,
        quarantine_path,
        meta_path,
        size: metadata.len(),
        sha256,
        created_at_ms: now_epoch_ms(),
        verdict: None,
    };

    write_record_sidecar(&record)?;
    Ok(record)
}

pub fn write_record_sidecar(record: &QuarantineRecord) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(record)
        .map_err(|err| format!("Failed to serialise quarantine sidecar: {err}"))?;
    fs::write(&record.meta_path, raw)
        .map_err(|err| format!("Failed to write quarantine sidecar: {err}"))
}

pub fn release_record(
    record: &QuarantineRecord,
    approved: &ApprovedReleases,
) -> Result<PathBuf, String> {
    let destination = resolve_non_colliding_path(&record.original_path, |path| path.exists());
    approved.register(destination.clone(), record.sha256.clone());

    fs::rename(&record.quarantine_path, &destination)
        .map_err(|err| format!("Failed to release quarantined file: {err}"))?;
    let _ = fs::remove_file(&record.meta_path);

    Ok(destination)
}

pub fn purge_record(record: &QuarantineRecord) -> Result<(), String> {
    if record.quarantine_path.exists() {
        fs::remove_file(&record.quarantine_path)
            .map_err(|err| format!("Failed to delete quarantined file: {err}"))?;
    }
    if record.meta_path.exists() {
        fs::remove_file(&record.meta_path)
            .map_err(|err| format!("Failed to delete quarantine metadata: {err}"))?;
    }
    Ok(())
}

pub fn recover_quarantine_dir(quarantine_dir: &Path) -> Vec<QuarantineRecord> {
    let Ok(entries) = fs::read_dir(quarantine_dir) else {
        return Vec::new();
    };

    let mut records = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let is_meta = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(|name| name.ends_with(".meta.json"))
            .unwrap_or(false);
        if !is_meta {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(record) = serde_json::from_str::<QuarantineRecord>(&raw) {
                if record.quarantine_path.exists() {
                    records.push(record);
                }
            }
        }
    }
    records
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_workspace(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("charon-q-{label}-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("create temp workspace");
        dir
    }

    #[test]
    fn quarantines_recovers_and_releases_without_collision() {
        let dir = temp_workspace("release");
        let original = dir.join("invoice.pdf");
        fs::write(&original, b"%PDF-1.7 test content").expect("write pdf");

        let record = quarantine_file(&original).expect("quarantine");
        assert!(!original.exists());
        assert!(record.quarantine_path.exists());
        assert!(record.meta_path.exists());

        let recovered = recover_quarantine_dir(&quarantine_dir_for(&original));
        assert_eq!(recovered.len(), 1);
        assert_eq!(recovered[0].id, record.id);

        fs::write(&original, b"%PDF-1.7 newer file").expect("write colliding file");
        let approved = ApprovedReleases::new();
        let released = release_record(&record, &approved).expect("release");

        assert_eq!(released, dir.join("invoice (1).pdf"));
        assert!(released.exists());
        assert!(!record.quarantine_path.exists());
        assert!(approved.consume_if_approved(&released, &record.sha256));
        assert!(!approved.consume_if_approved(&released, &record.sha256));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn purges_malicious_quarantined_file_and_sidecar() {
        let dir = temp_workspace("purge");
        let original = dir.join("evil.pdf");
        fs::write(&original, b"%PDF-1.7 malicious").expect("write pdf");

        let record = quarantine_file(&original).expect("quarantine");
        purge_record(&record).expect("purge");

        assert!(!record.quarantine_path.exists());
        assert!(!record.meta_path.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
