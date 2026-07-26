# Architecture Reference Document (ARD)
# Project: WarpStream

---

## 1. Executive Summary & Architecture Goals

**WarpStream** is a local-first, privacy-focused TV series tracking application. The architecture is engineered around a **100% Rust single-binary model** structured as a modular Cargo Workspace (`engine`, `backend`, `frontend`, `shared`), combining an Axum HTTP backend, an embedded SQLite database engine with FTS5 full-text search, and an embedded WebAssembly (WASM) Web UI built with **Leptos**.

### Key Architectural Drivers & Modern Rust Standards
1. **Latest Rust Ecosystem & Edition 2024:** Leveraging modern Rust Edition 2024 idioms, strict Clippy lints (`unsafe_code = "forbid"`), and current asynchronous runtime standards (`tokio` 1.40+).
2. **Modern Web & API Frameworks:** `axum` 0.8+ for type-safe REST API routing and `leptos` 0.7+/0.8+ for fine-grained WASM reactive signals and component rendering.
3. **Async SQLite Engine (`sqlx` 0.8+):** Async connection pooling, compile-time verified queries, automatic migrations, and SQLite FTS5 full-text search.
4. **Local-First & Offline Resilience:** All user data, watchlist items, and search indices reside in `~/.warpstream/warpstream.db`.
5. **Sub-Millisecond Query Performance:** SQLite queries and local full-text searches execute in < 10ms.
6. **Single-Binary Portability:** Compiling static WebAssembly assets (`.wasm`) and CSS directly into the Rust executable via `rust-embed` eliminates runtime Node.js or web hosting dependencies.
7. **Type-Safe API & Frontend:** Shared Rust data transfer objects (DTOs) in the `shared` crate across backend API handlers and Leptos UI components guarantee zero schema drift.
8. **Non-Blocking & Optimistic UI:** Background sync runs asynchronously without interrupting user interactions. User actions update the Leptos UI state optimistically before database confirmation.

---

## 2. High-Level System Architecture & Workspace Structure

### 2.1. Cargo Workspace Layout

```
warpstream/
├── Cargo.toml               # Workspace manifest
├── engine/                  # Core DB models, SQLite migrations, TMDB/TVMaze logic
├── backend/                 # Axum REST server, background sync, embedded asset serving
├── frontend/                # Leptos WASM Web UI SPA
└── shared/                  # Domain DTOs, enums, & serialization types
```

### 2.2. Architecture Diagram

```mermaid
graph TD
    subgraph Browser ["User Web Browser (http://127.0.0.1:9090)"]
        UI["Leptos WASM Web UI (`frontend`)"]
    end

    subgraph Executable ["WarpStream Standalone Executable"]
        Axum["Axum HTTP Server & REST API (`backend`)"]
        Embed["Embedded Static Assets (WASM + CSS)"]
        Engine["Core Tracking Engine (`engine`)"]
        Sync["Background Sync Engine"]
        DB[("SQLite Database + FTS5 (`~/.warpstream/warpstream.db`)")]
        Assets["Local Asset Cache (`~/.warpstream/assets/`)"]
    end

    subgraph External ["External Data Providers (HTTPS)"]
        TMDB["TMDB API (GB Region, Posters, Catalogs, Watch Providers)"]
        TVMaze["TVMaze API (UK Air Schedule Verification)"]
    end

    UI <-->|Local REST API / JSON| Axum
    Axum --> Embed
    Axum --> Engine
    Engine <--> DB
    Sync <--> DB
    Sync --> Assets
    Sync <--> External
```

---

## 3. Storage Layer & Database Schema

The database uses SQLite with WAL (Write-Ahead Logging) mode and FTS5 full-text search index, stored at `~/.warpstream/warpstream.db`.

