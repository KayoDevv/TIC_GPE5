/** Browser-side Tauri v2 IPC harness injected into Playwright pages for desktop E2E tests. */

import type { Page } from '@playwright/test';
import type { AnalysisSnapshot, HistoryEntry, Theme } from '@charon/ui';
import type { DesktopConfig, DesktopStatePayload } from '../../src/bridge/tauriClient';

export interface TauriHarnessOptions {
  config?: Partial<DesktopConfig>;
  initialJobs?: AnalysisSnapshot[];
  initialHistory?: HistoryEntry[];
}

declare global {
  interface Window {
    __CHARON_E2E__: {
      invocations: Array<{ cmd: string; args: Record<string, unknown> }>;
      emit: (eventName: string, payload: unknown) => void;
    };
  }
}

export async function installTauriHarness(
  page: Page,
  options: TauriHarnessOptions = {}
): Promise<void> {
  const defaultConfig: DesktopConfig = {
    apiBaseUrl: 'http://localhost:8000',
    theme: (options.config?.theme ?? 'light') as Theme,
    watcherEnabled: options.config?.watcherEnabled ?? true,
    watchedFolders: options.config?.watchedFolders ?? ['/tmp/Downloads'],
    appVersion: options.config?.appVersion ?? '0.1.0'
  };

  const initialState: DesktopStatePayload = {
    jobs: options.initialJobs ?? [],
    history: options.initialHistory ?? [],
    watcherEnabled: defaultConfig.watcherEnabled
  };

  await page.addInitScript(
    ({ config, state }) => {
      const callbacks = new Map<number, (event: { event: string; payload: unknown }) => void>();
      const listeners = new Map<string, Set<number>>();
      const invocations: Array<{ cmd: string; args: Record<string, unknown> }> = [];
      let nextId = 1;

      function emit(eventName: string, payload: unknown): void {
        const ids = listeners.get(eventName);
        if (!ids) {
          return;
        }
        for (const id of ids) {
          const cb = callbacks.get(id);
          if (cb) {
            cb({ event: eventName, payload });
          }
        }
      }

      const tauriInternals = {
        transformCallback(
          callback: (event: { event: string; payload: unknown }) => void
        ): number {
          const id = nextId++;
          callbacks.set(id, callback);
          return id;
        },
        invoke(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
          if (cmd === 'plugin:event|listen') {
            const eventName = String(args.event);
            const handlerId = Number(args.handler);
            const set = listeners.get(eventName) ?? new Set<number>();
            set.add(handlerId);
            listeners.set(eventName, set);
            return Promise.resolve(handlerId);
          }
          if (cmd === 'plugin:event|unlisten') {
            const eventName = String(args.event);
            const eventId = Number(args.eventId);
            listeners.get(eventName)?.delete(eventId);
            callbacks.delete(eventId);
            return Promise.resolve();
          }

          invocations.push({ cmd, args });

          if (cmd === 'get_desktop_config') {
            return Promise.resolve(config);
          }
          if (cmd === 'get_desktop_state') {
            return Promise.resolve(state);
          }
          if (cmd === 'set_theme') {
            config.theme = args.theme as Theme;
            return Promise.resolve();
          }
          if (cmd === 'set_watcher_enabled') {
            config.watcherEnabled = Boolean(args.enabled);
            state.watcherEnabled = Boolean(args.enabled);
            emit('charon://state-updated', { ...state });
            return Promise.resolve();
          }
          if (cmd === 'release_quarantined_file') {
            const id = String(args.quarantineId);
            state.jobs = state.jobs.map((job) =>
              job.quarantineId === id
                ? {
                    ...job,
                    quarantineStatus: 'released',
                    releasedPath: `/tmp/Downloads/${job.file?.name ?? 'file.pdf'}`
                  }
                : job
            );
            emit('charon://state-updated', { ...state });
            return Promise.resolve();
          }
          if (cmd === 'delete_quarantined_file') {
            const id = String(args.quarantineId);
            state.jobs = state.jobs.filter((job) => job.quarantineId !== id);
            emit('charon://state-updated', { ...state });
            return Promise.resolve();
          }
          if (cmd === 'analyse_file_bytes') {
            const fileName = String(args.name ?? 'upload.pdf');
            const byteLen = Array.isArray(args.bytes) ? args.bytes.length : 0;
            state.jobs = [
              {
                phase: 'analyzing',
                file: { name: fileName, size: byteLen },
                startedAt: Date.now(),
                verdict: null,
                jobId: 'e2e-upload-job',
                timedOut: false,
                error: null,
                quarantineId: null,
                quarantineStatus: 'none',
                releasedPath: null
              }
            ];
            emit('charon://state-updated', { ...state });
            return Promise.resolve();
          }
          return Promise.resolve();
        }
      };

      const eventPluginInternals = {
        unregisterListener(eventName: string, eventId: number): void {
          listeners.get(eventName)?.delete(eventId);
          callbacks.delete(eventId);
        }
      };

      Object.defineProperty(window, '__TAURI_INTERNALS__', {
        value: tauriInternals,
        configurable: true
      });
      Object.defineProperty(window, '__TAURI_EVENT_PLUGIN_INTERNALS__', {
        value: eventPluginInternals,
        configurable: true
      });
      window.__CHARON_E2E__ = { invocations, emit };
    },
    { config: defaultConfig, state: initialState }
  );
}
