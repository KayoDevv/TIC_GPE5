//! Cross-folder OS download watcher with internet-download tag filtering and write stability.

use crate::core::download_tag::{parse_chromium_download_dir, parse_firefox_download_dir};
use crate::core::pdf_filter::{
    evaluate_candidate, is_ignored_path, is_temporary_download, FilterVerdict, PDF_MAGIC_HEADER,
};
use crate::shell::quarantine_store::{compute_file_sha256, ApprovedReleases};
use notify::event::ModifyKind;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const STABILITY_CHECK_INTERVAL_MS: u64 = 150;
const STABILITY_REQUIRED_SAMPLES: usize = 2;
const STABILITY_MAX_ATTEMPTS: usize = 20;
const MACOS_QUARANTINE_XATTR: &str = "com.apple.quarantine";

#[derive(Debug, Clone)]
pub enum WatchOutcome {
    Ready(PathBuf),
    TooLarge {
        path: PathBuf,
        size: u64,
        limit: u64,
    },
}

pub struct DownloadWatcherHandle {
    _watcher: RecommendedWatcher,
}

pub fn discover_browser_download_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for candidate in chromium_preferences_candidates() {
        if let Ok(raw) = fs::read_to_string(&candidate) {
            if let Some(dir) = parse_chromium_download_dir(&raw) {
                dirs.push(dir);
            }
        }
    }
    for candidate in firefox_prefs_candidates() {
        if let Ok(raw) = fs::read_to_string(&candidate) {
            if let Some(dir) = parse_firefox_download_dir(&raw) {
                dirs.push(dir);
            }
        }
    }
    dirs
}

fn chromium_preferences_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(config_dir) = dirs::config_dir() {
        paths.push(config_dir.join("google-chrome/Default/Preferences"));
        paths.push(config_dir.join("microsoft-edge/Default/Preferences"));
        paths.push(config_dir.join("chromium/Default/Preferences"));
    }
    if let Some(data_dir) = dirs::data_local_dir() {
        paths.push(data_dir.join("Google/Chrome/User Data/Default/Preferences"));
        paths.push(data_dir.join("Microsoft/Edge/User Data/Default/Preferences"));
    }
    if let Some(home) = dirs::home_dir() {
        paths.push(home.join("Library/Application Support/Google/Chrome/Default/Preferences"));
        paths.push(home.join("Library/Application Support/Microsoft Edge/Default/Preferences"));
    }
    paths
}

fn firefox_prefs_candidates() -> Vec<PathBuf> {
    let mut prefs = Vec::new();
    let mut roots = Vec::new();
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join(".mozilla/firefox"));
        roots.push(home.join("Library/Application Support/Firefox/Profiles"));
    }
    if let Some(config_dir) = dirs::config_dir() {
        roots.push(config_dir.join("Mozilla/Firefox/Profiles"));
    }

    for root in roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let candidate = entry.path().join("prefs.js");
            if candidate.is_file() {
                prefs.push(candidate);
            }
        }
    }
    prefs
}

pub fn prune_nested_roots(mut candidates: Vec<PathBuf>) -> Vec<PathBuf> {
    candidates.sort_by_key(|path| path.components().count());
    let mut kept: Vec<PathBuf> = Vec::new();
    for path in candidates {
        if !kept.iter().any(|ancestor| path.starts_with(ancestor)) {
            kept.push(path);
        }
    }
    kept
}

pub fn build_watch_roots(configured_folders: &[String]) -> Vec<(PathBuf, RecursiveMode)> {
    let mut seen = HashSet::new();
    let mut candidates = Vec::new();

    let mut push_root = |path: PathBuf| {
        if path.is_dir() && seen.insert(path.clone()) {
            candidates.push(path);
        }
    };

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    if let Some(home) = dirs::home_dir() {
        push_root(home);
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(downloads) = dirs::download_dir() {
            push_root(downloads);
        }
        if let Some(desktop) = dirs::desktop_dir() {
            push_root(desktop);
        }
        if let Some(documents) = dirs::document_dir() {
            push_root(documents);
        }
    }

    for discovered in discover_browser_download_dirs() {
        push_root(discovered);
    }

    for raw in configured_folders {
        push_root(PathBuf::from(raw));
    }

    prune_nested_roots(candidates)
        .into_iter()
        .map(|path| (path, RecursiveMode::Recursive))
        .collect()
}

