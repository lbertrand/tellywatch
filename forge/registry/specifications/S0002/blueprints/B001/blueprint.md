# B001: First-Run Onboarding Modal & TMDB API Key Configuration

## 1. OBJECTIVE
- INTENT: Implement TMDB API key validation, local configuration storage (`~/.warpstream/warpstream.toml`), backend REST endpoints, and the frontend Leptos onboarding modal to satisfy S0002.
- GOAL: The user can enter a TMDB API key on first launch, which is validated and persisted, seamlessly transitioning to the main dashboard.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The logic maps to our `shared`, `engine`, `backend`, and `frontend` crate structure (RE-31):
- `crates/shared`: Common Data Transfer Objects (`ConfigResponse`, `TmdbKeyRequest`). Zero side effects.
- `crates/engine`: Implements `ConfigStore` trait for TOML persistence and `TmdbValidator` trait for HTTP validation.
- `crates/backend`: Axum REST endpoints (`/api/v1/config`) for reading and writing configuration.
- `crates/frontend`: Leptos `OnboardingModal` component overlaying the app shell and blocking dashboard interaction until a valid key is configured.

### 2.2 Interface Contracts (RE-29)
- `shared::models::ConfigResponse`:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
  pub struct ConfigResponse {
      pub is_configured: bool,
  }
  ```
- `shared::models::TmdbKeyRequest`:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
  pub struct TmdbKeyRequest {
      pub api_key: String,
  }
  ```
- `engine::traits::ConfigStore`:
  ```rust
  #[async_trait]
  pub trait ConfigStore: Send + Sync {
      async fn get_tmdb_api_key(&self) -> Result<Option<String>, ConfigError>;
      async fn set_tmdb_api_key(&self, key: &str) -> Result<(), ConfigError>;
  }
  ```
- `engine::traits::TmdbValidator`:
  ```rust
  #[async_trait]
  pub trait TmdbValidator: Send + Sync {
      async fn validate_key(&self, key: &str) -> Result<bool, ValidatorError>;
  }
  ```

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Configuration Persistence I/O: Trait: `ConfigStore` | Real impl: `crates/engine/src/config/fs.rs` (`FsConfigStore`) | Test double: `crates/engine/src/config/mock.rs` (`MockConfigStore`)
- TMDB API Network I/O: Trait: `TmdbValidator` | Real impl: `crates/engine/src/tmdb/client.rs` (`TmdbClient`) | Test double: `crates/engine/src/tmdb/mock.rs` (`MockTmdbValidator`)

### 2.4 Hyrum's Law Awareness
- Configuration persistence path `~/.warpstream/warpstream.toml` is an internal default; downstream code MUST interact through `ConfigStore`.
- TMDB API validation relies on `/3/authentication` endpoint structure.

### 2.5 External Dependencies (RE-35)
- `reqwest`: Standard async HTTP client for TMDB API validation.
- `toml`: For parsing and serializing `warpstream.toml`.
- `serde` / `serde_json`: For serialization and deserialization of API models.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Invalid Key Rejection]: GIVEN a mocked `TmdbValidator` returning false, WHEN the Axum POST endpoint receives the key, THEN the endpoint returns 400 Bad Request and the key is NOT saved to `ConfigStore`.
- [Network Failure Resiliency]: GIVEN a network timeout during validation, WHEN the user submits the key, THEN the UI shows a graceful timeout error without logging the key.
- [First-Launch Modal Display]: GIVEN no API key in `warpstream.toml`, WHEN the browser opens `http://127.0.0.1:9090`, THEN the onboarding modal SHALL be rendered over the dashboard UI shell.

### 3.2 Provable Properties (Invariants)
- P-1 (Key Persistence Check): The `ConfigStore` SHALL accurately mirror the persisted state (read after write yields the same value).
- P-2 (No Secret Logging): `TmdbValidator` errors SHALL NOT include the submitted API key string.

## 4. SUCCESS CRITERIA
- Shared DTOs exist in `crates/shared`.
- `ConfigStore` reads/writes TOML in `crates/engine`.
- `TmdbValidator` validates a key against TMDB in `crates/engine`.
- Axum config endpoints are exposed in `crates/backend`.
- Leptos modal blocks UI until configured in `crates/frontend`.
