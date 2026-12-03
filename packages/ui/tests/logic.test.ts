/** Unit tests for @charon/ui pure state, verdict presentation and formatting logic. */

import { describe, expect, it } from 'vitest';
import {
  IDLE_SNAPSHOT,
  TIMEOUT_PRESENTATION,
  buildVerdictDetails,
  formatFileSize,
  hasVerdictDetails,
  iconFileStem,
  presentSnapshot,
  presentVerdict,
  snapshotState,
  toolbarIconPaths,
  type AnalysisSnapshot,
  type VerdictMessage
} from '../src/index';

function buildSnapshot(overrides: Partial<AnalysisSnapshot> = {}): AnalysisSnapshot {
  return { ...IDLE_SNAPSHOT, ...overrides };
}

function buildVerdict(overrides: Partial<VerdictMessage> = {}): VerdictMessage {
  return {
    job_id: 'job-1',
    final_decision: 'allowed',
    user_explanation: null,
    technical_summary: null,
    timestamp: '2026-12-03T12:00:00Z',
    ...overrides
  };
}

describe('snapshotState and icon mapping', () => {
  it('returns analyzing while an analysis is in progress', () => {
    expect(snapshotState(buildSnapshot({ phase: 'analyzing' }))).toBe('analyzing');
  });

  it('returns warning when a completed analysis timed out', () => {
    expect(snapshotState(buildSnapshot({ phase: 'completed', timedOut: true }))).toBe('warning');
  });

  it('returns the verdict decision when completed without timeout', () => {
    const blocked = buildSnapshot({
      phase: 'completed',
      verdict: buildVerdict({ final_decision: 'blocked' })
    });
    expect(snapshotState(blocked)).toBe('blocked');
  });

  it('maps visual states to packaged icon stems and paths', () => {
    expect(iconFileStem('allowed')).toBe('safe');
    expect(iconFileStem('warning')).toBe('warn');
    expect(iconFileStem('blocked')).toBe('danger');
    expect(toolbarIconPaths('blocked')[32]).toBe('icons/eye/icon32-danger.png');
  });
});

describe('presentVerdict and presentSnapshot', () => {
  it('falls back to the default detail when explanation is blank', () => {
    const result = presentVerdict(buildVerdict({ final_decision: 'blocked', user_explanation: '  ' }));
    expect(result.tone).toBe('blocked');
    expect(result.label).toBe('Malicious');
    expect(result.detail).toContain('blocked');
  });

  it('returns timeout presentation when timed out', () => {
    const snapshot = buildSnapshot({ phase: 'completed', timedOut: true });
    expect(presentSnapshot(snapshot)).toEqual(TIMEOUT_PRESENTATION);
  });

  it('builds tiles, badges and IOC rows from technical summary', () => {
    const details = buildVerdictDetails({
      ml_layer_score: 88,
      sandbox_layer_iocs: [{ mitre_tactic: 'TA0002', description: 'Executed embedded JS' }],
      sandbox_layer_timeout: false,
      llm_layer_malicious: true
    });

    expect(hasVerdictDetails(details)).toBe(true);
    expect(details.tiles).toEqual([
      { label: 'Risk score', value: '88 / 100' },
      { label: 'Indicators', value: '1' }
    ]);
    expect(details.indicators).toEqual([{ code: 'TA0002', text: 'Executed embedded JS' }]);
    expect(details.badges[0]).toEqual({ label: 'Threat model: malicious', tone: 'blocked' });
  });
});

describe('formatFileSize', () => {
  it('renders bytes, kilobytes, megabytes and rejects invalid numbers', () => {
    expect(formatFileSize(512)).toBe('512 B');
    expect(formatFileSize(2048)).toBe('2.0 KB');
    expect(formatFileSize(5 * 1024 * 1024)).toBe('5.00 MB');
    expect(formatFileSize(-1)).toBe('—');
    expect(formatFileSize(Number.NaN)).toBe('—');
  });
});
