/** Component unit tests for @charon/ui graphic chart surfaces and verdict actions. */

import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import {
  FileDropZone,
  HistoryPanel,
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

  it('renders open and reveal actions when an allowed file is released', async () => {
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

  it('escapes HTML payloads inside untrusted LLM explanations', () => {
    const maliciousHtml = '<img src=x onerror="window.__xss=1">suspicious';
    const wrapper = mount(VerdictPanel, {
      props: {
        presentation: { tone: 'blocked', label: 'Malicious', detail: maliciousHtml },
        file: { name: 'evil.pdf', size: 2048 },
        details: buildVerdictDetails(null),
        jobId: 'job-xss-1'
      }
    });

    expect(wrapper.find('img').exists()).toBe(false);
    expect(wrapper.find('.explanation').text()).toBe(maliciousHtml);
  });
});

describe('Shell, Header, Footer, DropZone and HistoryPanel', () => {
  it('applies full-width mode on PopupShell and hides close button when configured', () => {
    const shell = mount(PopupShell, {
      props: { state: 'analyzing', fullWidth: true }
    });
    expect(shell.classes()).toContain('full-width');
    expect(shell.classes()).toContain('analyzing');

    const header = mount(PopupHeader, {
      props: { state: 'idle', statusLabel: 'Standby', theme: 'dark', showClose: false }
    });
    expect(header.find('button[aria-label="Close"]').exists()).toBe(false);
  });

  it('shows status text in PopupFooter and empty copy in HistoryPanel', () => {
    const footer = mount(PopupFooter, {
      props: { version: '0.2.0', statusText: 'Watching downloads' }
    });
    expect(footer.text()).toContain('CHARON v0.2.0');
    expect(footer.text()).toContain('Watching downloads');

    const history = mount(HistoryPanel, { props: { entries: [] } });
    expect(history.text()).toContain('no analysis yet.');
  });

  it('emits selected file from FileDropZone', async () => {
    const wrapper = mount(FileDropZone);
    const file = new File(['%PDF-1.7'], 'sample.pdf', { type: 'application/pdf' });
    const input = wrapper.find('input[type="file"]');

    Object.defineProperty(input.element, 'files', { value: [file], configurable: true });
    await input.trigger('change');

    expect(wrapper.emitted('select')?.[0]).toEqual([file]);
  });
});