fn is_in_explicit_download_dir(path: &Path, explicit_dirs: &[PathBuf]) -> bool {
    explicit_dirs.iter().any(|dir| path.starts_with(dir))
}

#[cfg(target_os = "macos")]
fn has_os_internet_download_tag(path: &Path) -> bool {
    xattr::get(path, MACOS_QUARANTINE_XATTR)
        .map(|value| value.is_some())
        .unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn has_os_internet_download_tag(path: &Path) -> bool {
    let mut ads_path = path.as_os_str().to_os_string();
    ads_path.push(":Zone.Identifier");
    fs::read_to_string(PathBuf::from(ads_path))
        .map(|raw| crate::core::download_tag::is_internet_zone_identifier(&raw))
        .unwrap_or(false)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn has_os_internet_download_tag(_path: &Path) -> bool {
    let _ = MACOS_QUARANTINE_XATTR;
    true
}

fn wait_for_write_stability(path: &Path) -> Option<u64> {
    let mut last_size: Option<u64> = None;
    let mut stable_count = 0usize;

    for _ in 0..STABILITY_MAX_ATTEMPTS {
        let Ok(meta) = fs::metadata(path) else {
            return None;
        };
        if !meta.is_file() {
            return None;
        }
        let current_size = meta.len();
        let readable = File::open(path).is_ok();
        if readable && last_size == Some(current_size) && current_size > 0 {
            stable_count += 1;
            if stable_count >= STABILITY_REQUIRED_SAMPLES {
                return Some(current_size);
            }
        } else {
            stable_count = 0;
        }
        last_size = Some(current_size);
        thread::sleep(Duration::from_millis(STABILITY_CHECK_INTERVAL_MS));
    }

    last_size.filter(|size| *size > 0)
}

fn read_header_bytes(path: &Path) -> Vec<u8> {
    let Ok(mut file) = File::open(path) else {
        return Vec::new();
    };
    let mut header = vec![0u8; PDF_MAGIC_HEADER.len()];
    let read = file.read(&mut header).unwrap_or(0);
    header.truncate(read);
    header
}

fn is_relevant_event(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_))
    )
}

fn evaluate_and_dispatch<F>(
    path: PathBuf,
    explicit_dirs: &[PathBuf],
    approved: &ApprovedReleases,
    on_outcome: &F,
) where
    F: Fn(WatchOutcome) + Send + Sync + 'static,
{
    if is_ignored_path(&path) || is_temporary_download(&path) {
        return;
    }

    let Some(size) = wait_for_write_stability(&path) else {
        return;
    };

    let header = read_header_bytes(&path);
    match evaluate_candidate(&path, &header, size) {
        FilterVerdict::Ignore => return,
        FilterVerdict::RejectTooLarge { size, limit } => {
            on_outcome(WatchOutcome::TooLarge { path, size, limit });
            return;
        }
        FilterVerdict::Accept => {}
    }

    let tagged_download =
        is_in_explicit_download_dir(&path, explicit_dirs) || has_os_internet_download_tag(&path);
    if !tagged_download {
        return;
    }

    if let Ok(sha256) = compute_file_sha256(&path) {
        if approved.consume_if_approved(&path, &sha256) {
            return;
        }
    }

    on_outcome(WatchOutcome::Ready(path));
}

struct InFlightClaim {
    path: PathBuf,
    in_flight: Arc<Mutex<HashSet<PathBuf>>>,
}

