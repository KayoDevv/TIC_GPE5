//! Pure in-memory SHA-256 verdict cache bounded by the 120-minute RGPD TTL.

use crate::config::{VerdictDecision, VerdictMessage, VERDICT_CACHE_TTL_SECS};
use std::collections::HashMap;

#[derive(Debug, Clone)]
struct CachedVerdict {
    verdict: VerdictMessage,
    expires_at_secs: u64,
}

#[derive(Debug, Default)]
pub struct VerdictCache {
    entries: HashMap<String, CachedVerdict>,
    ttl_secs: u64,
}

impl VerdictCache {
    pub fn with_ttl(ttl_secs: u64) -> Self {
        Self {
            entries: HashMap::new(),
            ttl_secs,
        }
    }

    pub fn new() -> Self {
        Self::with_ttl(VERDICT_CACHE_TTL_SECS)
    }

    pub fn get(&mut self, sha256: &str, now_secs: u64) -> Option<VerdictMessage> {
        let expired = self
            .entries
            .get(sha256)
            .map(|entry| now_secs >= entry.expires_at_secs)
            .unwrap_or(false);

        if expired {
            self.entries.remove(sha256);
            return None;
        }

        self.entries.get(sha256).map(|entry| entry.verdict.clone())
    }

    pub fn insert(&mut self, sha256: String, verdict: VerdictMessage, now_secs: u64) {
        if verdict.final_decision != VerdictDecision::Allowed {
            return;
        }

        self.entries.insert(
            sha256,
            CachedVerdict {
                verdict,
                expires_at_secs: now_secs.saturating_add(self.ttl_secs),
            },
        );
    }

    pub fn purge_expired(&mut self, now_secs: u64) {
        self.entries
            .retain(|_, entry| now_secs < entry.expires_at_secs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict_with(decision: VerdictDecision) -> VerdictMessage {
        VerdictMessage {
            job_id: "job-1".to_string(),
            final_decision: decision,
            user_explanation: None,
            technical_summary: None,
            timestamp: "2026-12-03T12:00:00Z".to_string(),
        }
    }

    #[test]
    fn caches_allowed_verdict_until_ttl_expires() {
        let mut cache = VerdictCache::with_ttl(7_200);
        cache.insert(
            "abc".to_string(),
            verdict_with(VerdictDecision::Allowed),
            100,
        );

        assert!(cache.get("abc", 7_299).is_some());
        assert!(cache.get("abc", 7_300).is_none());
    }

    #[test]
    fn never_caches_warning_or_blocked_verdicts() {
        let mut cache = VerdictCache::new();
        cache.insert(
            "warn".to_string(),
            verdict_with(VerdictDecision::Warning),
            100,
        );
        cache.insert(
            "blk".to_string(),
            verdict_with(VerdictDecision::Blocked),
            100,
        );

        assert!(cache.get("warn", 101).is_none());
        assert!(cache.get("blk", 101).is_none());
    }

    #[test]
    fn purges_expired_entries_while_preserving_fresh_entries() {
        let mut cache = VerdictCache::with_ttl(100);
        cache.insert(
            "old".to_string(),
            verdict_with(VerdictDecision::Allowed),
            10,
        );
        cache.insert(
            "fresh".to_string(),
            verdict_with(VerdictDecision::Allowed),
            80,
        );

        cache.purge_expired(120);

        assert!(cache.get("old", 120).is_none());
        assert!(cache.get("fresh", 120).is_some());
    }
}
