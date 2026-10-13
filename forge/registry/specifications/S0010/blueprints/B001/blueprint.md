# B001: Playwright E2E & Visual Regression Test Suite

## 1. OBJECTIVE
- INTENT: Satisfies Specification S0010 by provisioning an automated TypeScript Playwright test framework targeting desktop Chromium to compile, boot, and test the Axum + Leptos WASM application in real browser environments with isolated database state, headless server execution, and configurable port binding.
- GOAL: Provide sub-30s browser E2E execution, pixel-level desktop visual regression diffing, zero-disruption headless server execution, and automated CI quality gate enforcement.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The testing architecture introduces a dedicated E2E testing package at the workspace root and headless server execution controls:
- `package.json` & `package-lock.json`: Manages `@playwright/test` and TypeScript devDependencies.
- `playwright.config.ts`: Configures desktop Chromium project (1280x720), snapshot directories, base URL (`http://127.0.0.1:3000` or `http://127.0.0.1:9090`), and automated `webServer` orchestration executing `target/debug/tellywatch --no-browser`.
- `crates/backend/src/main.rs`: Enriched with CLI argument parsing (`--no-browser` / `--headless`) to select `NoopBrowserLauncher` instead of `SystemBrowserLauncher`, plus `PORT` and `TELLYWATCH_DB_PATH` overrides for process and state isolation.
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
    fullyParallel: false,
    workers: 1,
    reporter: 'list',
    use: {
      baseURL,
      trace: 'retain-on-failure',
      viewport: { width: 1280, height: 720 },
    },
    webServer: {
      command: `cargo build -p backend --bin tellywatch && exec target/debug/tellywatch --no-browser`,
      url: `${baseURL}/api/v1/health`,
      reuseExistingServer: false,
      timeout: 600_000,
      env: {
        PORT: port,
        TELLYWATCH_DB_PATH: './target/e2e-test.db',
      },
    },
    projects: [
      { name: 'desktop-chromium', use: { ...devices['Desktop Chrome'] } },
    ],
  });
  ```
- Backend CLI & Environment Configuration Contract:
  - `--no-browser` / `--headless`: CLI flag selecting `NoopBrowserLauncher` to run headlessly without opening the default OS browser.
  - Default (no CLI flag): Binary defaults to `SystemBrowserLauncher`, opening the bound address in the user's default browser.
  - `PORT`: String parsing to socket port (default fallback: `9090`).
  - `TELLYWATCH_DB_PATH`: Filesystem path override for SQLite database file (default fallback: `~/.tellywatch/tellywatch.db`).

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Browser Automation Boundary: Trait/Driver: Chrome DevTools Protocol / Playwright Engine | Real impl: Chromium binary | Test harness: `@playwright/test` runner
- Browser Launcher Boundary: Trait: `BrowserLauncher` (`crates/backend/src/launcher.rs`) | Desktop impl: `SystemBrowserLauncher` | Headless/Test impl: `NoopBrowserLauncher`
- Backend Server Process: Trait/Orchestrator: Node child_process / Playwright `webServer` | Real impl: `target/debug/tellywatch --no-browser` | Test environment: Isolated SQLite DB via `TELLYWATCH_DB_PATH`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- **Application Shell Mounting:**
  - Parent Mount File: `crates/frontend/src/lib.rs` and `crates/frontend/src/components/mod.rs`
  - Mount Point / Shell: HTML body root `<body>` containing `<div class="app-shell">`
  - Route / Command: `GET /` and `GET /#settings`
  - Call-Chain Trace: `playwright page.goto('http://127.0.0.1:3000') -> Axum static handler (crates/backend/src/main.rs) -> index.html -> wasm bootstrap -> App component (crates/frontend/src/components/mod.rs) -> DOM element .app-shell mounted`
  - Event / Trigger: Playwright test execution command `npx playwright test`
