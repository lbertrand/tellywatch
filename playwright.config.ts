import * as os from 'node:os';
import * as path from 'node:path';
import { defineConfig, devices } from '@playwright/test';

const PORT = 3000;
const BASE_URL = `http://127.0.0.1:${PORT}`;
const E2E_DB_DIR = path.join(os.tmpdir(), 'tellywatch-e2e');
const E2E_DB_PATH = path.join(E2E_DB_DIR, 'tellywatch-test.db');

export default defineConfig({
  testDir: './tests/e2e',
  fullyParallel: false,
  workers: 1,
  forbidOnly: !!process.env.CI,
  reporter: 'list',
  use: {
    baseURL: BASE_URL,
    trace: 'retain-on-failure',
  },
  projects: [
    {
      name: 'desktop-chromium',
      use: { ...devices['Desktop Chrome'] },
    },
  ],
  webServer: {
    // Fresh ephemeral database per run; `exec` keeps the server in the managed process tree
    // so Playwright terminates it when the suite concludes.
    command: `rm -rf "${E2E_DB_DIR}" && mkdir -p "${E2E_DB_DIR}" && exec cargo run -p backend --bin tellywatch`,
    url: `${BASE_URL}/api/v1/health`,
    env: {
      PORT: String(PORT),
      TELLYWATCH_DB_PATH: E2E_DB_PATH,
    },
    reuseExistingServer: false,
    timeout: 600_000,
    stdout: 'pipe',
    stderr: 'pipe',
    gracefulShutdown: { signal: 'SIGTERM', timeout: 5_000 },
  },
});
