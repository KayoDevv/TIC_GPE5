/** Playwright E2E configuration launching the Vite desktop frontend in headless Chromium. */

import { defineConfig, devices } from '@playwright/test';

const DEV_SERVER_URL = 'http://127.0.0.1:1420';

export default defineConfig({
  testDir: './tests/e2e',
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  reporter: 'list',
  use: {
    baseURL: DEV_SERVER_URL,
    viewport: { width: 400, height: 580 }
  },
  projects: [
    {
      name: 'chromium',
      use: { ...devices['Desktop Chrome'] }
    }
  ],
  webServer: {
    command: 'npm run dev -- --host 127.0.0.1',
    url: DEV_SERVER_URL,
    reuseExistingServer: !process.env.CI,
    timeout: 30_000
  }
});
