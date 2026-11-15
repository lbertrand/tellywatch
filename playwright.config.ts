import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { execSync } from 'node:child_process';
import { defineConfig, devices } from '@playwright/test';

// Ensure local project browsers are used when available in node_modules or .browsers
const LOCAL_BROWSERS = path.resolve(__dirname, 'node_modules/playwright-core/.local-browsers');
const WORKSPACE_BROWSERS = path.resolve(__dirname, '.browsers');
if (!process.env.PLAYWRIGHT_BROWSERS_PATH) {
  if (fs.existsSync(LOCAL_BROWSERS)) {
    process.env.PLAYWRIGHT_BROWSERS_PATH = LOCAL_BROWSERS;
  } else if (fs.existsSync(WORKSPACE_BROWSERS)) {
    process.env.PLAYWRIGHT_BROWSERS_PATH = WORKSPACE_BROWSERS;
  }
}

function resolveAvailablePort(preferredPort = 3100): number {
  if (process.env.E2E_PORT) {
    return Number(process.env.E2E_PORT);
  }
  for (let p = preferredPort; p < preferredPort + 100; p++) {
    try {
      execSync(
        `node -e "const net = require('net'); const s = net.createServer(); s.once('error', () => process.exit(1)); s.listen(${p}, '127.0.0.1', () => { s.close(); process.exit(0); });"`,
        { stdio: 'pipe' },
      );
      return p;
    } catch {
      // Port is already occupied, try next port
    }
  }
  return preferredPort;
}

const PORT = resolveAvailablePort(3100);
process.env.E2E_PORT = String(PORT);
const BASE_URL = `http://127.0.0.1:${PORT}`;
const E2E_DB_DIR = path.join(os.tmpdir(), 'tellywatch-e2e');
const E2E_DB_PATH = path.join(E2E_DB_DIR, 'tellywatch-test.db');

export default defineConfig({
  testDir: './tests/e2e',
  snapshotPathTemplate: '{testDir}/snapshots/{testFileName}/{arg}-{projectName}-{platform}{ext}',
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
    // Fresh ephemeral database and isolated config per run; `exec` keeps the server in the managed process tree
    // (built first, then exec'd directly: no cargo wrapper to orphan the binary) so Playwright terminates it when the suite concludes.
    command: `cargo build -p backend --bin tellywatch && rm -rf "${E2E_DB_DIR}" && mkdir -p "${E2E_DB_DIR}/.tellywatch" && printf 'tmdb_api_key = "e2e_dummy_key"\\n' > "${E2E_DB_DIR}/.tellywatch/tellywatch.toml" && exec target/debug/tellywatch --no-browser --parent-pid $PPID`,
    url: `${BASE_URL}/api/v1/health`,
    env: {
      PORT: String(PORT),
      TELLYWATCH_DB_PATH: E2E_DB_PATH,
      HOME: E2E_DB_DIR,
      RUSTUP_HOME: process.env.RUSTUP_HOME ?? path.join(os.homedir(), '.rustup'),
      CARGO_HOME: process.env.CARGO_HOME ?? path.join(os.homedir(), '.cargo'),
      HTTP_PROXY: 'http://127.0.0.1:1',
      HTTPS_PROXY: 'http://127.0.0.1:1',
      NO_PROXY: '127.0.0.1,localhost',
    },
    reuseExistingServer: false,
    timeout: 600_000,
    stdout: 'pipe',
    stderr: 'pipe',
    gracefulShutdown: { signal: 'SIGTERM', timeout: 5_000 },
  },
});
