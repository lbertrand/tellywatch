# PRODUCT VISION

## 1. STATEMENT OF INTENT
### 1.1 The Problem
Media enthusiasts in the United Kingdom face fragmented, high-latency, and privacy-invasive tracking across multiple TV streaming services. Existing trackers rely on remote cloud databases that suffer from network loading spinners, invade privacy through telemetry, and prioritize US release dates. Furthermore, traditional broadcast guides (EPGs) flood users with daytime reruns, syndication repeats, and linear air times that are irrelevant in a modern on-demand streaming landscape (BBC iPlayer, ITVX, Channel 4, Netflix UK, Disney+ UK, Apple TV+, Prime Video UK, and NOW).

### 1.2 The Solution
WarpStream is a lean, local-first personal TV series tracker and discovery engine engineered as a 100% Rust standalone application. Executing `warpstream` launches an Axum backend embedding SQLite + FTS5 at `~/.warpstream/warpstream.db` and opens a cinematic, calm Leptos WebAssembly UI. WarpStream eliminates the visual noise of traditional linear TV guides, offering a unified home dashboard centered on what matters: your "Up Next" queue, deduplicated upcoming UK streaming and broadcast drops, pure visual poster cards, instant sub-10ms search, and a rich show detail hub.

## 2. TARGET AUDIENCE
* UK Streaming & TV Viewers: Enthusiasts seeking accurate UK drop dates across their active subscriptions without cloud profiling or linear rerun clutter.
* Minimalist Power Users: Viewers who demand a calm, lean, and fast interface focused on what to watch next rather than cluttered badge cockpits.
* Privacy Advocates: Users who insist on 100% local data ownership with sub-10ms local search and zero telemetry.

## 3. CORE VALUES & FEATURES

### 3.1 Local-First Architecture & Data Sovereignty
* Ubiquitous: The system SHALL store all user tracking state, viewing history, watchlist items, and subscription preferences strictly in a local SQLite database (`~/.warpstream/warpstream.db`) without remote telemetry or cloud profiling.
* P-1 (Data Sovereignty): All user data and watchlist progress MUST remain exclusively on the local device.
* P-2 (Local Performance Bounds): All catalog searches and watch state queries MUST complete in under 10 milliseconds.

### 3.2 Unified Home Dashboard & Pure Poster Experience
* Ubiquitous: The system SHALL present a single unified Home Dashboard structured around three prioritized rows: "Up Next" (immediate unwatched episodes), "Upcoming Drops" (deduplicated release dates for the next 14 days), and "Trending in UK" (discovery on active subscriptions).
* State-driven: WHILE browsing show grids and carousels, the system SHALL render pure poster cards displaying only poster artwork, title, and a subtle watch progress bar—strictly excluding colored provider pills, air times, and explicit action buttons from the card surface.

### 3.3 On-Demand UK Drops Over Linear Broadcast EPG
* Event-driven: WHEN release schedules are evaluated, the system SHALL aggregate upcoming UK episode and season drops into a deduplicated calendar timeline (strictly one card per series) filtered by the user's active streaming subscriptions.
* Ubiquitous: The system SHALL NOT render linear broadcast schedules or repeat syndication episode listings.

### 3.4 Modern Show Detail Page & Media Hub
* Ubiquitous: The system SHALL centralize all rich metadata—including UK provider streaming availability, official BBFC content ratings, embedded trailer playback, and season/episode lists—exclusively on the dedicated Show Detail page (`/shows/:id`).

### 3.5 Frictionless 2-Step Onboarding & Unified Settings
* Event-driven: WHEN the application launches for the first time, the system SHALL present a 2-step setup: first selecting active UK streaming services, then optionally configuring the TMDB API key.
* Ubiquitous: The system SHALL provide persistent access to all settings (subscriptions, TMDB key, storage, maturity) via a dedicated top-right gear icon (⚙️), keeping main navigation minimal.

## 4. ALTERNATIVE EXPLORATION
* Cloud-Hosted Trackers (Trakt, TV Time): Discarded due to cloud telemetry, network latency, account lock-in, and US schedule bias.
* Traditional Linear EPG Grids: Discarded because broadcast schedules flood users with daytime reruns, repeated soap episodes, and linear air times that are irrelevant to modern on-demand viewers.

## 5. GLOBAL TECHNICAL ENVIRONMENT
* Primary Language: Rust 2024 Edition (`unsafe_code = "forbid"`)
* Architecture: Cargo Workspace layout structured as atomic vertical slices (RE-30) delivering closed user loops (RE-79):
  * `engine`: Core SQLite models, FTS5 queries, and TMDB/TVMaze adapters.
  * `backend`: Axum HTTP REST server (`127.0.0.1:9090`) and static asset embedding.
  * `frontend`: Leptos WebAssembly (WASM) Single Page Application Web UI.
  * `shared`: Shared domain models, DTOs, and serialization types.
* Navigation Hierarchy: Top bar containing `[Home]`, `[Watchlist]`, `[Instant Search]`, and `[⚙️ Settings]`.
* UI/UX Design System: "Cinematic Midnight" dark theme (`#0B0F19`, `#111827`), clean 2:3 aspect ratio poster cards, zero badge clutter on cards, and shimmering skeleton loaders (CLS = 0).
* Quality Gates: Mandated `test`, `static_analysis`, `style`, and `coverage` gates in `forge/registry/manifest.json`.

## 6. SUCCESS CRITERIA
* Sub-10ms query and search response time via local SQLite FTS5 index.
* Zero repeat or duplicate episode cards shown for a single series in Upcoming Drops.
* Clean visual poster cards without colored badge clutter or text button noise.
* 100% test pass rate across `cargo test` and zero Clippy warnings.

## 7. CONSTRAINTS & BOUNDARIES
### 7.1 Constraints
- Target platform: Standalone macOS, Linux, and Windows desktop binary.
- Metadata hydration requires valid TMDB API key.
- Streaming availability and release dates verified for UK region (`GB`).

### 7.2 Non-Goals (The Forbidden Zone)
- Linear broadcast EPG schedules, daytime TV rerun feeds, or aerial broadcast guides.
- Complex hover card popups with screen boundary collision math.
- Cloud accounts, remote telemetry, or video piracy aggregation.
