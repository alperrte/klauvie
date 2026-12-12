import { defineConfig } from '@playwright/test';

// Headless checks of the production bundle (`vite preview` serves dist/). The Tauri backend is
// replaced per test by e2e/tauri-mock.ts; nothing here starts the desktop app or a provider.
export default defineConfig({
  testDir: './e2e',
  timeout: 20_000,
  retries: 0,
  reporter: [['list']],
  use: {
    baseURL: 'http://127.0.0.1:4173',
    // Existing specs read the Turkish interface through the "system language" default.
    locale: 'tr-TR',
    // The installed Chrome is used; no browser is downloaded.
    channel: process.env.CI ? undefined : 'chrome',
    headless: true,
  },
  webServer: {
    command: 'npx vite preview --host 127.0.0.1 --port 4173 --strictPort',
    url: 'http://127.0.0.1:4173',
    reuseExistingServer: !process.env.CI,
  },
});
