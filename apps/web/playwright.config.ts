import { defineConfig, devices } from '@playwright/test';

const baseURL = process.env.FLEET_WEB_URL ?? 'http://localhost:3100';

/** Needs a Traccar or Fleet server with the data of scripts/seed-demo.mjs. */
export default defineConfig({
  testDir: 'tests/e2e',
  forbidOnly: Boolean(process.env.CI),
  reporter: 'list',
  use: { baseURL, trace: 'retain-on-failure' },
  webServer: {
    command: 'bun run dev --port 3100',
    url: `${baseURL}/login`,
    reuseExistingServer: true,
    env: { FLEET_API_PROXY: process.env.FLEET_API_PROXY ?? 'http://localhost:8082' },
  },
  projects: [
    { name: 'light', use: { ...devices['Desktop Chrome'], colorScheme: 'light' } },
    { name: 'dark', use: { ...devices['Desktop Chrome'], colorScheme: 'dark' } },
    { name: 'phone', use: { ...devices['Pixel 7'], colorScheme: 'light' } },
  ],
});