```sql
-- Shows Table (Unified Content Store)
CREATE TABLE IF NOT EXISTS shows (
    id INTEGER PRIMARY KEY, -- TMDB Show ID
    tvmaze_id INTEGER,
    title TEXT NOT NULL,
    original_title TEXT,
    overview TEXT,
    poster_path TEXT,
    backdrop_path TEXT,
    first_air_date TEXT,
    status TEXT, -- e.g., "Returning Series", "Ended"
    in_production BOOLEAN DEFAULT 0,
    popularity REAL,
    vote_average REAL,
    is_tracked BOOLEAN DEFAULT 0,
    is_discovered BOOLEAN DEFAULT 0,
    discovery_type TEXT, -- e.g., "trending", "popular", "new_uk"
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

-- Master Genres Table
CREATE TABLE IF NOT EXISTS genres (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE
);

-- Show-Genres Join Table
CREATE TABLE IF NOT EXISTS show_genres (
    show_id INTEGER NOT NULL REFERENCES shows(id) ON DELETE CASCADE,
    genre_id INTEGER NOT NULL REFERENCES genres(id) ON DELETE CASCADE,
    PRIMARY KEY (show_id, genre_id)
);

-- Master Providers Table
CREATE TABLE IF NOT EXISTS all_providers (
    id INTEGER PRIMARY KEY,
    tmdb_provider_id INTEGER NOT NULL UNIQUE,
    name TEXT NOT NULL,
    logo_path TEXT,
    display_priority INTEGER DEFAULT 99
);

-- Show-Providers Join Table (UK Availability)
CREATE TABLE IF NOT EXISTS show_providers (
    show_id INTEGER NOT NULL REFERENCES shows(id) ON DELETE CASCADE,
    provider_id INTEGER NOT NULL REFERENCES all_providers(id) ON DELETE CASCADE,
    deep_link_url TEXT,
    PRIMARY KEY (show_id, provider_id)
);

-- User Subscriptions Table
CREATE TABLE IF NOT EXISTS user_subscriptions (
    provider_id INTEGER PRIMARY KEY REFERENCES all_providers(id) ON DELETE CASCADE,
    subscribed_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

-- Watchlist Table
CREATE TABLE IF NOT EXISTS watchlist (
    show_id INTEGER PRIMARY KEY REFERENCES shows(id) ON DELETE CASCADE,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    custom_notes TEXT
);

-- Seasons Table
CREATE TABLE IF NOT EXISTS seasons (
    id INTEGER PRIMARY KEY,
    show_id INTEGER NOT NULL REFERENCES shows(id) ON DELETE CASCADE,
    season_number INTEGER NOT NULL,
    name TEXT,
    overview TEXT,
    poster_path TEXT,
    air_date TEXT,
    episode_count INTEGER NOT NULL,
    UNIQUE(show_id, season_number)
);

-- Episodes Table
CREATE TABLE IF NOT EXISTS episodes (
    id INTEGER PRIMARY KEY,
    show_id INTEGER NOT NULL REFERENCES shows(id) ON DELETE CASCADE,
    season_number INTEGER NOT NULL,
    episode_number INTEGER NOT NULL,
    name TEXT,
    overview TEXT,
    still_path TEXT,
    air_date_uk TEXT, -- UK specific air date
    runtime INTEGER,
    vote_average REAL,
    UNIQUE(show_id, season_number, episode_number)
);

-- Episode Watch History
CREATE TABLE IF NOT EXISTS user_watch_history (
    episode_id INTEGER PRIMARY KEY REFERENCES episodes(id) ON DELETE CASCADE,
    show_id INTEGER NOT NULL REFERENCES shows(id) ON DELETE CASCADE,
    watched_at DATETIME NOT NULL,
    rating INTEGER
);

-- Sync Metadata Store (Key-Value)
CREATE TABLE IF NOT EXISTS sync_metadata (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

-- User Settings Table
CREATE TABLE IF NOT EXISTS user_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- Tier 1 Global FTS5 Search Index
CREATE VIRTUAL TABLE IF NOT EXISTS shows_fts USING fts5(
    id UNINDEXED,
    title,
    original_title,
    overview
);
```

---

## 4. Backend Architecture & Provider Adapter Pattern

### 4.1. Provider Abstraction (`trait MetadataProvider`)

External APIs are decoupled behind a unified Rust trait in `engine` to support multi-provider fallback and schedule verification.

```rust
#[async_trait]
pub trait MetadataProvider: Send + Sync {
    async fn search_shows(&self, query: &str) -> Result<Vec<ShowSummary>>;
    async fn get_show_details(&self, show_id: i64) -> Result<ShowDetail>;
    async fn get_uk_watch_providers(&self, show_id: i64) -> Result<Vec<UKProvider>>;
    async fn get_uk_schedule(&self, date: &str) -> Result<Vec<ScheduleEpisode>>;
}
```

* **`TMDBProvider`**: Primary metadata source for TV details, posters, cast, and JustWatch UK streaming availability.
* **`TVMazeProvider`**: Secondary zero-cost provider for hyper-accurate UK TV release schedules (`country=GB`).

### 4.2. Local REST API Endpoints (`/api/v1`)

* `GET /api/v1/health` - Database & backend health metrics.
* `GET /api/v1/config` / `POST /api/v1/config` - Settings management (TMDB key, user subscriptions).
* `GET /api/v1/shows/search?q=<query>&live=<bool>` - Tier 1 local FTS5 search (or live API fallback).
* `GET /api/v1/shows/:id` - Full show details, season breakdown, and UK provider badges.
* `GET /api/v1/watchlist` / `POST /api/v1/watchlist` - Add/remove shows to personal watchlist.
* `POST /api/v1/watch/episode` - Toggle single episode watch status.
* `POST /api/v1/watch/season` - Batch mark season watched/unwatched.
* `GET /api/v1/dashboard` - Fetch "Up Next" queue, "Dropping Today" header banner, and UK release calendar.
* `GET /api/v1/discover` - Popular and trending carousels filtered by active UK subscriptions.
* `POST /api/v1/sync/refresh` - Trigger background delta sync (watchlist & discovery cache).

---

## 5. Web UI Architecture (Leptos WASM)

### 5.1. Visual System & Modern Streaming Aesthetic
* **Background**: True Black `#121212` for depth and content focus.
* **Card Containers**: Dark Slate `#1e1e1e` / `#2a2a2a` with soft 8px rounded corners.
* **Primary Accent**: Netflix Red `#e50914` for active navigation states, watch progress overlays, and primary badges.
* **Typography**: Clean, high-contrast sans-serif hierarchy.

