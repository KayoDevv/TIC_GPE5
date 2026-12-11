/** Integration tests mounting the full Charon desktop App with live Tauri event streaming. */

import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { AnalysisSnapshot } from '@charon/ui';
import type { DesktopStatePayload } from '../src/bridge/tauriClient';

const invokeMock = vi.fn();
const listeners = new Map<string, Array<(event: { payload: unknown }) => void>>();

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => invokeMock(...args)
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn((eventName: string, cb: (event: { payload: unknown }) => void) => {
    const existing = listeners.get(eventName) ?? [];
    existing.push(cb);
    listeners.set(eventName, existing);
    return Promise.resolve(() => {
      const current = listeners.get(eventName) ?? [];
      listeners.set(
        eventName,
        current.filter((item) => item !== cb)
      );
    });
  })
}));

import App from '../src/App.vue';

function emitTauriEvent(name: string, payload: unknown): void {
  for (const handler of listeners.get(name) ?? []) {
    handler({ payload });
  }
}

function buildWarningJob(id: string, name: string): AnalysisSnapshot {
  return {
    phase: 'completed',
    file: { name, size: 3072 },
    startedAt: 1000,
    verdict: {
      job_id: id,
      final_decision: 'warning',
      user_explanation: 'External link inside PDF.',
      technical_summary: { ml_layer_score: 68 },
      timestamp: '2026-12-07T10:00:00Z'
    },
    jobId: id,
    timedOut: false,
    error: null,
    quarantineId: `q-${id}`,
    quarantineStatus: 'quarantined',
    releasedPath: null
  };
}

function buildAllowedJob(id: string, name: string): AnalysisSnapshot {
  return {
    phase: 'completed',
    file: { name, size: 1536 },
    startedAt: 1000,
    verdict: {
      job_id: id,
      final_decision: 'allowed',
      user_explanation: 'No malicious indicators.',
      technical_summary: { ml_layer_score: 3 },
      timestamp: '2026-12-07T10:00:00Z'
    },
    jobId: id,
    timedOut: false,
    error: null,
    quarantineId: `q-${id}`,
    quarantineStatus: 'released',
    releasedPath: `/tmp/Downloads/${name}`
  };
}

describe('Desktop App integration', () => {
  beforeEach(() => {
    invokeMock.mockReset();
    listeners.clear();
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
        return Promise.resolve({ jobs: [], history: [], watcherEnabled: true });
      }
      return Promise.resolve(undefined);
    });
  });

  it('transitions across standby, analyzing, multi-job verdicts, pause toggle and history', async () => {
    const wrapper = mount(App);
    await flushPromises();

    expect(wrapper.text()).toContain('Watching PDF downloads');
    expect(wrapper.text()).toContain('drop a PDF here');

    await wrapper.find('.protection-toggle').trigger('click');
    expect(invokeMock).toHaveBeenCalledWith('set_watcher_enabled', { enabled: false });
    expect(wrapper.text()).toContain('Download watching paused');

    const analyzingPayload: DesktopStatePayload = {
      jobs: [
        {
          phase: 'analyzing',
          file: { name: 'invoice.pdf', size: 2048 },
          startedAt: Date.now(),
          verdict: null,
          jobId: 'job-scan',
          timedOut: false,
          error: null,
          quarantineId: 'q-scan',
          quarantineStatus: 'quarantined',
          releasedPath: null
        }
      ],
      history: [],
      watcherEnabled: true
    };
    emitTauriEvent('charon://state-updated', analyzingPayload);
    await flushPromises();

    expect(wrapper.text()).toContain('Analysis in progress');
    expect(wrapper.text()).toContain('invoice.pdf');

    const multiJobPayload: DesktopStatePayload = {
      jobs: [buildWarningJob('job-1', 'suspect.pdf'), buildAllowedJob('job-2', 'clean.pdf')],
      history: [
        { name: 'suspect.pdf', decision: 'warning', score: 68, time: 2000 },
        { name: 'clean.pdf', decision: 'allowed', score: 3, time: 1900 }
      ],
      watcherEnabled: true
    };
    emitTauriEvent('charon://state-updated', multiJobPayload);
    await flushPromises();

    const pills = wrapper.findAll('.job-pill');
    expect(pills).toHaveLength(2);
    expect(wrapper.text()).toContain('Allow anyway');

    await pills[1].trigger('click');
    expect(wrapper.text()).toContain('clean.pdf');
    expect(wrapper.text()).toContain('Open file');

    await wrapper.findAll('button').find((b) => b.text() === 'Open file')!.trigger('click');
    expect(invokeMock).toHaveBeenCalledWith('open_released_file', {
      path: '/tmp/Downloads/clean.pdf'
    });

    await wrapper.findAll('[role="tab"]')[1].trigger('click');
    expect(wrapper.text()).toContain('suspect.pdf');
    expect(wrapper.text()).toContain('68/100');
  });

  it('escapes HTML inside live blocked explanations and renders failed analysis errors', async () => {
    const wrapper = mount(App);
    await flushPromises();

    emitTauriEvent('charon://state-updated', {
      jobs: [
        {
          phase: 'completed',
          file: { name: 'exploit.pdf', size: 4096 },
          startedAt: 1000,
          verdict: {
            job_id: 'job-xss',
            final_decision: 'blocked',
            user_explanation: '<img src=x onerror=alert(1)>Blocked exploit',
            technical_summary: { ml_layer_score: 99 },
            timestamp: '2026-12-07T10:00:00Z'
          },
          jobId: 'job-xss',
          timedOut: false,
          error: null,
          quarantineId: 'q-xss',
          quarantineStatus: 'deleted',
          releasedPath: null
        }
      ],
      history: [],
      watcherEnabled: true
    });
    await flushPromises();

    expect(wrapper.find('img').exists()).toBe(false);
    expect(wrapper.text()).toContain('<img src=x onerror=alert(1)>Blocked exploit');

    emitTauriEvent('charon://state-updated', {
      jobs: [
        {
          phase: 'failed',
          file: { name: 'huge.pdf', size: 40_000_000 },
          startedAt: 1000,
          verdict: null,
          jobId: 'job-fail',
          timedOut: false,
          error: 'File exceeds the 35 MB analysis limit.',
          quarantineId: null,
          quarantineStatus: 'none',
          releasedPath: null
        }
      ],
      history: [],
      watcherEnabled: true
    });
    await flushPromises();

    expect(wrapper.find('[role="alert"]').text()).toContain('35 MB');
  });
});
