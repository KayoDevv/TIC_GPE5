/** Component unit tests for @charon/ui graphic chart surfaces, states and verdict actions. */

import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import {
  AnalysisErrorPanel,
  AnalysisProgress,
  AnalysisTabs,
  CharonGlyph,
  FileDropZone,
  HistoryPanel,
  PopupButton,
  PopupFooter,
  PopupHeader,
  PopupShell,
  VerdictPanel,
  buildVerdictDetails
} from '../src/index';

describe('VerdictPanel', () => {
  it('renders warning override buttons when file is quarantined and emits decisions', async () => {
    const wrapper = mount(VerdictPanel, {
      props: {
        presentation: {
          tone: 'warning',
          label: 'Suspicious',
          detail: 'Embedded script attempted a network lookup.'
        },
        file: { name: 'invoice.pdf', size: 4096 },
        details: buildVerdictDetails({ ml_layer_score: 72 }),
        jobId: 'job-warn-1',
        quarantined: true
      }
    });

    const buttons = wrapper.findAll('button');
    const allowButton = buttons.find((button) => button.text() === 'Allow anyway');
    const deleteButton = buttons.find((button) => button.text() === 'Delete file');

    expect(allowButton).toBeDefined();
    expect(deleteButton).toBeDefined();

    await allowButton!.trigger('click');
    await deleteButton!.trigger('click');

    expect(wrapper.emitted('allowAnyway')).toHaveLength(1);
    expect(wrapper.emitted('deleteFile')).toHaveLength(1);
  });

  it('hides warning override buttons when file is not quarantined', () => {
    const wrapper = mount(VerdictPanel, {
      props: {
        presentation: { tone: 'warning', label: 'Suspicious', detail: 'Check manually.' },
        file: { name: 'manual.pdf', size: 1024 },
        details: buildVerdictDetails(null),
        jobId: 'job-warn-2',
        quarantined: false
      }
    });

    expect(wrapper.text()).not.toContain('Allow anyway');
    expect(wrapper.text()).not.toContain('Delete file');
  });

  it('renders open and reveal actions only when an allowed file is released', async () => {
    const wrapper = mount(VerdictPanel, {
      props: {
        presentation: { tone: 'allowed', label: 'Clean', detail: 'File cleared.' },
        file: { name: 'receipt.pdf', size: 1024 },
        details: buildVerdictDetails(null),
        jobId: 'job-ok-1',
        canOpenFile: true
      }
    });

    const openButton = wrapper.findAll('button').find((button) => button.text() === 'Open file');
    const revealButton = wrapper
      .findAll('button')
      .find((button) => button.text() === 'Show in folder');

    expect(openButton).toBeDefined();
    expect(revealButton).toBeDefined();

    await openButton!.trigger('click');
    await revealButton!.trigger('click');

    expect(wrapper.emitted('openFile')).toHaveLength(1);
    expect(wrapper.emitted('revealFile')).toHaveLength(1);
  });

  it('toggles technical details drawer and renders indicators and badges', async () => {
    const wrapper = mount(VerdictPanel, {
      props: {
        presentation: { tone: 'blocked', label: 'Malicious', detail: 'Exploit detected.' },
        file: { name: 'payload.pdf', size: 8192 },
        details: buildVerdictDetails({
          ml_layer_score: 96,
          sandbox_layer_iocs: [{ mitre_tactic: 'TA0011', description: 'Beacon to C2' }],
          sandbox_layer_timeout: false,
          llm_layer_malicious: true
        }),
        jobId: 'job-det-1'
      }
    });

    const toggle = wrapper.find('.details-toggle');
    expect(toggle.attributes('aria-expanded')).toBe('false');
    expect(wrapper.find('.details').exists()).toBe(false);

    await toggle.trigger('click');

    expect(toggle.attributes('aria-expanded')).toBe('true');
    expect(wrapper.find('.details').exists()).toBe(true);
    expect(wrapper.text()).toContain('96 / 100');
    expect(wrapper.text()).toContain('TA0011');
    expect(wrapper.text()).toContain('Beacon to C2');
    expect(wrapper.text()).toContain('Threat model: malicious');
    expect(wrapper.text()).toContain('Sandbox: completed');
  });

  it('escapes HTML payloads inside untrusted LLM explanations', () => {
    const maliciousHtml = '<img src=x onerror="window.__xss=1"><script>alert(1)</script>';
    const wrapper = mount(VerdictPanel, {
      props: {
        presentation: { tone: 'blocked', label: 'Malicious', detail: maliciousHtml },
        file: { name: 'evil.pdf', size: 2048 },
        details: buildVerdictDetails(null),
        jobId: 'job-xss-1'
      }
    });

    expect(wrapper.find('img').exists()).toBe(false);
    expect(wrapper.find('script').exists()).toBe(false);
    expect(wrapper.find('.explanation').text()).toBe(maliciousHtml);
  });
});