### 5.2. Component Architecture & "The Netflix Look"
* **Poster Tiles (2:3 Aspect Ratio)**: 
  * 2:3 aspect ratio poster cards with 8px rounded corners.
  * Smooth CSS scale-up zoom animation on hover.
  * Discrete accent watch progress bar overlaid on bottom edge.
  * Corner pill badges for show status ("New Episode", "Returning Series") and UK provider logos.
* **Horizontal Carousels**: Categorized horizontal row carousels ("Trending Now", "Popular in UK", "New Releases") on the Discovery page.

```
frontend/src/
├── components/
│   ├── navbar.rs           # Top navigation with live mode toggle, search, & sync indicator
│   ├── show_card.rs        # 2:3 Poster card + Expanded Bobble Hover & progress bar overlay
│   ├── provider_badge.rs   # UK provider badges (Sky, BBC, Netflix, etc.)
│   ├── up_next_card.rs     # Up Next episode recommendation card
│   ├── calendar.rs         # 14-day UK release calendar timeline
│   ├── toast.rs            # Toast alert notifications (e.g. "Library Updated")
│   └── onboarding.rs       # First-launch API key setup modal
├── pages/
│   ├── dashboard.rs        # Main home dashboard
│   ├── discover.rs         # Categorized discovery carousels
│   ├── show_detail.rs      # Hero backdrop banner & season accordions
│   └── settings.rs         # Subscription toggles & configuration
└── state/                  # Leptos signals & optimistic UI state
```

### 5.3. Optimistic UI & Viewport Edge Collision Detection
* **Optimistic UI**: Clicking "Track" or "Watched" updates Leptos signals immediately so UI changes are instant, while an async task sends the HTTP request in the background.
* **Expanded Bobble Hover**: Poster cards scale up smoothly on hover. Collision detection measures viewport bounds and expands inward (left/right) to prevent clipping.

---

## 6. Engineering Standards & Workspace Dependencies

### 6.1. Workspace Dependencies & Latest Crate Versions

```toml
[workspace.dependencies]
# Async Runtime & Web Stack
tokio = { version = "1.40", features = ["full"] }
axum = { version = "0.8", features = ["macros"] }
tower = { version = "0.5" }
tower-http = { version = "0.6", features = ["trace", "cors", "fs"] }

# WASM Frontend Stack
leptos = { version = "0.8", features = ["csr"] }
leptos_router = { version = "0.8" }
gloo-net = "0.6"

# Database & Storage
sqlx = { version = "0.8", features = ["runtime-tokio-rustls", "sqlite", "json", "chrono"] }

# Networking, HTTP & Serialization
reqwest = { version = "0.12", features = ["json", "rustls-tls"], default-features = false }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"

# Configuration & Utilities
config = "0.15"
dirs = "6.0"
rust-embed = "8.11"
chrono = { version = "0.4", features = ["serde"] }
async-trait = "0.1"

# Observability & Error Handling
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
thiserror = "2.0"
anyhow = "1.0"

# QA & Testing
wiremock = "0.6"
tempfile = "3.12"
```

### 6.2. Quality & Safety Mandates
* **Forbidden Unsafe Code**: `[workspace.lints.rust]` enforces `unsafe_code = "forbid"`.
* **Structured Observability**: Logging uses `tracing` spans/events (avoiding raw `println!`).
* **Domain Errors**: Strongly-typed errors with `thiserror 2.0` in `engine`/`backend`; `anyhow 1.0` for top-level entry point handling.
* **Pure Async Storage**: Async connection pooling via `sqlx 0.8` with SQLite WAL mode enabled.
* **Testing Strategy**:
  * Unit tests for core engine DTOs and state logic.
  * Integration tests using `tempfile` for isolated SQLite databases.
  * `wiremock` for TMDB and TVMaze mock HTTP API tests.

---

## 7. Implementation Roadmap

### Phase 1: Cargo Workspace & Database Engine (`engine`)
- Initializing Cargo workspace (`engine`, `backend`, `frontend`, `shared`).
- SQLite migrations (`sqlx`/`rusqlite`), connection pool, and FTS5 search table.
- Configuration reader/writer for `~/.warpstream/warpstream.toml`.

### Phase 2: Axum Backend & Provider Adapters (`backend`)
- Local Axum HTTP server on `127.0.0.1:9090`.
- `TMDBProvider` & `TVMazeProvider` implementation.
- REST API handler routes (`/api/v1/*`).
- Tier 1 background title archive seeding & sync engine.

### Phase 3: Leptos WASM Frontend UI (`frontend`)
- Leptos WASM build pipeline integration (`trunk`/`cargo-leptos`).
- Midnight dark mode CSS styling & design system.
- Poster cards with Bobble hover, watch progress overlays, and viewport collision detection.
- Dashboard, Discover, Show Detail, Toast alerts, and Settings pages.

### Phase 4: Verification & Packaging
- Single binary asset embedding via `rust-embed`.
- Automatic default browser launch verification.
- Offline behavior & sub-10ms query latency validation.
