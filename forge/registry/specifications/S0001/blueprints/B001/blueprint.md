# B001: Foundation Architecture & Standalone Application Scaffolding

## 1. OBJECTIVE
- INTENT: Satisfy Specification S0001 by establishing the multi-crate Cargo workspace structure (`shared`, `engine`, `frontend`, `backend`), defining async SQLite database traits, crafting the Leptos WASM UI shell with Midnight theme, embedding WASM and brand image assets into the standalone Axum server binary, and integrating brand assets (logo, favicon) and UK TV Tracker layout polish.
- GOAL: A single binary `warpstream` that initializes SQLite WAL storage at `~/.warpstream/warpstream.db`, launches Axum server on `127.0.0.1:9090` in < 500ms, serves Leptos Web UI with brand logo, navigation shell, zero-data welcome hero, and favicon, and responds to `/api/v1/health` in < 5ms.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The system is structured as a Rust Cargo workspace containing four dedicated crates to maintain strict separation of concerns (RE-31):
- `crates/shared`: Common Data Transfer Objects (DTOs), API models (`HealthResponse`, `HealthStatus`), and error types. Zero side effects.
- `crates/engine`: Pure Core database domain logic, migration execution, and `StorageEngine` trait definitions. SQLite WAL initialization and pool management.
- `crates/frontend`: Leptos WASM Web UI frontend shell rendering Midnight theme layout (`#121212` background, `#e50914` Netflix Red accent) with Header (brand logo `docs/assets/warpstream-logo.png`, UK TV Tracker tagline, search placeholder, navigation tabs `Discover`, `Schedule`, `Watchlist`, `Settings`), favicon linkage (`docs/assets/warpstream-icon.png`), Main Container (cinematic zero-data welcome hero), and Sync Status Footer.
- `crates/backend`: Axum HTTP REST server, embedded asset router (`rust-embed`), `BrowserLauncher` trait, port collision handling, and CLI entrypoint binary `warpstream`.

### 2.2 Interface Contracts (RE-29)
- `shared::models::HealthResponse`:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
  pub struct HealthResponse {
      pub status: String,
      pub database: String,
      pub version: String,
      pub uptime_seconds: u64,
  }
  ```
- `engine::traits::StorageEngine`:
  ```rust
  #[async_trait]
  pub trait StorageEngine: Send + Sync {
      async fn initialize(&self) -> Result<(), EngineError>;
      async fn check_health(&self) -> Result<DbStatus, EngineError>;
  }
  ```
- `backend::launcher::BrowserLauncher`:
  ```rust
  pub trait BrowserLauncher: Send + Sync {
      fn open_url(&self, url: &str) -> Result<(), LauncherError>;
  }
  ```

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database Storage I/O: Trait: `StorageEngine` | Real impl: `crates/engine/src/sqlite.rs` (`SqliteEngine`) | Test double: `crates/engine/src/mock.rs` (`MockStorageEngine`)
- System Browser Launch I/O: Trait: `BrowserLauncher` | Real impl: `crates/backend/src/launcher.rs` (`SystemBrowserLauncher`) | Test double: `crates/backend/src/launcher.rs` (`NoopBrowserLauncher`)

### 2.4 Hyrum's Law Awareness
- Database File Path: `~/.warpstream/warpstream.db` is an internal default; downstream code MUST NOT parse file paths directly but MUST interact through `StorageEngine`.
- Health API JSON Schema: Internal metric fields may expand in future specifications; consumers MUST ignore unknown JSON fields.
- Static Asset Paths: Asset names in `dist/` are resolved via `rust-embed`; client code MUST reference canonical relative URLs (`/warpstream-logo.png`, `/warpstream-icon.png`).

### 2.5 External Dependencies (RE-35)
- `tokio` (1.40+): Standard async runtime for Axum HTTP backend and SQLite connection pool.
- `axum` (0.8+): Lightweight Rust HTTP framework for REST API endpoints and asset routing.
- `leptos` (0.8+): WASM Web UI framework for client-side frontend rendering.
- `sqlx` (0.8+): Pure-Rust async SQLite driver with WAL support and embedded migrations.
- `rust-embed` (8.11): Compile-time embedding of static WASM, CSS, and brand image assets into executable memory.
- `tracing` / `tracing-subscriber`: Structured logging and diagnostic traces.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [First Run Database Provisioning]: GIVEN no existing `~/.warpstream/` directory, WHEN running `warpstream`, THEN the engine SHALL automatically create the directory, initialize `warpstream.db`, and run initial migrations.
- [Occupied Port Fallback]: GIVEN port 9090 is occupied by another process, WHEN running `warpstream`, THEN the application SHALL exit cleanly with exit code > 0 and log a diagnostic error.
- [Health Check API Verification]: GIVEN a running Axum backend, WHEN querying `GET /api/v1/health`, THEN the API SHALL respond with HTTP 200 and JSON payload `{"status":"ok","database":"connected"}` in < 5ms.
- [Static WASM Asset Serving]: GIVEN a web browser requesting `http://127.0.0.1:9090/`, WHEN Axum processes the request, THEN it SHALL serve `index.html` and static Leptos WASM assets from embedded executable memory.
- [Brand Asset Delivery]: GIVEN a web browser requesting brand assets, WHEN querying `GET /warpstream-logo.png` or `GET /warpstream-icon.png`, THEN Axum SHALL return HTTP 200 with `image/png` content-type.
- [Zero-Data UI Shell Rendering]: GIVEN loaded Leptos WASM application, WHEN mounted in DOM, THEN it renders the Midnight header with brand logo, navigation tabs, UK TV tracker tagline, and zero-data welcome hero.

### 3.2 Provable Properties (Invariants)
- P-1 (Single Binary Self-Containment): Running the compiled `warpstream` executable SHALL NOT require external Node.js, npm, or static file directory dependencies.
- P-2 (Port Listening Invariant): The backend HTTP listener SHALL bind strictly to local loopback interface `127.0.0.1` to prevent unauthorized remote network exposure.
- P-3 (Brand Asset Self-Containment): Logo and icon PNG assets SHALL be embedded into the standalone binary and served without external CDN or asset server dependencies.

## 4. SUCCESS CRITERIA
- Cargo workspace compiles cleanly with zero warnings (`cargo clippy --all-targets -- -D warnings`).
- Executable `warpstream` starts up in < 500ms and responds to `/api/v1/health` in < 5ms.
- Leptos UI shell with Midnight theme renders cleanly at `http://127.0.0.1:9090` displaying brand logo, navigation bar, and zero-data welcome hero.
- Automated test suite achieves > 90% line coverage and all style checks (`cargo fmt --check`) pass.