describe('AnalysisProgress, AnalysisErrorPanel and AnalysisTabs', () => {
  it('renders rounded percentage, progressbar ARIA and all three pipeline layers', () => {
    const wrapper = mount(AnalysisProgress, {
      props: { fileName: 'contract.pdf', progressRatio: 0.426 }
    });

    const bar = wrapper.find('[role="progressbar"]');
    expect(bar.attributes('aria-valuenow')).toBe('43');
    expect(wrapper.text()).toContain('contract.pdf');
    expect(wrapper.text()).toContain('43%');
    expect(wrapper.findAll('.layer')).toHaveLength(3);
  });

  it('renders error alert and emits retry and restart events', async () => {
    const wrapper = mount(AnalysisErrorPanel, {
      props: { message: 'File exceeds the 35 MB analysis limit.' }
    });

    expect(wrapper.find('[role="alert"]').text()).toContain('35 MB');

    const buttons = wrapper.findAll('button');
    await buttons.find((btn) => btn.text() === 'Retry')!.trigger('click');
    await buttons.find((btn) => btn.text() === 'Choose another file')!.trigger('click');

    expect(wrapper.emitted('retry')).toHaveLength(1);
    expect(wrapper.emitted('restart')).toHaveLength(1);
  });

  it('emits tab selection and marks active tab aria-selected', async () => {
    const wrapper = mount(AnalysisTabs, { props: { activeTab: 'analysis' } });
    const tabs = wrapper.findAll('[role="tab"]');

    expect(tabs[0].attributes('aria-selected')).toBe('true');
    expect(tabs[1].attributes('aria-selected')).toBe('false');

    await tabs[1].trigger('click');
    expect(wrapper.emitted('update:activeTab')?.[0]).toEqual(['history']);
  });
});

describe('CharonGlyph, Shell, Header, Button, Footer, DropZone and HistoryPanel', () => {
  it('renders distinct non-colour SVG geometries for every Charon state', () => {
    const allowed = mount(CharonGlyph, { props: { state: 'allowed' } });
    const blocked = mount(CharonGlyph, { props: { state: 'blocked' } });
    const warning = mount(CharonGlyph, { props: { state: 'warning' } });
    const analyzing = mount(CharonGlyph, { props: { state: 'analyzing' } });

    expect(allowed.find('circle').attributes('fill')).toBe('currentColor');
    expect(blocked.findAll('path')).toHaveLength(2);
    expect(warning.find('circle').attributes('stroke-dasharray')).toBe('2 2');
    expect(analyzing.findAll('path')).toHaveLength(2);
  });

  it('applies full-width mode on PopupShell and emits theme/close on PopupHeader', async () => {
    const shell = mount(PopupShell, {
      props: { state: 'analyzing', fullWidth: true }
    });
    expect(shell.classes()).toContain('full-width');
    expect(shell.classes()).toContain('analyzing');

    const header = mount(PopupHeader, {
      props: { state: 'idle', statusLabel: 'Standby', theme: 'light', showClose: true }
    });
    await header.find('button[aria-label="Switch to dark theme"]').trigger('click');
    await header.find('button[aria-label="Close"]').trigger('click');

    expect(header.emitted('toggleTheme')).toHaveLength(1);
    expect(header.emitted('close')).toHaveLength(1);
  });

  it('respects variant and disabled props on PopupButton', async () => {
    const wrapper = mount(PopupButton, {
      props: { variant: 'danger', disabled: true },
      slots: { default: 'Delete file' }
    });

    expect(wrapper.classes()).toContain('danger');
    expect(wrapper.attributes('disabled')).toBeDefined();
    await wrapper.trigger('click');
    expect(wrapper.emitted('click')).toBeUndefined();
  });

  it('renders entries with optional scores in HistoryPanel and status in PopupFooter', () => {
    const footer = mount(PopupFooter, {
      props: { version: '0.2.0', statusText: 'Protection active' }
    });
    expect(footer.text()).toContain('CHARON v0.2.0');
    expect(footer.text()).toContain('Protection active');

    const populated = mount(HistoryPanel, {
      props: {
        entries: [
          { name: 'clean.pdf', decision: 'allowed', score: 4, time: 100 },
          { name: 'timeout.pdf', decision: 'warning', score: null, time: 200 }
        ]
      }
    });
    expect(populated.findAll('.row')).toHaveLength(2);
    expect(populated.text()).toContain('4/100');
    expect(populated.find('.dot.warning').exists()).toBe(true);
  });

  it('reflects external drag state and emits selected file from FileDropZone', async () => {
    const wrapper = mount(FileDropZone, { props: { draggingExternal: true } });
    expect(wrapper.find('.drop-zone').classes()).toContain('dragging');
    expect(wrapper.text()).toContain('release to analyse.');

    const file = new File(['%PDF-1.7'], 'sample.pdf', { type: 'application/pdf' });
    const input = wrapper.find('input[type="file"]');

    Object.defineProperty(input.element, 'files', { value: [file], configurable: true });
    await input.trigger('change');

    expect(wrapper.emitted('select')?.[0]).toEqual([file]);
  });
});
