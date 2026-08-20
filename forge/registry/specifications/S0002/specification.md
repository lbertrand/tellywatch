# S0002: First-Run Onboarding Modal & TMDB API Key Configuration

## 1. STATEMENT OF INTENT
- INTENT: Provide zero-friction first-run onboarding, TMDB API key setup, configuration persistence (`~/.warpstream/warpstream.toml`), and key validation directly following scaffolding.
- SCOPE: `user_settings` table, `~/.warpstream/warpstream.toml` configuration reader/writer, `GET /api/v1/config` & `POST /api/v1/config` REST endpoints, and Leptos onboarding modal component.
- GOAL: Automatically detect unconfigured API keys on first launch and guide the user through entering and validating a free TMDB API key before external data loading begins.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 First-Run Detection & Onboarding Modal
- Ubiquitous: The backend SHALL inspect environment variables (`WARPSTREAM_API_KEY`), `warpstream.toml`, and SQLite settings on launch to determine configuration status.
- Event-driven: WHEN the app opens for the first time without a configured TMDB API key, the Leptos UI SHALL display a non-dismissable onboarding modal explaining key setup.
- Event-driven: WHEN the user submits an API key in the onboarding modal, the backend SHALL validate the key against TMDB API, persist it to `~/.warpstream/warpstream.toml`, and dismiss the modal.
- Unwanted: IF the user submits an invalid API key, the system SHALL display an inline error message ("Invalid TMDB API key, please verify") without saving the key.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [First-Launch Modal Display]: GIVEN no API key in `warpstream.toml`, WHEN browser opens `http://127.0.0.1:9090`, THEN the onboarding modal SHALL be rendered over the dashboard UI shell.
- [Valid Key Submission]: GIVEN a valid TMDB key entered in modal, WHEN user clicks "Save & Continue", THEN key SHALL be saved and initial catalog sync triggered.

### 3.2 Provable Properties (Invariants)
- P-1 (API Key Security Invariant): TMDB API key SHALL be stored strictly on local disk (`~/.warpstream/warpstream.toml`) and never logged in error traces.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Cloud user authentication, multi-user accounts, or remote license servers.

### 4.2 Technical Constraints (RE-35)
- `reqwest`: For TMDB API HTTP calls.
- `toml`: For serializing and deserializing `warpstream.toml`.
- `serde`: For data serialization.

### 4.3 Architectural Rationale
- Selected Approach: Single-user local TOML configuration (`~/.warpstream/warpstream.toml`) paired with a blocking first-run modal dialog.
- Alternatives Considered: Hardcoding API keys (insecure, not distributable); mandatory SQLite storage only (less accessible for direct power-user headless CLI edits).
- Expected Consequences: Requires handling filesystem permissions and network validation error states gracefully.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Onboarding modal triggers when no key exists and dismisses upon valid key entry.
- All quality gates pass cleanly.
