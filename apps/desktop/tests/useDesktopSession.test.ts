/** Unit tests for the desktop Vue session store and Tauri IPC bridge. */

import { effectScope } from 'vue';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { AnalysisSnapshot } from '@charon/ui';

const invokeMock = vi.fn();
const listenMock = vi.fn();

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => invokeMock(...args)
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: (...args: unknown[]) => listenMock(...args)
}));

import { DESKTOP_ANALYSIS_TIMEOUT_MS, useDesktopSession } from '../src/bridge/useDesktopSession';

describe('useDesktopSession', () => {
  beforeEach(() => {
    invokeMock.mockReset();
    listenMock.mockReset();
    listenMock.mockResolvedValue(() => undefined);
  });

  it('aligns the desktop deadline above the backend 330s WebSocket timeout', () => {
    expect(DESKTOP_ANALYSIS_TIMEOUT_MS).toBe(340_000);
  });

  it('loads desktop config, switches theme and invokes quarantine release/delete', async () => {
    const quarantinedWarning: AnalysisSnapshot = {
      phase: 'completed',
      file: { name: 'invoice.pdf', size: 2048 },
      startedAt: 1000,
      verdict: {
        job_id: 'job-1',
        final_decision: 'warning',
        user_explanation: 'Suspicious PDF action',
        technical_summary: null,
        timestamp: '2026-12-03T12:00:00Z'
      },
      jobId: 'job-1',
      timedOut: false,
      error: null,
      quarantineId: 'quarantine-1',
      quarantineStatus: 'quarantined',
      releasedPath: null
    };

    invokeMock.mockImplementation((command: string) => {
      if (command === 'get_desktop_config') {
        return Promise.resolve({
          apiBaseUrl: 'http://localhost:8000',
          theme: 'light',
          watcherEnabled: true,
          watchedFolders: ['/tmp/Downloads'],
          appVersion: '0.1.0'
        });
      }
      if (command === 'get_desktop_state') {
        return Promise.resolve({
          jobs: [quarantinedWarning],
          history: [],
          watcherEnabled: true
        });
      }
      return Promise.resolve(undefined);
    });

    const scope = effectScope();
    const session = scope.run(() => useDesktopSession())!;
    await Promise.resolve();
    await Promise.resolve();

    expect(session.activeSnapshot.value.quarantineId).toBe('quarantine-1');

    await session.toggleTheme();
    expect(invokeMock).toHaveBeenCalledWith('set_theme', { theme: 'dark' });

    await session.allowAnyway();
    expect(invokeMock).toHaveBeenCalledWith('release_quarantined_file', {
      quarantineId: 'quarantine-1'
    });

    await session.deleteFile();
    expect(invokeMock).toHaveBeenCalledWith('delete_quarantined_file', {
      quarantineId: 'quarantine-1'
    });

    scope.stop();
  });
});
