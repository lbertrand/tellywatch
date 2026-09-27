# Product Requirements Document (PRD)
# Project: TellyWatch

---

## 1. Vision & Executive Summary

**TellyWatch** is a local-first, privacy-focused personal TV series tracker and discovery engine. It is designed for media enthusiasts who want complete ownership over their viewing history, instant desktop-grade performance, full offline usability, and accurate UK broadcast & streaming release schedules.

TellyWatch combines the visual polish of modern streaming services with the efficiency of a single-binary local application powered by **Rust**, **WebAssembly (Leptos)**, and **SQLite**. Simply running `tellywatch` launches a lightweight local backend server and automatically opens a cinematic, responsive Leptos Web UI in the browser.

---

## 2. Problem Statement & User Persona

### 2.1. Problem Statement
Current media tracking solutions rely heavily on cloud services, resulting in:
* **Privacy Concerns & Telemetry:** User viewing habits are tracked, stored on third-party servers, and monetized.
* **Latency & Network Dependency:** Browsing and searching depend on active internet connections, introducing loading spinners, rate limits, and service downtime.
* **Irrelevant Global Release Schedules:** Most trackers default to US release dates, leaving UK viewers unsure when shows drop on UK platforms (Sky, BBC iPlayer, ITVX, Netflix UK, etc.).

### 2.2. User Persona: "The UK Media Enthusiast"
* **Characteristics:** A UK-based tech-savvy individual who subscribes to multiple streaming platforms (Netflix UK, Disney+ UK, Apple TV+, Prime Video UK, NOW) and traditional broadcast packages (Sky TV, BBC iPlayer, ITVX, Channel 4).
* **Habits:** Watches multiple series concurrently, follows UK release schedules, and values a clean, information-dense interface.
* **Pain Points:** Dislikes slow cloud web apps, values data privacy, wants offline control, and only wants recommendations for channels/services they actually subscribe to.

---

## 3. Core Product Principles

1. **Local-First Architecture:** All user data, watchlist items, and viewing history remain strictly local on the user's device (`~/.tellywatch/tellywatch.db`).
2. **Single Binary Executable:** A single Rust binary (`tellywatch`) bundles the local HTTP server (Axum), SQLite database engine, and compiled Leptos WebAssembly (WASM) UI.
3. **Offline Usability:** Search, discovery of cached media, and viewing progress management are fully functional without an internet connection.
4. **Smart Non-Blocking Sync:** Background updates for media data and daily search index seeding run seamlessly without freezing the interface, featuring discrete UI progress indicators and toast completion alerts.
5. **Optimistic UI:** User interactions (marking episodes watched, toggling watchlist) update the UI immediately before background persistence completes.
6. **Privacy First:** No telemetry, user profiling, or background tracking.

---

## 4. Functional Requirements

### 4.1. Watchlist & Progress Management
* **FR-1.1 Tracking:** Users can add or remove TV series to/from their personal tracked watchlist.
* **FR-1.2 Episode & Batch Watch Status:** Users can mark individual episodes, an entire season, or a whole series as watched or unwatched.
* **FR-1.3 Progress Calculation & Tile Overlays:** Display calculated watch progress percentages and episode counts (e.g., "12/24 episodes watched") per show and season, rendered as discrete progress bars at the bottom of show poster tiles.
* **FR-1.4 "Up Next" Recommendation:** Automatically identify and present the next unwatched episode for every active series in the user's watchlist.
* **FR-1.5 UK Release Calendar:** Provide a schedule of upcoming episode release dates (next 14 days) tailored specifically to UK release timelines (`GB` region).
* **FR-1.6 Direct Streaming Deep Links:** Provide direct web/deep links (and smart search fallbacks) to UK streaming providers (BBC iPlayer, Sky TV, ITVX, Channel 4, Netflix UK, etc.) directly on episode and show cards for 1-click playback launch.

### 4.2. Media Catalog, UK Provider Localization & Custom Subscriptions
* **FR-2.1 Tiered Catalog Strategy:**
  * *Global Search Index (Tier 1):* Maintain a local index of global show titles for instant offline sub-millisecond search, automatically seeded from daily compressed archive exports.
  * *Discovery Feed (Tier 2):* Organize cached popular and trending shows into curated discovery lists.
  * *Deep Metadata (Tier 3):* Store full metadata (seasons, episodes, summaries, cast, air dates, and provider availability) for all tracked shows.
* **FR-2.2 UK Streaming & Broadcast Provider Focus:**
  * Provider availability badges targeting the **United Kingdom (UK)** market: **Sky TV**, **BBC iPlayer**, **ITVX**, **Channel 4 / All4**, **Netflix UK**, **Disney+ UK**, **Apple TV+ UK**, **Prime Video UK**, and **NOW**.
* **FR-2.3 Custom Subscriptions Profile Settings:**
  * Allow users to select which UK streaming/broadcast services they subscribe to in `/settings`.
  * **"My Subscriptions Only" Filter:** Filter Discovery feeds, Search, and Recommendations so users are not proposed content on channels they do not have access to.
* **FR-2.4 Multi-Dimensional Filtering & Predictive Search:**
  * Instant predictive title search via SQLite FTS5 as the user types.
  * Filter by Genre, Release Year range (`min_year` to `max_year`), and Active UK Subscriptions.

### 4.3. Notifications & Launch Alerts
* **FR-3.1 In-App Header Alerts & Toasts:**
  * On app launch, evaluate the UK release schedule against tracked shows and display a prominent **"Dropping Today"** alert banner and badge count in the Web UI header.
  * Non-intrusive Toast notifications announce background sync completion (e.g. "Library Updated").
