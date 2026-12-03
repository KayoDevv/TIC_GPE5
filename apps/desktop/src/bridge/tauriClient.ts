/** Typed IPC adapter between the Vue frontend and the Tauri Rust shell. */

import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { AnalysisSnapshot, HistoryEntry, Theme } from '@charon/ui';

export interface DesktopConfig {
  apiBaseUrl: string;
  theme: Theme;
  watcherEnabled: boolean;
  watchedFolders: string[];
  appVersion: string;
}

export interface DesktopStatePayload {
  jobs: AnalysisSnapshot[];
  history: HistoryEntry[];
  watcherEnabled: boolean;
}

export const STATE_EVENT = 'charon://state-updated';
export const DRAG_STATE_EVENT = 'charon://drag-state';

export function loadDesktopConfig(): Promise<DesktopConfig> {
  return invoke<DesktopConfig>('get_desktop_config');
}

export function loadDesktopState(): Promise<DesktopStatePayload> {
  return invoke<DesktopStatePayload>('get_desktop_state');
}

export function setThemePreference(theme: Theme): Promise<void> {
  return invoke<void>('set_theme', { theme });
}

export function setWatcherEnabled(enabled: boolean): Promise<void> {
  return invoke<void>('set_watcher_enabled', { enabled });
}

export function hideMainWindow(): Promise<void> {
  return invoke<void>('hide_main_window');
}

export function submitManualFilePath(path: string): Promise<void> {
  return invoke<void>('analyse_file_path', { path });
}

export function submitManualFileBytes(name: string, bytes: Uint8Array): Promise<void> {
  return invoke<void>('analyse_file_bytes', { name, bytes: Array.from(bytes) });
}

export function releaseQuarantinedFile(quarantineId: string): Promise<void> {
  return invoke<void>('release_quarantined_file', { quarantineId });
}

export function deleteQuarantinedFile(quarantineId: string): Promise<void> {
  return invoke<void>('delete_quarantined_file', { quarantineId });
}

export function openReleasedFile(path: string): Promise<void> {
  return invoke<void>('open_released_file', { path });
}

export function revealReleasedFile(path: string): Promise<void> {
  return invoke<void>('reveal_released_file', { path });
}

export function dismissJob(jobId: string): Promise<void> {
  return invoke<void>('dismiss_job', { jobId });
}

export function subscribeDesktopState(
  handler: (payload: DesktopStatePayload) => void
): Promise<UnlistenFn> {
  return listen<DesktopStatePayload>(STATE_EVENT, (event) => handler(event.payload));
}

export function subscribeDragState(handler: (dragging: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>(DRAG_STATE_EVENT, (event) => handler(event.payload));
}
