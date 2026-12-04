//! Imperative shell modules isolating OS, network and UI integration at the edges.

pub mod download_watcher;
pub mod job_registry;
pub mod quarantine_store;
pub mod tray_shell;
pub mod verdict_client;