* **FR-3.2 Native Desktop Notifications:**
  * Trigger native OS notifications (macOS / Linux / Windows) at launch when a tracked show drops a new episode today in the UK.

### 4.4. External Data Providers & Live Enrichment
* **FR-4.1 Primary External Integration (TMDB API):** Sourcing TV show metadata, posters/backdrops, discovery lists, and UK provider availability (`GB` region).
* **FR-4.2 Secondary Schedule Verification (TVMaze API):** Integrate TVMaze's public schedule endpoint (`country=GB`) via a modular `trait MetadataProvider` to cross-verify exact UK episode release dates and broadcast channels for 100% schedule accuracy.
* **FR-4.3 Daily Bulk Archive Import:** Automatically fetch and stream TMDB daily compressed archive dumps (`tv_series_ids_MM_DD_YYYY.json.gz`) to seed the Tier 1 global title index in the background on first launch or when stale (> 24 hours).
* **FR-4.4 Live Search Mode Toggle:** Header toggle switch to query live external provider APIs for real-time discovery of unindexed shows.

### 4.5. User Configuration & First-Run Onboarding
* **FR-5.1 Configuration File:** Support user configuration file (`~/.tellywatch/tellywatch.toml`) and environment variables (`TELLYWATCH_API_KEY`, `TELLYWATCH_DB_PATH`, `TELLYWATCH_PORT`).
* **FR-5.2 First-Run Onboarding Modal:** If no TMDB API Key is configured, display an onboarding modal on first launch explaining how to enter/save a free TMDB key.

---

## 5. Technical Architecture & Cargo Workspace

### 5.1. Tech Stack & Workspace Workspace Structuring
* **Workspace Structure**: Organized as a modular Rust Cargo Workspace:
  * `engine`: Core database access, SQLite migrations, FTS5 queries, and TMDB/TVMaze API business logic.
  * `backend`: Axum HTTP REST server, background sync tasks, and embedded asset serving (`rust-embed`).
  * `frontend`: Leptos WebAssembly (WASM) SPA UI.
  * `shared`: Shared domain models, DTOs, and serialization types.
* **Single Binary Distribution:** Rust bundles `backend`, `engine`, `frontend` WASM, and static CSS assets into a single executable (`tellywatch`).

---

## 6. User Interface & Experience Requirements

### 6.1. Visual Identity (Modern Netflix & Disney+ Streaming Aesthetic)
* **Cinematic Theme:** Deep dark mode (Midnight aesthetic: `#121212` true black background for maximum depth and visual contrast).
* **Primary Accent:** Netflix Red (`#e50914`) for active states, watch progress bars, badges, and primary call-to-action highlights.
* **Containers & Cards:** Dark Slate (`#1e1e1e` / `#2a2a2a`) container backgrounds with soft rounded borders (8px radius).
* **Typography:** Clean, modern sans-serif typography with large bold headings and high-contrast minimalist body text.

### 6.2. Component & Layout Guidelines ("The Netflix Look")
* **Poster Tiles (2:3 Aspect Ratio):**
  * High-quality 2:3 aspect ratio show posters with 8px rounded corners.
  * **Hover Zoom Animation:** Cards smoothly scale up (zoom) on hover with CSS transition physics.
  * **Progress Bar Overlays:** Discrete accent progress bars at the bottom edge of poster tiles indicating episode watch completion (e.g. "12/24 episodes watched").
  * **Status & Provider Badges:** Discrete pill badges for show status (e.g., "New Episode", "Returning Series") and crisp UK provider logos in card corners.
* **Horizontal Carousels & Grid Layouts:**
  * Categorized horizontal row carousels ("Trending Now", "Popular in UK", "New Releases") on the Discovery page.
  * Responsive grid layouts on the Watchlist page.
* **Dashboard (`/`):** Personal dashboard featuring "Up Next" episode queue, watchlist progress bars, UK release calendar, and "Dropping Today" alert banner.
* **Show Detail Page (`/shows/:id`):** Full-width backdrop hero banner with tagline, maturity rating, UK provider badges, season accordion list with episode stills, and "Mark Season Watched" batch controls.
* **Expanded "Bobble" Hover Cards:**
  * 2:3 poster cards expand on hover into a detailed landscape card revealing backdrop preview, summary, maturity rating, and quick actions ("Track", "Mark Watched").
  * **Viewport Edge Collision Detection:** Hover cards detect screen boundaries and expand inward (left/right) to avoid viewport clipping.
* **Settings Page (`/settings`):** Interactive toggle grid for UK Provider Subscriptions, TMDB API key config, sync indicators, and database storage stats.

---

## 7. Non-Functional Requirements (NFRs)

### 7.1. Performance
* **NFR-1 Response Time:** Local search and library browsing queries must respond in < 50ms (typically < 10ms via SQLite).
* **NFR-2 Startup Time:** The application and local HTTP server must start and open browser in < 500ms.

### 7.2. Reliability & Resilience
* **NFR-3 Offline First:** Full tracking, progress management, and cached browsing must function completely offline.
* **NFR-4 Data Integrity:** SQLite transactions safeguard watch history and settings against data corruption.

---

## 8. Future Considerations (V2 Scope)

* Dedicated Command Line Interface (CLI) subcommands (`tellywatch watch`, `tellywatch dashboard` TUI).
* Trakt / CSV viewing history import/export.
* Local peer-to-peer sync between personal devices.
