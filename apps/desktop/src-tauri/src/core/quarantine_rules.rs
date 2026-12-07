//! Pure quarantine path, collision-resolution, and verdict-action mapping rules.

use crate::config::VerdictDecision;
use crate::core::pdf_filter::{QUARANTINE_DIR_NAME, QUARANTINE_EXTENSION};
use std::path::{Path, PathBuf};

const MAX_COLLISION_ATTEMPTS: usize = 999;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerdictAction {
    Release,
    Purge,
    HoldForUser,
}

pub fn action_for_verdict(decision: &VerdictDecision, timed_out: bool) -> VerdictAction {
    if timed_out {
        return VerdictAction::HoldForUser;
    }

    match decision {
        VerdictDecision::Allowed => VerdictAction::Release,
        VerdictDecision::Blocked => VerdictAction::Purge,
        VerdictDecision::Warning => VerdictAction::HoldForUser,
    }
}

pub fn quarantine_dir_for(original_path: &Path) -> PathBuf {
    original_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(QUARANTINE_DIR_NAME)
}

pub fn quarantine_file_path(quarantine_dir: &Path, quarantine_id: &str) -> PathBuf {
    quarantine_dir.join(format!("{quarantine_id}.{QUARANTINE_EXTENSION}"))
}

pub fn quarantine_meta_path(quarantine_dir: &Path, quarantine_id: &str) -> PathBuf {
    quarantine_dir.join(format!("{quarantine_id}.meta.json"))
}

pub fn resolve_non_colliding_path<F>(desired: &Path, mut exists: F) -> PathBuf
where
    F: FnMut(&Path) -> bool,
{
    if !exists(desired) {
        return desired.to_path_buf();
    }

    let parent = desired.parent().unwrap_or_else(|| Path::new("."));
    let stem = desired
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let extension = desired.extension().and_then(|e| e.to_str());

    for index in 1..=MAX_COLLISION_ATTEMPTS {
        let name = match extension {
            Some(ext) => format!("{stem} ({index}).{ext}"),
            None => format!("{stem} ({index})"),
        };
        let candidate = parent.join(name);
        if !exists(&candidate) {
            return candidate;
        }
    }

    desired.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn maps_verdict_decisions_and_timeouts_to_quarantine_actions() {
        assert_eq!(
            action_for_verdict(&VerdictDecision::Allowed, false),
            VerdictAction::Release
        );
        assert_eq!(
            action_for_verdict(&VerdictDecision::Blocked, false),
            VerdictAction::Purge
        );
        assert_eq!(
            action_for_verdict(&VerdictDecision::Warning, false),
            VerdictAction::HoldForUser
        );
        assert_eq!(
            action_for_verdict(&VerdictDecision::Allowed, true),
            VerdictAction::HoldForUser
        );
    }

    #[test]
    fn uniquifies_destination_with_and_without_extension() {
        let existing: HashSet<PathBuf> = HashSet::from([
            PathBuf::from("/tmp/Downloads/invoice.pdf"),
            PathBuf::from("/tmp/Downloads/invoice (1).pdf"),
            PathBuf::from("/tmp/Downloads/document"),
        ]);

        let resolved_pdf =
            resolve_non_colliding_path(Path::new("/tmp/Downloads/invoice.pdf"), |candidate| {
                existing.contains(candidate)
            });
        let resolved_plain =
            resolve_non_colliding_path(Path::new("/tmp/Downloads/document"), |candidate| {
                existing.contains(candidate)
            });

        assert_eq!(
            resolved_pdf,
            PathBuf::from("/tmp/Downloads/invoice (2).pdf")
        );
        assert_eq!(resolved_plain, PathBuf::from("/tmp/Downloads/document (1)"));
    }

    #[test]
    fn places_quarantine_directory_next_to_original_file_for_atomic_rename() {
        assert_eq!(
            quarantine_dir_for(Path::new("/Users/alice/Desktop/invoice.pdf")),
            PathBuf::from("/Users/alice/Desktop/.charon-quarantine")
        );
    }
}