- **Headless CLI Command & Launcher Mounting:**
  - Parent Mount File: `crates/backend/src/main.rs`
  - Mount Point / Shell: Binary entrypoint `main()` / argument resolution in `crates/backend/src/main.rs`
  - Route / Command: `tellywatch --no-browser` / `tellywatch --headless`
  - Call-Chain Trace: `CLI Execution (tellywatch --no-browser) -> main.rs argument parser -> NoopBrowserLauncher instantiation -> run_app_with_launcher -> Axum HTTP listener bound (zero OS browser spawn)`
  - Event / Trigger: User executes `tellywatch --no-browser` or Playwright `webServer` launches application
- **Quality Gate Integration:**
  - Parent Mount File: `forge/registry/manifest.json`
  - Mount Point / Shell: `config.gates.e2e`
  - Route / Command: `npx playwright test`
  - Call-Chain Trace: `Auditor quality gate runner -> manifest.json config.gates.e2e -> npx playwright test -> Playwright Runner`
  - Event / Trigger: CI pipeline or Forge audit verification pulse

### 2.5 Hyrum's Law Awareness
- Screenshot comparisons can be sensitive to anti-aliasing variations across OS platforms. Baseline snapshots MUST define explicit perceptual thresholds (e.g. `maxDiffPixelRatio: 0.05`) to prevent false positives across Linux CI and macOS developer machines.
- Default execution of `tellywatch` without flags continues to launch the browser for desktop users; `--no-browser` is purely additive and preserves existing behavior.

### 2.6 External Dependencies (RE-35)
- `@playwright/test`: Official Microsoft Playwright testing runner.
- `typescript`, `@types/node`: Node devDependencies for type safety.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Slow WASM Compilation]: GIVEN the Rust server requires initial compilation WHEN Playwright boots the server THEN `webServer.timeout` waits up to 600 seconds before failing.
- [Element Interactivity Timing]: GIVEN a modal toggle button is clicked WHEN WASM event listeners are binding THEN Playwright's actionability checks wait for element stability before clicking.
- [Desktop Window Resizing]: GIVEN viewport is set to 1280x720 WHEN the dashboard renders THEN grid cards fit comfortably across columns without clipping.
- [Ephemeral Database Isolation]: GIVEN an E2E test run begins WHEN `TELLYWATCH_DB_PATH` is passed THEN the server initializes an isolated test database without modifying user home directory data.
- [Headless CLI Flag Launch]: GIVEN `--no-browser` passed via CLI arguments WHEN `tellywatch` boots THEN it SHALL use `NoopBrowserLauncher` and spawn zero OS desktop browser tabs.
- [Alias Headless Flag Launch]: GIVEN `--headless` passed via CLI arguments WHEN `tellywatch` boots THEN it SHALL use `NoopBrowserLauncher` and spawn zero OS desktop browser tabs.
- [Default Desktop Launch]: GIVEN zero CLI flags passed WHEN `tellywatch` boots THEN it SHALL default to `SystemBrowserLauncher` and open the system browser.
- [Playwright WebServer Headless Execution]: GIVEN `playwright.config.ts` executes `tellywatch --no-browser` WHEN `npx playwright test` runs THEN tests pass with zero disruption to the user's active desktop browser.

### 3.2 Provable Properties (Invariants)
- P-1 (Process Teardown Invariant): On test completion (success or failure), the background Axum server process MUST be terminated.
- P-2 (Snapshot Determinism Invariant): Visual snapshots taken under fixed desktop viewport dimensions MUST produce deterministic pixel baselines.
- P-3 (Data Isolation Invariant): E2E execution MUST NOT mutate or overwrite the production database at `~/.tellywatch/tellywatch.db`.
- P-4 (Headless Invariant): Executing with `--no-browser` MUST NOT invoke `webbrowser::open` or spawn any OS desktop browser process.

## 4. SUCCESS CRITERIA
- `package.json` and `playwright.config.ts` are established at workspace root targeting Desktop Chrome.
- Baseline visual regression tests pass with screenshot diff assertions.
- `tellywatch --no-browser` and `tellywatch --headless` run the backend without opening the system browser.
- `npx playwright test` boots the local server headlessly and exits with code 0 without launching tabs in the user's active browser.
- Manifest `config.gates` includes an active `e2e` command passing with exit code 0.
