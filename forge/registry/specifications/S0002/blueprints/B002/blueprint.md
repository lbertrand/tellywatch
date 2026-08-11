# B002: First-Run Onboarding Modal & TMDB API Key Configuration

## 1. OBJECTIVE
- INTENT: Implement TMDB API key validation, local configuration storage (`~/.warpstream/warpstream.toml`), backend REST endpoints, and the frontend Leptos onboarding modal to satisfy S0002.
- GOAL: The user can enter a TMDB API key on first launch, which is validated and persisted, seamlessly transitioning to the main dashboard.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The logic is decomposed into a Pure Core (traits for config storage and validation) and an Effectful Shell (HTTP validation via `reqwest` and filesystem via `toml`). A set of Axum endpoints connects the frontend modal to this core logic. The frontend uses Leptos to show a blocking modal if the key is missing.

### 2.2 Interface Contracts (RE-29)
- `ConfigStore`: `async fn get_tmdb_api_key(&self) -> Result<Option<String>, ConfigError>` and `async fn set_tmdb_api_key(&self, key: &str) -> Result<(), ConfigError>`.
- `TmdbValidator`: `async fn validate_key(&self, key: &str) -> Result<bool, ValidatorError>`.

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Filesystem (Config): Trait: `ConfigStore` | Real impl: `warpstream-core/src/shell/fs_config.rs` | Test double: `MockConfigStore`
- Network (TMDB API): Trait: `TmdbValidator` | Real impl: `warpstream-core/src/shell/tmdb_client.rs` | Test double: `MockTmdbValidator`

### 2.4 Hyrum's Law Awareness
- Configuration persistence path `~/.warpstream/warpstream.toml` might be implicitly relied upon by external scripts; the format must remain stable.

### 2.5 External Dependencies (RE-35)
- `reqwest`: For TMDB API calls (Already approved in stack).
- `toml`: For parsing and serializing `warpstream.toml`.
- `serde`: For data serialization.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Invalid Key Rejection]: GIVEN a mocked `TmdbValidator` returning false, WHEN the Axum POST endpoint receives the key, THEN the endpoint returns 400 Bad Request and the key is NOT saved to `ConfigStore`.
- [Network Failure Resiliency]: GIVEN a network timeout during validation, WHEN the user submits the key, THEN the UI shows a graceful timeout error without logging the key.

### 3.2 Provable Properties (Invariants)
- P-1 (Key Persistence Check): The `ConfigStore` SHALL accurately mirror the persisted state (read after write yields the same value).
- P-2 (No Secret Logging): `TmdbValidator` errors SHALL NOT include the submitted API key string.

## 4. SUCCESS CRITERIA
- `ConfigStore` reads/writes TOML.
- `TmdbValidator` validates a key against TMDB.
- Axum endpoints and Leptos modal are wired together.
