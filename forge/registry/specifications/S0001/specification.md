# S0001: Foundation Architecture & Standalone Application Scaffolding

## 1. STATEMENT OF INTENT
- INTENT: Establish the end-to-end Rust workspace foundation, Axum HTTP backend, embedded SQLite engine, and Leptos WASM Web UI single-binary execution shell.
- SCOPE: Cargo workspace setup (`engine`, `backend`, `frontend`, `shared`), SQLite WAL initialization (`~/.warpstream/warpstream.db`), Axum server (`127.0.0.1:9090`), embedded static asset serving (`rust-embed`), and initial Leptos Midnight theme dashboard UI shell.
- GOAL: Provide a fully verifiable, zero-dependency standalone executable (`warpstream`) that compiles cleanly, starts in < 500ms, and serves the Leptos Web UI shell in the browser.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Cargo Workspace & Single Binary Architecture
- Ubiquitous: The build system SHALL structure the codebase as a modular Rust Cargo workspace containing `engine` (DB & models), `backend` (Axum server), `frontend` (Leptos WASM), and `shared` (common DTOs).
- Event-driven: WHEN the binary `warpstream` is executed, the backend SHALL initialize the SQLite database at `~/.warpstream/warpstream.db`, start the Axum HTTP server on port 9090, and attempt to open the default web browser to `http://127.0.0.1:9090`.
- State-driven: WHILE serving web requests, Axum SHALL render static WebAssembly assets (`.wasm`) and CSS directly from embedded executable memory via `rust-embed`.
- Unwanted: IF port 9090 is occupied by another process, the server SHALL log an error via `tracing`, report a clear exit message, and avoid silent failure or panic.

### 2.2 UI Shell & Health API
- Ubiquitous: The frontend SHALL render a responsive Midnight theme layout (`#121212` background, Netflix Red accent `#e50914`) displaying navigation header, main content container, and sync status footer.
- Event-driven: WHEN a client queries `GET /api/v1/health`, the backend REST API SHALL return HTTP 200 JSON indicating database connectivity, workspace version, and system uptime.
- Unwanted: IF database creation or schema migration fails on launch, the backend SHALL return an error response on `/api/v1/health` and log the diagnostic trace.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [First Run Database Provisioning]: GIVEN no existing `~/.warpstream/` directory, WHEN running `warpstream`, THEN the engine SHALL automatically create the directory, initialize `warpstream.db`, and run initial migrations.
- [Occupied Port Fallback]: GIVEN port 9090 in use, WHEN running `warpstream`, THEN the application SHALL exit cleanly with exit code > 0 and display a helpful user error message.
- [Health Check API Verification]: GIVEN running Axum backend, WHEN querying `GET /api/v1/health`, THEN the API SHALL respond with `{"status":"ok","database":"connected"}` in < 5 milliseconds.

### 3.2 Provable Properties (Invariants)
- P-1 (Single Binary Self-Containment): Running the compiled `warpstream` executable SHALL NOT require external Node.js, npm, or static file directory dependencies.
- P-2 (Port Listening Invariant): The backend HTTP listener SHALL bind strictly to local loopback interface `127.0.0.1` to prevent unauthorized remote network exposure.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Third-party API calls, show tracking, search queries, or user settings (deferred to S0002+).

### 4.2 Technical Constraints (RE-35)
- `tokio` 1.40+ / `axum` 0.8+: Async backend runtime.
- `leptos` 0.8+ / `gloo-net`: WASM Web UI framework and fetch client.
- `rust-embed` 8.11: Static WASM asset embedding into Rust binary.
- `sqlx` 0.8+ / `rusqlite`: Async SQLite database engine.

### 4.3 Architectural Rationale
- Selected Approach: Modular Cargo workspace with `rust-embed` single-binary distribution.
- Alternatives Considered: Separate web server and static file directory (discarded due to complex installation and missing single-binary UX).
- Expected Consequences: Binary size increases by ~5-10MB due to embedded WASM and CSS assets.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Executable builds cleanly via `cargo build`.
- `warpstream` launches server in < 500ms and responds to `/api/v1/health` in < 5ms.
- Leptos Midnight UI shell renders correctly in browser at `http://127.0.0.1:9090`.
- All quality gates (`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`) pass cleanly.
