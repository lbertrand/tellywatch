# B001: Playwright E2E & Visual Regression Test Suite

## 1. OBJECTIVE
- INTENT: Satisfies Specification S0010 by provisioning an automated TypeScript Playwright test framework targeting desktop Chromium to compile, boot, and test the Axum + Leptos WASM application in real browser environments with isolated database state and configurable port binding.
- GOAL: Provide sub-30s browser E2E execution, pixel-level desktop visual regression diffing, and automated CI quality gate enforcement.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The testing architecture introduces a dedicated E2E testing package at the workspace root:
- `package.json` & `package-lock.json`: Manages `@playwright/test` and TypeScript devDependencies.
- `playwright.config.ts`: Configures desktop Chromium project (1280x720), snapshot directories, base URL (`http://127.0.0.1:3000` or `http://127.0.0.1:9090`), and automated `webServer` orchestration.
- `crates/backend/src/main.rs`: Enriched with `TELLYWATCH_PORT` / `PORT` and `TELLYWATCH_DB_PATH` environment variable overrides to ensure process isolation and non-destructive test execution.
- `tests/e2e/fixtures/`: Ephemeral test database setup and server lifecycle utilities.
- `tests/e2e/visual/`: Visual regression tests comparing desktop UI snapshots against baselines (`tests/e2e/snapshots/`).
- `tests/e2e/interactive/`: User journey tests verifying WASM hydration, modal controls, and tab navigation.
- `manifest.json`: Houses the `e2e` quality gate (`npx playwright test`).

### 2.2 Interface Contracts (RE-29)
- Configuration Interface (`playwright.config.ts`):
  ```typescript
  import { defineConfig, devices } from '@playwright/test';

  const port = process.env.PORT || '3000';
  const baseURL = `http://127.0.0.1:${port}`;

  export default defineConfig({
    testDir: './tests/e2e',
    fullyParallel: true,
    reporter: 'html',
    use: {
      baseURL,
      trace: 'on-first-retry',
      screenshot: 'only-on-failure',
      viewport: { width: 1280, height: 720 },
    },
    webServer: {
      command: `cargo run -p backend --bin tellywatch`,
      url: `${baseURL}/api/v1/health`,
      reuseExistingServer: !process.env.CI,
      timeout: 120_000,
      env: {
        PORT: port,
        TELLYWATCH_DB_PATH: './target/e2e-test.db',
      },
    },
    projects: [
      { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    ],
  });
  ```
- Backend Environment Configuration Contract:
  - `TELLYWATCH_PORT` or `PORT`: String parsing to `u16` socket port (default fallback: `9090`).
  - `TELLYWATCH_DB_PATH`: Filesystem path override for SQLite database file (default fallback: `~/.tellywatch/tellywatch.db`).

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Browser Automation Boundary: Trait/Driver: Chrome DevTools Protocol / Playwright Engine | Real impl: Chromium binary | Test harness: `@playwright/test` runner
- Backend Server Process: Trait/Orchestrator: Node child_process / Playwright `webServer` | Real impl: `cargo run -p backend --bin tellywatch` | Test environment: Isolated SQLite DB via `TELLYWATCH_DB_PATH`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- **Application Shell Mounting:**
  - Parent Mount File: `crates/frontend/src/lib.rs` and `crates/frontend/src/components/mod.rs`
  - Mount Point / Shell: HTML body root `<body>` containing `<div class="midnight-app">`
  - Route / Command: `GET /` and `GET /#/settings`
  - Call-Chain Trace: `playwright page.goto('http://127.0.0.1:3000') -> Axum static handler (crates/backend/src/main.rs) -> index.html -> wasm bootstrap -> App component (crates/frontend/src/lib.rs) -> DOM element .midnight-app mounted`
  - Event / Trigger: Playwright test execution command `npx playwright test`
- **Quality Gate Integration:**
  - Parent Mount File: `forge/registry/manifest.json`
  - Mount Point / Shell: `config.gates.e2e`
  - Route / Command: `npx playwright test`
  - Call-Chain Trace: `Auditor quality gate runner -> manifest.json config.gates.e2e -> npx playwright test -> Playwright Runner`
  - Event / Trigger: CI pipeline or Forge audit verification pulse

### 2.5 Hyrum's Law Awareness
- Screenshot comparisons can be sensitive to anti-aliasing variations across OS platforms. Baseline snapshots MUST define explicit perceptual thresholds (e.g. `maxDiffPixelRatio: 0.05`) to prevent false positives across Linux CI and macOS developer machines.

### 2.6 External Dependencies (RE-35)
- `@playwright/test`: Official Microsoft Playwright testing runner.
- `typescript`, `@types/node`: Node devDependencies for type safety.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Slow WASM Compilation: GIVEN the Rust server requires initial compilation WHEN Playwright boots the server THEN `webServer.timeout` waits up to 120 seconds before failing.
- Element Interactivity Timing: GIVEN a modal toggle button is clicked WHEN WASM event listeners are binding THEN Playwright's actionability checks wait for element stability before clicking.
- Desktop Window Resizing: GIVEN viewport is set to 1280x720 WHEN the dashboard renders THEN grid cards fit comfortably across columns without clipping.
- Ephemeral Database Isolation: GIVEN an E2E test run begins WHEN `TELLYWATCH_DB_PATH` is passed THEN the server initializes an isolated test database without modifying user home directory data.

### 3.2 Provable Properties (Invariants)
- P-1 (Zero Flake Invariant): Visual assertions MUST use tolerance thresholds (`maxDiffPixelRatio <= 0.05`) to prevent font-rendering micro-flakiness across environments.
- P-2 (Port Cleanliness Invariant): Playwright MUST not leave orphaned background server processes bound to port 3000 upon exit.
- P-3 (Data Isolation Invariant): E2E execution MUST NOT mutate or overwrite the production database at `~/.tellywatch/tellywatch.db`.

## 4. SUCCESS CRITERIA
- `package.json` and `playwright.config.ts` are established at workspace root targeting Desktop Chrome.
- Baseline visual regression tests pass with screenshot diff assertions.
- Manifest `config.gates` includes an active `e2e` command passing with exit code 0.