impl InFlightClaim {
    fn try_acquire(in_flight: Arc<Mutex<HashSet<PathBuf>>>, path: PathBuf) -> Option<Self> {
        let inserted = in_flight
            .lock()
            .map(|mut set| set.insert(path.clone()))
            .unwrap_or(false);
        inserted.then_some(Self { path, in_flight })
    }
}

impl Drop for InFlightClaim {
    fn drop(&mut self) {
        if let Ok(mut set) = self.in_flight.lock() {
            set.remove(&self.path);
        }
    }
}

pub fn start_watcher_on_dirs<F>(
    watch_roots: Vec<(PathBuf, RecursiveMode)>,
    explicit_dirs: Vec<PathBuf>,
    enabled: Arc<AtomicBool>,
    approved: Arc<ApprovedReleases>,
    on_outcome: F,
) -> Result<DownloadWatcherHandle, String>
where
    F: Fn(WatchOutcome) + Send + Sync + 'static,
{
    let explicit_shared = Arc::new(explicit_dirs);
    let callback = Arc::new(on_outcome);
    let in_flight: Arc<Mutex<HashSet<PathBuf>>> = Arc::new(Mutex::new(HashSet::new()));

    let mut watcher = notify::recommended_watcher(move |result: Result<Event, notify::Error>| {
        if !enabled.load(Ordering::Relaxed) {
            return;
        }
        let Ok(event) = result else {
            return;
        };
        if !is_relevant_event(&event.kind) {
            return;
        }
        for path in event.paths {
            let Some(claim) = InFlightClaim::try_acquire(Arc::clone(&in_flight), path.clone())
            else {
                continue;
            };
            let explicit = Arc::clone(&explicit_shared);
            let approved_clone = Arc::clone(&approved);
            let cb = Arc::clone(&callback);
            thread::spawn(move || {
                let _guard = claim;
                evaluate_and_dispatch(path, &explicit, &approved_clone, cb.as_ref());
            });
        }
    })
    .map_err(|err| format!("Failed to initialise OS file watcher: {err}"))?;

    for (root, mode) in watch_roots {
        let _ = watcher.watch(&root, mode);
    }

    Ok(DownloadWatcherHandle { _watcher: watcher })
}

pub fn start_download_watcher<F>(
    configured_folders: &[String],
    enabled: Arc<AtomicBool>,
    approved: Arc<ApprovedReleases>,
    on_outcome: F,
) -> Result<DownloadWatcherHandle, String>
where
    F: Fn(WatchOutcome) + Send + Sync + 'static,
{
    let mut explicit_dirs: Vec<PathBuf> = configured_folders.iter().map(PathBuf::from).collect();
    if let Some(downloads) = dirs::download_dir() {
        explicit_dirs.push(downloads);
    }
    explicit_dirs.extend(discover_browser_download_dirs());

    start_watcher_on_dirs(
        build_watch_roots(configured_folders),
        explicit_dirs,
        enabled,
        approved,
        on_outcome,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prunes_nested_watch_roots_covered_by_ancestor() {
        let pruned = prune_nested_roots(vec![
            PathBuf::from("/Users/alice/Downloads"),
            PathBuf::from("/Users/alice"),
            PathBuf::from("/Users/alice/Desktop/Work"),
            PathBuf::from("/Volumes/External/Downloads"),
        ]);

        assert_eq!(
            pruned,
            vec![
                PathBuf::from("/Users/alice"),
                PathBuf::from("/Volumes/External/Downloads"),
            ]
        );
    }

    #[test]
    fn deduplicates_concurrent_in_flight_claims_until_released() {
        let in_flight = Arc::new(Mutex::new(HashSet::new()));
        let path = PathBuf::from("/Users/alice/Downloads/invoice.pdf");

        let first = InFlightClaim::try_acquire(Arc::clone(&in_flight), path.clone());
        let duplicate = InFlightClaim::try_acquire(Arc::clone(&in_flight), path.clone());

        assert!(first.is_some());
        assert!(duplicate.is_none());

        drop(first);
        assert!(InFlightClaim::try_acquire(in_flight, path).is_some());
    }
}
