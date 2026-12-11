/** Headless Chromium Playwright E2E journeys for the Charon desktop application. */

import { expect, test } from '@playwright/test';
import { installTauriHarness } from './tauriHarness';

test.describe('Charon Desktop E2E', () => {
  test('enforces Charon graphic chart tokens in light and dark themes', async ({ page }) => {
    await installTauriHarness(page);
    await page.goto('/');

    await expect(page.getByText('Charon', { exact: true })).toBeVisible();
    await expect(page.getByText('Watching PDF downloads')).toBeVisible();

    const lightTokens = await page.evaluate(() => {
      const styles = getComputedStyle(document.documentElement);
      return {
        bg: styles.getPropertyValue('--bg').trim().toLowerCase(),
        gold: styles.getPropertyValue('--gold').trim().toLowerCase()
      };
    });
    expect(lightTokens).toEqual({ bg: '#f4f1e8', gold: '#b08d57' });

    await page.getByRole('button', { name: 'Switch to dark theme' }).click();
    await expect(page.locator('html')).toHaveClass(/theme-dark/);

    const darkTokens = await page.evaluate(() => {
      const styles = getComputedStyle(document.documentElement);
      return {
        bg: styles.getPropertyValue('--bg').trim().toLowerCase(),
        gold: styles.getPropertyValue('--gold').trim().toLowerCase()
      };
    });
    expect(darkTokens).toEqual({ bg: '#1c1b16', gold: '#c7a66e' });
  });

  test('uploads a PDF manually, streams scanning state to allowed verdict, and records history', async ({
    page
  }) => {
    await installTauriHarness(page);
    await page.goto('/');

    const fileInput = page.locator('input[type="file"]');
    await fileInput.setInputFiles({
      name: 'invoice-q4.pdf',
      mimeType: 'application/pdf',
      buffer: Buffer.from('%PDF-1.7 clean invoice')
    });

    await expect(page.getByText('Analysis in progress')).toBeVisible();
    await expect(page.getByText('invoice-q4.pdf')).toBeVisible();

    await page.evaluate(() => {
      window.__CHARON_E2E__.emit('charon://state-updated', {
        jobs: [
          {
            phase: 'completed',
            file: { name: 'invoice-q4.pdf', size: 22 },
            startedAt: Date.now() - 1500,
            verdict: {
              job_id: 'e2e-upload-job',
              final_decision: 'allowed',
              user_explanation: 'Clean invoice PDF.',
              technical_summary: { ml_layer_score: 2, sandbox_layer_timeout: false },
              timestamp: '2026-12-07T10:00:00Z'
            },
            jobId: 'e2e-upload-job',
            timedOut: false,
            error: null,
            quarantineId: 'q-ok',
            quarantineStatus: 'released',
            releasedPath: '/tmp/Downloads/invoice-q4.pdf'
          }
        ],
        history: [{ name: 'invoice-q4.pdf', decision: 'allowed', score: 2, time: 1000 }],
        watcherEnabled: true
      });
    });

    await expect(page.getByText('Clean', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Open file' }).click();
    await page.getByRole('button', { name: 'Show in folder' }).click();

    const commands = await page.evaluate(() =>
      window.__CHARON_E2E__.invocations.map((item) => item.cmd)
    );
    expect(commands).toContain('open_released_file');
    expect(commands).toContain('reveal_released_file');

    await page.getByRole('tab', { name: 'History' }).click();
    await expect(page.getByText('invoice-q4.pdf')).toBeVisible();
    await expect(page.getByText('2/100')).toBeVisible();
  });

  test('holds suspicious PDF in quarantine, shows IOC details, and releases on Allow anyway', async ({
    page
  }) => {
    await installTauriHarness(page, {
      initialJobs: [
        {
          phase: 'completed',
          file: { name: 'vendor-form.pdf', size: 12_400 },
          startedAt: 1000,
          verdict: {
            job_id: 'job-warn-e2e',
            final_decision: 'warning',
            user_explanation: 'Contains an unverified external submitForm URI.',
            technical_summary: {
              ml_layer_score: 74,
              sandbox_layer_iocs: [
                { mitre_tactic: 'TA0001', description: 'External phishing URI' }
              ],
              sandbox_layer_timeout: false,
              llm_layer_malicious: false
            },
            timestamp: '2026-12-07T10:00:00Z'
          },
          jobId: 'job-warn-e2e',
          timedOut: false,
          error: null,
          quarantineId: 'q-warn-e2e',
          quarantineStatus: 'quarantined',
          releasedPath: null
        }
      ]
    });
    await page.goto('/');

    await expect(page.getByText('Suspicious')).toBeVisible();
    await page.getByRole('button', { name: 'Show details' }).click();
    await expect(page.getByText('74 / 100')).toBeVisible();
    await expect(page.getByText('TA0001')).toBeVisible();
    await expect(page.getByText('External phishing URI')).toBeVisible();

    await page.getByRole('button', { name: 'Allow anyway' }).click();
    await expect(page.getByRole('button', { name: 'Allow anyway' })).toHaveCount(0);

    const releaseCall = await page.evaluate(() =>
      window.__CHARON_E2E__.invocations.find((item) => item.cmd === 'release_quarantined_file')
    );
    expect(releaseCall?.args).toEqual({ quarantineId: 'q-warn-e2e' });
  });

  test('renders blocked LLM explanation safely without executing injected HTML', async ({
    page
  }) => {
    const xssPayload = '<img id="injected-xss" src=x onerror="window.__xss=true">Exploit blocked';
    await installTauriHarness(page, {
      initialJobs: [
        {
          phase: 'completed',
          file: { name: 'exploit.pdf', size: 9000 },
          startedAt: 1000,
          verdict: {
            job_id: 'job-blk-e2e',
            final_decision: 'blocked',
            user_explanation: xssPayload,
            technical_summary: { ml_layer_score: 99, llm_layer_malicious: true },
            timestamp: '2026-12-07T10:00:00Z'
          },
          jobId: 'job-blk-e2e',
          timedOut: false,
          error: null,
          quarantineId: 'q-blk-e2e',
          quarantineStatus: 'deleted',
          releasedPath: null
        }
      ]
    });
    await page.goto('/');

    await expect(page.getByText('Malicious', { exact: true })).toBeVisible();
    await expect(page.locator('#injected-xss')).toHaveCount(0);
    await expect(page.getByText(xssPayload)).toBeVisible();
  });

  test('switches between concurrent PDF job pills and toggles download protection', async ({
    page
  }) => {
    await installTauriHarness(page, {
      initialJobs: [
        {
          phase: 'analyzing',
          file: { name: 'first.pdf', size: 1024 },
          startedAt: Date.now(),
          verdict: null,
          jobId: 'job-first',
          timedOut: false,
          error: null,
          quarantineId: 'q-first',
          quarantineStatus: 'quarantined',
          releasedPath: null
        },
        {
          phase: 'completed',
          file: { name: 'second.pdf', size: 2048 },
          startedAt: Date.now() - 2000,
          verdict: {
            job_id: 'job-second',
            final_decision: 'allowed',
            user_explanation: 'Second PDF is clean.',
            technical_summary: null,
            timestamp: '2026-12-07T10:00:00Z'
          },
          jobId: 'job-second',
          timedOut: false,
          error: null,
          quarantineId: 'q-second',
          quarantineStatus: 'released',
          releasedPath: '/tmp/Downloads/second.pdf'
        }
      ]
    });
    await page.goto('/');

    await expect(page.getByText('Analysis in progress')).toBeVisible();
    await page.getByRole('button', { name: 'second.pdf' }).click();
    await expect(page.getByText('Second PDF is clean.')).toBeVisible();

    await page.getByRole('button', { name: 'Pause' }).click();
    await expect(page.getByText('Download watching paused')).toBeVisible();
    await page.getByRole('button', { name: 'Resume' }).click();
    await expect(page.getByText('Watching PDF downloads')).toBeVisible();
  });
});
