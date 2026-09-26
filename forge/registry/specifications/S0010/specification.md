# S0010: Playwright E2E & Visual Regression Test Suite

## 1. STATEMENT OF INTENT
- INTENT: Introduce a TypeScript Playwright end-to-end and visual regression testing harness targeting desktop Chromium to verify WASM hydration, real browser event dispatching, and pixel-level UI stability.
- SCOPE: `package.json`, `playwright.config.ts`, `tests/e2e/`, `manifest.json` quality gates, and automated Axum + Leptos server test orchestration.
- GOAL: Provide automated desktop browser regression testing with screenshot baseline diffing and sub-30s local E2E feedback loops.
- CLOSED LOOP (RE-79): Test Trigger -> Automated Server Startup -> Headless Chromium Navigation -> WASM Hydration & User Interaction -> Visual Snapshot Diffing & Assertion -> HTML Report & Artifact Generation.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The system SHALL execute end-to-end tests against real headless Chromium browser engines using `@playwright/test`.
- Event-driven: WHEN the test runner starts, the test harness SHALL automatically launch the Axum backend server and wait for readiness at `http://127.0.0.1:3000`.
- Ubiquitous: The test suite SHALL verify complete Leptos WASM DOM hydration before initiating user interactions.
- Ubiquitous: The test harness SHALL perform visual regression assertions by comparing desktop viewport screenshots against baseline reference snapshots.
- Unwanted: IF an interactive test or visual comparison deviates beyond tolerance, the test runner SHALL record failure traces and generate visual diff artifacts.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN tests are invoked via `npx playwright test`, the harness SHALL provision an ephemeral SQLite test database and boot the server.
- State-driven: WHILE tests are executing, the harness SHALL capture execution traces, console messages, and network waterfall logs.
- Event-driven: WHEN all test scenarios finish, the harness SHALL cleanly shut down the background server process and release network ports.
- Unwanted: IF the server fails to start or crashes during execution, the harness SHALL output the server stderr and abort with a non-zero exit code.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The test runner SHALL present interactive results and visual diffs through Playwright's HTML test report.
- State-driven: WHILE running in CI or headless CLI mode, the runner SHALL output structured terminal progress per test file.
- Event-driven: WHEN a visual assertion fails, the reporter SHALL present a side-by-side view of expected, actual, and pixel diff images.
- Unwanted: IF browser dependencies are missing, the runner SHALL display an actionable message prompting `npx playwright install`.

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): Engineer or CI agent invokes `npx playwright test`.
2. Step 2 (Server Orchestration): Playwright launches the backend server and confirms health at `http://127.0.0.1:3000`.
3. Step 3 (Execution): Headless Chromium navigates to `http://127.0.0.1:3000`, waits for WASM mount, and verifies Header and Midnight theme rendering on desktop.
4. Step 4 (Interaction): Headless browser opens the Settings modal, toggles provider subscriptions, and asserts responsive DOM changes.
5. Step 5 (Visual Verification): The suite captures full-page snapshots, validates pixel stability against baselines, and reports 100% pass rate.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- WASM Hydration Delay: GIVEN a cold browser launch WHEN WASM bytecode downloads and mounts THEN Playwright locators auto-wait for root DOM readiness before clicking elements.
- Server Boot Timeout: GIVEN the Rust server compilation takes longer than normal WHEN Playwright waits for port 3000 THEN the harness respects a configurable launch timeout.
- Clean Database Isolation: GIVEN multiple test runs execute in sequence WHEN tests start THEN each run utilizes an isolated ephemeral SQLite database path.

### 3.2 Provable Properties (Invariants)
- P-1 (Process Teardown Invariant): On test completion (success or failure), the background Axum server process MUST be terminated.
- P-2 (Snapshot Determinism Invariant): Visual snapshots taken under fixed desktop viewport dimensions MUST produce deterministic pixel baselines.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Mobile device emulation or mobile-specific viewport testing.
- Non-Goal: Replacing Rust unit or integration tests (`cargo test`).
- Non-Goal: Testing cloud-hosted staging environments.

### 4.2 Technical Constraints (RE-35)
- Standard Node.js LTS, `@playwright/test`, and `@types/node`. No heavy external dependencies.

### 4.3 Architectural Rationale
- Selected Approach: Focused desktop Chromium `@playwright/test` with automated `webServer` block orchestration.
- Alternatives Considered: Multi-device matrix including mobile (rejected as unnecessary scope).
- Expected Consequences: Requires Node.js in developer and CI environments.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- `npx playwright test` boots the local server, runs desktop visual and interactive tests, and exits with code 0.
- `manifest.json` configures an `e2e` quality gate.
