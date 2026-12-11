/** Unit tests for @charon/ui pure state, verdict presentation and formatting logic. */

import { describe, expect, it } from 'vitest';
import {
  ANALYSIS_TABS,
  IDLE_SNAPSHOT,
  PIPELINE_LAYERS,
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
  it('returns idle for standby and failed phases', () => {
    expect(snapshotState(buildSnapshot({ phase: 'idle' }))).toBe('idle');
    expect(snapshotState(buildSnapshot({ phase: 'failed', error: 'Network down' }))).toBe('idle');
  });

  it('returns analyzing while an analysis is in progress', () => {
    expect(snapshotState(buildSnapshot({ phase: 'analyzing' }))).toBe('analyzing');
  });

  it('returns warning when a completed analysis timed out', () => {
    expect(snapshotState(buildSnapshot({ phase: 'completed', timedOut: true }))).toBe('warning');
  });

  it('returns idle when completed without verdict or timeout', () => {
    expect(snapshotState(buildSnapshot({ phase: 'completed', verdict: null }))).toBe('idle');
  });

  it('returns the verdict decision when completed without timeout', () => {
    const blocked = buildSnapshot({
      phase: 'completed',
      verdict: buildVerdict({ final_decision: 'blocked' })
    });
    expect(snapshotState(blocked)).toBe('blocked');
  });

  it('maps every visual state to packaged icon stems and all icon sizes', () => {
    expect(iconFileStem('idle')).toBe('idle');
    expect(iconFileStem('analyzing')).toBe('analyzing');
    expect(iconFileStem('allowed')).toBe('safe');
    expect(iconFileStem('warning')).toBe('warn');
    expect(iconFileStem('blocked')).toBe('danger');

    const paths = toolbarIconPaths('blocked');
    expect(paths[16]).toBe('icons/eye/icon16-danger.png');
    expect(paths[32]).toBe('icons/eye/icon32-danger.png');
    expect(paths[48]).toBe('icons/eye/icon48-danger.png');
    expect(paths[128]).toBe('icons/eye/icon128-danger.png');
  });
});

describe('presentVerdict and presentSnapshot', () => {
  it('falls back to the default detail when explanation is blank', () => {
    const allowed = presentVerdict(buildVerdict({ final_decision: 'allowed', user_explanation: '' }));
    const warning = presentVerdict(buildVerdict({ final_decision: 'warning', user_explanation: null }));
    const blocked = presentVerdict(buildVerdict({ final_decision: 'blocked', user_explanation: '  ' }));

    expect(allowed.label).toBe('Clean');
    expect(warning.label).toBe('Suspicious');
    expect(blocked.tone).toBe('blocked');
    expect(blocked.label).toBe('Malicious');
    expect(blocked.detail).toContain('blocked');
  });

  it('preserves trimmed custom LLM explanation when present', () => {
    const result = presentVerdict(
      buildVerdict({ final_decision: 'warning', user_explanation: '  Embedded JS detected.  ' })
    );
    expect(result.detail).toBe('Embedded JS detected.');
  });

  it('returns null when snapshot is not completed and timeout presentation on timeout', () => {
    expect(presentSnapshot(buildSnapshot({ phase: 'analyzing' }))).toBeNull();
    expect(presentSnapshot(buildSnapshot({ phase: 'completed', verdict: null }))).toBeNull();
    expect(presentSnapshot(buildSnapshot({ phase: 'completed', timedOut: true }))).toEqual(
      TIMEOUT_PRESENTATION
    );
  });

  it('builds tiles, badges and IOC rows from technical summary with fallback keys', () => {
    const details = buildVerdictDetails({
      ml_layer_score: 88,
      sandbox_layer_iocs: [
        { mitre_tactic: 'TA0002', description: 'Executed embedded JS' },
        { type: 'domain', value: 'evil.example' },
        {}
      ],
      sandbox_layer_timeout: true,
      llm_layer_malicious: false
    });

    expect(hasVerdictDetails(details)).toBe(true);
    expect(details.tiles).toEqual([
      { label: 'Risk score', value: '88 / 100' },
      { label: 'Indicators', value: '3' }
    ]);
    expect(details.indicators).toEqual([
      { code: 'TA0002', text: 'Executed embedded JS' },
      { code: 'domain', text: 'evil.example' },
      { code: 'IOC', text: '' }
    ]);
    expect(details.badges).toEqual([
      { label: 'Threat model: clean', tone: null },
      { label: 'Sandbox: timed out', tone: 'warning' }
    ]);
  });

  it('reports empty details when summary is missing or blank', () => {
    expect(hasVerdictDetails(buildVerdictDetails(null))).toBe(false);
    expect(hasVerdictDetails(buildVerdictDetails({}))).toBe(false);
  });
});

describe('formatFileSize and static constants', () => {
  it('renders bytes, kilobytes, megabytes and rejects invalid numbers', () => {
    expect(formatFileSize(0)).toBe('0 B');
    expect(formatFileSize(512)).toBe('512 B');
    expect(formatFileSize(1024)).toBe('1.0 KB');
    expect(formatFileSize(2048)).toBe('2.0 KB');
    expect(formatFileSize(5 * 1024 * 1024)).toBe('5.00 MB');
    expect(formatFileSize(-1)).toBe('—');
    expect(formatFileSize(Number.NaN)).toBe('—');
    expect(formatFileSize(Number.POSITIVE_INFINITY)).toBe('—');
  });

  it('exposes the three analysis layers and two navigation tabs', () => {
    expect(PIPELINE_LAYERS).toEqual(['ML layer', 'Sandbox layer', 'LLM layer']);
    expect(ANALYSIS_TABS.map((tab) => tab.key)).toEqual(['analysis', 'history']);
  });
});
