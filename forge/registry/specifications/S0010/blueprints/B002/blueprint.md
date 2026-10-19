# B002: Orphan-Safe Test Server Lifecycle & Port Range Isolation

## 1. OBJECTIVE
- INTENT: Provide deterministic test server isolation and lifecycle safety in Playwright E2E execution, satisfying Specification S0010.
- GOAL: Eliminate port collisions with local development tools (Forge and Furnace on port 3000) by rebasing test server ports to the 3100–3200 range, and guarantee that background `tellywatch` test server instances terminate automatically when the test runner process exits.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint resolves test runner leakage and port contention through two focused enhancements:
- Test Port Range Rebase (`playwright.config.ts`): Shifts `resolveAvailablePort` base port from `3000` to `3100` (range 3100–3200), strictly avoiding collisions with Furnace/Forge default port 3000.
- Parent Process Liveness Watcher (`crates/backend/src/launcher.rs`, `crates/backend/src/main.rs`): Adds a `--parent-pid <PID>` CLI option to the `tellywatch` binary. When launched by Playwright with `--parent-pid`, a lightweight background task periodically verifies that the parent PID is still alive. If the parent dies (e.g. from runner timeout, SIGINT, or crash), the server initiates immediate graceful shutdown.

### 2.2 Interface Contracts (RE-29)
- CLI Flag:
  - `--parent-pid <PID>`: Numeric process ID of the parent process. Optional; when absent, server operates normally without parent monitoring.
- Watcher Function:
  - `pub fn spawn_parent_death_watcher(parent_pid: u32, interval: std::time::Duration) -> tokio::task::JoinHandle<()>`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- OS Process Liveness I/O: Trait: `ProcessLivenessChecker` | Real impl: `crates/backend/src/launcher.rs` (using `libc::kill(pid, 0) == 0` on Unix) | Test double: `crates/backend/tests/mock_liveness.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Test Server CLI Launch:
  - Parent Mount File: `crates/backend/src/main.rs`
  - Mount Point / Shell: CLI argument parser in `run_main_app_with_args`
  - Route / Command: `--parent-pid <PID>`
  - Call-Chain Trace: `Playwright webServer command -> target/debug/tellywatch --no-browser --parent-pid $PPID -> run_main_app_with_args -> spawn_parent_death_watcher -> tokio::select! shutdown_signal`
  - Event / Trigger: Playwright test execution starts test web server.
  - Visual Mock Reference: N/A (headless backend process)

### 2.5 Hyrum's Law Awareness
- Port 3000 is conventionally used by web dev servers and Forge/Furnace tools. Allocating E2E testing to 3100+ ensures zero cross-process port interference.
- On Unix, checking PID liveness via `kill(pid, 0)` returns 0 if alive, and `ESRCH` if the process has exited.

### 2.6 External Dependencies (RE-35)
- Standard library and existing workspace `libc` (already present in `Cargo.lock` at v0.2.189). No new dependencies.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Port Range Isolation]: GIVEN a system running Furnace on port 3000, WHEN Playwright tests execute, THEN the test server SHALL bind to port 3100 or higher without colliding with port 3000.
- [Orphan Process Termination]: GIVEN a test server started with `--parent-pid`, WHEN the parent process terminates abruptly, THEN the test server SHALL detect parent absence and exit cleanly within two seconds.
- [Normal Execution Without Parent Flag]: GIVEN a user running `tellywatch` without `--parent-pid`, WHEN started, THEN the server SHALL run indefinitely until explicit SIGINT or SIGTERM.

### 3.2 Provable Properties (Invariants)
- P-1 (Port Non-Contention): Playwright test executions SHALL never bind to port 3000.
- P-2 (Zero Orphan Guarantee): Any test server launched with `--parent-pid` SHALL exit when its parent process ceases to exist.

## 4. SUCCESS CRITERIA
- Playwright E2E suite executes against port 3100+ without port 3000 collisions.
- No orphan `tellywatch` processes remain after abrupt test cancellations.
- All quality gates pass cleanly.
