/** Reactive multi-job session store synchronised with the Tauri Rust backend. */

import { computed, onScopeDispose, ref, watch, type ComputedRef, type Ref } from 'vue';
import {
  IDLE_SNAPSHOT,
  type AnalysisSnapshot,
  type HistoryEntry,
  type Theme
} from '@charon/ui';
import {
  deleteQuarantinedFile,
  dismissJob,
  hideMainWindow,
  loadDesktopConfig,
  loadDesktopState,
  openReleasedFile,
  releaseQuarantinedFile,
  revealReleasedFile,
  setThemePreference,
  setWatcherEnabled,
  submitManualFileBytes,
  subscribeDesktopState,
  subscribeDragState
} from './tauriClient';

export const DESKTOP_ANALYSIS_TIMEOUT_MS = 340_000;
const PROGRESS_TICK_MS = 250;
const MAX_PENDING_PROGRESS_RATIO = 0.98;
const COMPLETED_PROGRESS_RATIO = 1;
const DEFAULT_VERSION = '0.1.0';

export interface DesktopSession {
  jobs: Ref<AnalysisSnapshot[]>;
  selectedJobId: Ref<string | null>;
  activeSnapshot: ComputedRef<AnalysisSnapshot>;
  history: Ref<HistoryEntry[]>;
  theme: Ref<Theme>;
  watcherEnabled: Ref<boolean>;
  appVersion: Ref<string>;
  draggingExternal: Ref<boolean>;
  progressRatio: ComputedRef<number>;
  selectJob: (jobId: string) => void;
  toggleTheme: () => Promise<void>;
  toggleWatcher: () => Promise<void>;
  hideWindow: () => Promise<void>;
  analyseFile: (file: File) => Promise<void>;
  allowAnyway: () => Promise<void>;
  deleteFile: () => Promise<void>;
  openFile: () => Promise<void>;
  revealFile: () => Promise<void>;
  resetActive: () => Promise<void>;
}

function applyThemeClass(theme: Theme): void {
  if (typeof document === 'undefined') {
    return;
  }

  document.documentElement.classList.toggle('theme-dark', theme === 'dark');
  document.documentElement.classList.toggle('theme-light', theme === 'light');
}

function resolveActiveSnapshot(
  jobs: AnalysisSnapshot[],
  selectedJobId: string | null
): AnalysisSnapshot {
  if (jobs.length === 0) {
    return IDLE_SNAPSHOT;
  }

  const chosen = jobs.find((job) => (job.jobId ?? job.quarantineId) === selectedJobId);
  return chosen ?? jobs[0];
}

export function useDesktopSession(): DesktopSession {
  const jobs = ref<AnalysisSnapshot[]>([]);
  const selectedJobId = ref<string | null>(null);
  const history = ref<HistoryEntry[]>([]);
  const theme = ref<Theme>('light');
  const watcherEnabled = ref(true);
  const appVersion = ref(DEFAULT_VERSION);
  const draggingExternal = ref(false);
  const now = ref(Date.now());
  let ticker: ReturnType<typeof setInterval> | null = null;
  const unlisteners: Array<() => void> = [];

  const activeSnapshot = computed(() => resolveActiveSnapshot(jobs.value, selectedJobId.value));

  function stopTicker(): void {
    if (ticker !== null) {
      clearInterval(ticker);
      ticker = null;
    }
  }

  watch(
    () => activeSnapshot.value.phase,
    (phase) => {
      stopTicker();
      if (phase === 'analyzing') {
        now.value = Date.now();
        ticker = setInterval(() => {
          now.value = Date.now();
        }, PROGRESS_TICK_MS);
      }
    },
    { immediate: true }
  );

  void loadDesktopConfig()
    .then((config) => {
      theme.value = config.theme;
      watcherEnabled.value = config.watcherEnabled;
      appVersion.value = config.appVersion;
      applyThemeClass(config.theme);
    })
    .catch(() => applyThemeClass(theme.value));

  void loadDesktopState()
    .then((payload) => {
      jobs.value = payload.jobs;
      history.value = payload.history;
      watcherEnabled.value = payload.watcherEnabled;
    })
    .catch(() => undefined);

  void subscribeDesktopState((payload) => {
    jobs.value = payload.jobs;
    history.value = payload.history;
    watcherEnabled.value = payload.watcherEnabled;
  }).then((unlisten) => unlisteners.push(unlisten));

  void subscribeDragState((dragging) => {
    draggingExternal.value = dragging;
  }).then((unlisten) => unlisteners.push(unlisten));

  onScopeDispose(() => {
    stopTicker();
    for (const unlisten of unlisteners) {
      unlisten();
    }
  });

  const progressRatio = computed(() => {
    const current = activeSnapshot.value;
    if (current.phase === 'completed') {
      return COMPLETED_PROGRESS_RATIO;
    }

    if (current.phase !== 'analyzing' || current.startedAt === null) {
      return 0;
    }

    const ratio = (now.value - current.startedAt) / DESKTOP_ANALYSIS_TIMEOUT_MS;
    return Math.min(Math.max(ratio, 0), MAX_PENDING_PROGRESS_RATIO);
  });

  async function toggleTheme(): Promise<void> {
    const next: Theme = theme.value === 'dark' ? 'light' : 'dark';
    theme.value = next;
    applyThemeClass(next);
    await setThemePreference(next);
  }

  async function toggleWatcher(): Promise<void> {
    const next = !watcherEnabled.value;
    watcherEnabled.value = next;
    await setWatcherEnabled(next);
  }

  async function analyseFile(file: File): Promise<void> {
    const buffer = await file.arrayBuffer();
    await submitManualFileBytes(file.name, new Uint8Array(buffer));
  }

  async function allowAnyway(): Promise<void> {
    const id = activeSnapshot.value.quarantineId;
    if (id) {
      await releaseQuarantinedFile(id);
    }
  }

  async function deleteFile(): Promise<void> {
    const id = activeSnapshot.value.quarantineId;
    if (id) {
      await deleteQuarantinedFile(id);
    }
  }

  async function openFile(): Promise<void> {
    const path = activeSnapshot.value.releasedPath;
    if (path) {
      await openReleasedFile(path);
    }
  }

  async function revealFile(): Promise<void> {
    const path = activeSnapshot.value.releasedPath;
    if (path) {
      await revealReleasedFile(path);
    }
  }

  async function resetActive(): Promise<void> {
    const id = activeSnapshot.value.jobId ?? activeSnapshot.value.quarantineId;
    if (id) {
      await dismissJob(id);
    }
  }

  return {
    jobs,
    selectedJobId,
    activeSnapshot,
    history,
    theme,
    watcherEnabled,
    appVersion,
    draggingExternal,
    progressRatio,
    selectJob: (jobId: string) => {
      selectedJobId.value = jobId;
    },
    toggleTheme,
    toggleWatcher,
    hideWindow: hideMainWindow,
    analyseFile,
    allowAnyway,
    deleteFile,
    openFile,
    revealFile,
    resetActive
  };
}
