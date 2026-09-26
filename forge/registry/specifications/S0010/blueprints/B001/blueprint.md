# B001: Playwright E2E & Visual Regression Test Suite

## 1. OBJECTIVE
- INTENT: Satisfies Specification S0010 by provisioning an automated TypeScript Playwright test framework capable of compiling, booting, and testing the Axum + Leptos WASM application in real browser environments.
- GOAL: Provide sub-30s browser E2E execution, pixel-level visual regression diffing, and automated CI quality gate enforcement.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The testing architecture introduces a dedicated E2E testing package at the workspace root:
- `package.json` & `package-lock.json`: Manages `@playwright/test` and TypeScript devDependencies.
- `playwright.config.ts`: Configures browser projects (Chromium desktop, Mobile viewports), snapshot directories, base URL (`http://127.0.0.1:3000`), and the automated `webServer` orchestration block.
- `tests/e2e/fixtures/`: Ephemeral test database setup and server lifecycle utilities.
- `tests/e2e/visual/`: Visual regression tests comparing UI snapshots against baselines (`tests/e2e/snapshots/`).
- `tests/e2e/interactive/`: User journey tests verifying WASM hydration, modal controls, and tab navigation.
- `manifest.json`: Houses the `e2e` quality gate (`npx playwright test`).

### 2.2 Interface Contracts (RE-29)
- Configuration Interface (`playwright.config.ts`):
  ```typescript
  import { defineConfig, devices } from '@playwright/test';

  export default defineConfig({
    testDir: './tests/e2e',
    fullyParallel: true,
    reporter: 'html',
    use: {
      baseURL: 'http://127.0.0.1:3000',
      trace: 'on-first-retry',
      screenshot: 'only-on-failure',
    },
    webServer: {
      command: 'cargo run -p backend',
      url: 'http://127.0.0.1:3000',
      reuseExistingServer: !process.env.CI,
      timeout: 120_000,
    },
    projects: [
      { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
      { name: 'mobile', use: { ...devices['Pixel 5'] } },
    ],
  });
  ```

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Browser Automation Boundary: Trait/Driver: Chrome DevTools Protocol / Playwright Engine | Real impl: Chromium / WebKit binaries | Test harness: `@playwright/test` runner
- Backend Server Process: Trait/Orchestrator: Node child_process / Playwright `webServer` | Real impl: `cargo run -p backend` binary | Test environment: Isolated SQLite DB via `DATABASE_URL` env var

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- **Application Shell Mounting:**
  - Parent Mount File: `crates/frontend/src/app.rs`
  - Mount Point / Shell: HTML body root `<div id="app">`
  - Route / Command: `GET /` and `GET /#/settings`
  - Call-Chain Trace: `playwright page.goto('http://127.0.0.1:3000') -> Axum static handler (crates/backend/src/main.rs) -> index.html -> wasm bootstrap -> App component (crates/frontend/src/app.rs) -> DOM element mounted`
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
- Responsive Viewport Shift: GIVEN viewport switches to mobile dimensions WHEN the navigation bar renders THEN the desktop menu collapses into responsive layout without overflow.

### 3.2 Provable Properties (Invariants)
- P-1 (Zero Flake Invariant): Visual assertions MUST use tolerance thresholds (`maxDiffPixelRatio <= 0.05`) to prevent font-rendering micro-flakiness across environments.
- P-2 (Port Cleanliness Invariant): Playwright MUST not leave orphaned background server processes bound to port 3000 upon exit.

## 4. SUCCESS CRITERIA
- `package.json` and `playwright.config.ts` are established at workspace root.
- Baseline visual regression tests pass with screenshot diff assertions.
- Manifest `config.gates` includes an active `e2e` command passing with exit code 0.
