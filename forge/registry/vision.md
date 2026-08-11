# PRODUCT VISION

## 1. STATEMENT OF INTENT
### 1.1 The Problem
Media enthusiasts in the UK face fragmented, high-latency, and privacy-invasive tracking across multiple TV streaming and broadcast services. Finding release dates and scheduled episode drops tailored specifically to UK availability across Sky TV, BBC iPlayer, ITVX, Channel 4, Netflix UK, Disney+ UK, Apple TV+, Prime Video UK, and NOW requires checking multiple platforms manually, causing notification fatigue and reliance on inaccurate US air dates.

### 1.2 The Solution
WarpStream is a local-first, privacy-focused personal TV series tracker and discovery engine written in 100% Rust. It combines a lightweight Axum backend, a SQLite + FTS5 local storage engine, and a Leptos WebAssembly (WASM) Web UI to deliver sub-millisecond offline title search, custom UK provider subscription filtering, and automated UK episode drop notifications.

## 2. TARGET AUDIENCE
* UK Media Enthusiasts: Viewers located in the United Kingdom looking for accurate UK broadcast drops and streaming availability across their active subscriptions without cloud tracking or user profiling.
* Power Users & Privacy Advocates: Users who insist on 100% local data ownership, sub-millisecond local search performance, and offline usability.

## 3. CORE VALUES & FEATURES

### 3.1 Privacy-First & Local-Only Data Ownership
* Ubiquitous: The system SHALL store all user tracking state, viewing history, and active subscription preferences exclusively in a local SQLite database (`~/.warpstream/warpstream.db`) without outbound user profiling or cloud tracking.

### 3.2 Multi-Provider UK Schedule Discovery
* Event-driven: WHEN the periodic background schedule worker executes, the system SHALL query TVMaze GB broadcast schedules and TMDB/JustWatch UK availability feeds to index normalized release events into the local database.

### 3.3 Custom Subscription Filtering
* State-driven: WHILE filtering upcoming drops and release alerts, the system SHALL evaluate show availability strictly against the user's configured active UK subscriptions to eliminate notification fatigue.

## 4. ALTERNATIVE EXPLORATION
* Cloud-hosted TV Tracker API (e.g., Trakt.tv, TV Time): Discarded because cloud APIs introduce tracking telemetry, third-party authentication overhead, network latency, and frequently report US release schedules rather than verified UK broadcast drops.

## 5. GLOBAL TECHNICAL ENVIRONMENT
* Primary Language: Rust (2021 Edition)
* Architecture: Standalone executable embedding Leptos WASM Web UI and Axum HTTP Server
* State Management: Local SQLite with FTS5 Full-Text Search
* Project Structure: Standard Cargo workspace / crates layout with pure core domain logic separated from effectful HTTP shell
* Code Style: Idiomatic Rust enforced via `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`
* Testing Strategy: Built-in `cargo test` unit and integration tests with pure domain coverage target of 90%
* Quality Gates: Mandated `test`, `static_analysis`, `style`, and `coverage` quality gates

## 6. SUCCESS CRITERIA
* Sub-10ms title search latency via local SQLite FTS5 index.
* Zero false-positive drop alerts for providers outside the user's active UK subscriptions.
* 100% test pass rate across `cargo test` and zero clippy warnings in `cargo clippy --all-targets -- -D warnings`.

## 7. CONSTRAINTS & BOUNDARIES
### 7.1 Constraints
- Target platform: Standalone macOS, Linux, and Windows desktop binary.
- Requires valid TMDB API key for initial metadata hydration.
- Schedule accuracy depends on TVMaze `country=GB` verification.

### 7.2 Non-Goals (The Forbidden Zone)
- Cloud user account creation, user authentication, or cross-device remote telemetry.
- Direct torrenting, pirate link aggregation, or unauthorized media streaming hosting.
