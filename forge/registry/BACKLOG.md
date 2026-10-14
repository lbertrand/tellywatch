# Architecture Backlog & Deferred Work

This document tracks architectural improvements, technical debt, and refactoring ideas that were deferred from active specifications to keep their scope focused. These items serve as seeds for future specifications.

## 1. Database State Normalization (Deferred from S0009)
*Suggested by the Director during the S0009 architectural review.*

**The Problem:**
Currently, the core domain `shows` table contains both pure business data (`id`, `title`, `overview`, `poster_url`, `imdb_id`) and internal background worker state flags (`metadata_cached`, `poster_cached`, `created_at`, `updated_at`). This couples the domain entity to the background synchronization machinery.

**The Proposal:**
Create a dedicated `show_sync_state` table to hold all internal flags and metadata used by the background workers.
- **`shows` table:** `id`, `title`, `release_year`, `overview`, `poster_url`, `provider_ids`, `popularity`, `imdb_id`, `tvdb_id`
- **`show_sync_state` table:** `show_id` (FOREIGN KEY), `metadata_cached`, `poster_cached`, `last_metadata_sync`, `last_poster_sync`, `created_at`, `updated_at`

**Implementation Considerations:**
- Requires migrating existing `poster_cached` and `metadata_cached` data to the new table.
- Requires updating the `get_unhydrated_*` SQLite queries in `CatalogStore` to `JOIN` the `show_sync_state` table.
- Requires verifying that the SQLite FTS5 search index triggers continue to function correctly when the domain table is updated independently of the sync state table.
- Ensures the core domain entity remains pristine and decoupled from ingestion state machines.

## 2. Continuous Ingestion & New Release Delta Sweeping (Connecting S0005, S0006, and S0007)
*Suggested by the Director during the S0005 architectural review.*

**The Problem:**
Initial catalog ingestion (S0004) and episode prefetching (S0005) operate on a "first-fill" model. Once a series is marked `episodes_status = Completed (2)`, the background worker considers it hydrated and does not automatically re-check for newly released seasons or episodes aired after initial ingestion.

**The Proposal:**
Establish a tiered continuous lifecycle synchronization strategy to detect and ingest new releases without brute-force polling all 10,000+ catalog shows:
1. **Global Delta Sweeper via TMDB Changes API (`/3/tv/changes`):**
   - TMDB publishes a daily changelog of TV series IDs modified in the previous 24 hours.
   - A daily background worker queries `GET /3/tv/changes?start_date={yesterday}&end_date={today}`.
   - Cross-references returned IDs with local SQLite: `SELECT id FROM shows WHERE id IN (...)`.
   - For matches where the show status is not `Ended`/`Canceled`, resets `episodes_status = Pending (0)` so `EpisodePrefetcher` automatically re-hydrates new seasons and episodes.
2. **Watchlist Priority Sweeper (S0007 - T02):**
   - High-frequency priority check specifically for series in the user's `watchlist` marked as `Returning Series`.
   - Cross-references upcoming UK release drops from TVMaze and TMDB against active watchlist entries to flag imminent premieres and trigger proactive season ingestion.
3. **Strict Zero-Network UI Invariant (Air-Gapped Navigation):**
   - Navigating anywhere in the application (including opening Show Detail, viewing the Home Dashboard, or browsing Watchlist) SHALL NEVER trigger an HTTP request to an external API.
   - All page views read exclusively from local SQLite in <10ms.
   - External updates remain strictly isolated to decoupled, asynchronous background batch jobs (e.g. daily delta sweep or seeder) that write to SQLite and exit. The UI is completely unaffected if the machine is offline.

**Implementation Considerations:**
- Connects S0005 storage schemas directly into S0006 (Show Detail SQLite Store) and S0007 (Upcoming Drops & Delta Sweeper).
- Preserves battery and bandwidth by filtering TMDB `/tv/changes` locally rather than sending outbound requests per show.
- Respects show status (`Ended` vs `Returning Series`) to eliminate unnecessary network traffic on completed series.
- Ensures the application remains 100% functional, responsive, and complete offline without external API dependencies.

## 3. Native `next_episode_to_air` Caching & Upcoming Release Surfacing (S0006 & S0007)
*Suggested by the Director during the S0005 architectural review.*

**The Opportunity:**
When fetching show details from TMDB (`GET /3/tv/{id}`), TMDB natively provides a top-level `next_episode_to_air` object containing the upcoming `air_date`, `season_number`, `episode_number`, and `name`.

**The Proposal:**
Formalize `next_episode_to_air` as a first-class citizen in the local database schema and UI presentation:
- **Database Schema:** Add `next_episode_air_date TEXT`, `next_episode_season INTEGER`, `next_episode_number INTEGER`, `next_episode_name TEXT` to the SQLite schema (`show_details` or `shows`).
- **DTOs (`crates/shared`):** Add `NextEpisodeAirInfo { pub air_date: String, pub season_number: u32, pub episode_number: u32, pub name: String }` to `RichShowDetail` and `ShowProgress`.
- **UI Impact Across the System:**
  - **"Up Next" on Pure Cards:** If a user has completed all currently aired episodes, but a new season/episode is scheduled, the card renders a clear subtitle: `"S3 Drops 15 Nov"` instead of a blank or completed state.
  - **Show Detail Hub (S0006):** Displays a prominent "Next Episode Airing" banner in the hero with countdown/air date.
  - **Upcoming Drops (S0007):** Enables zero-cost local aggregation of upcoming drop dates for tracked shows without needing external network calls.
