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
*Status: Partially Implemented in S0006 (Client & Storage Layer complete; Sweeper scheduling scoped for S0007).*

**The Problem:**
Initial catalog ingestion (S0004) and episode prefetching (S0005) operate on a "first-fill" model. Once a series is marked `episodes_status = Completed (2)`, the background worker considers it hydrated and does not automatically re-check for newly released seasons or episodes aired after initial ingestion.

**The Proposal & Implementation Status:**
Establish a tiered continuous lifecycle synchronization strategy to detect and ingest new releases without brute-force polling all 10,000+ catalog shows:
1. **Global Delta Sweeper via TMDB Changes API (`/3/tv/changes`):**
   - **Implemented in S0006:** `crates/engine/src/tmdb/changes.rs` implements `fetch_changed_show_ids(&self, start_date, end_date)` to query TMDB changes across all pagination.
   - **Implemented in S0006:** `crates/engine/src/sqlite/details.rs` implements `mark_show_stale_for_delta(&self, show_ids)` to flag modified titles with `needs_update = 1` and elevated `priority`.
   - Remaining: Automated daily timer loop connecting the client to the worker coordinator.
2. **Watchlist Priority Sweeper (S0007 - T02):**
   - High-frequency priority check specifically for series in the user's `watchlist` marked as `Returning Series`.
   - Cross-references upcoming UK release drops from TVMaze and TMDB against active watchlist entries to flag imminent premieres and trigger proactive season ingestion.
3. **Strict Zero-Network UI Invariant (Air-Gapped Navigation):**
   - **Implemented in S0006 (Invariant P-1):** Navigating anywhere in the application (including opening Show Detail, viewing the Home Dashboard, or browsing Watchlist) SHALL NEVER trigger an HTTP request to an external API.
   - All page views read exclusively from local SQLite in <10ms.
   - External updates remain strictly isolated to decoupled, asynchronous background batch jobs (e.g. daily delta sweep or seeder) that write to SQLite and exit. The UI is completely unaffected if the machine is offline.

**Implementation Considerations:**
- Connects S0005 storage schemas directly into S0006 (Show Detail SQLite Store) and S0007 (Upcoming Drops & Delta Sweeper).
- Preserves battery and bandwidth by filtering TMDB `/tv/changes` locally rather than sending outbound requests per show.
- Respects show status (`Ended` vs `Returning Series`) to eliminate unnecessary network traffic on completed series.
- Ensures the application remains 100% functional, responsive, and complete offline without external API dependencies.

## 3. Native `next_episode_to_air` Caching & Upcoming Release Surfacing (S0006 & S0007)
*Suggested by the Director during the S0005 architectural review.*
*Status: Backend & Storage 100% Implemented in S0006; UI Card Surfacing scoped for S0007.*

**The Opportunity:**
When fetching show details from TMDB (`GET /3/tv/{id}`), TMDB natively provides a top-level `next_episode_to_air` object containing the upcoming `air_date`, `season_number`, `episode_number`, and `name`.

**The Proposal & Implementation Status:**
Formalize `next_episode_to_air` as a first-class citizen in the local database schema and UI presentation:
- **Database Schema (Implemented in S0006):** Migration `0017_show_details.sql` added `next_episode_air_date TEXT`, `next_episode_season INTEGER`, `next_episode_number INTEGER`, `next_episode_name TEXT`, and `next_episode_to_air TEXT` to the `show_details` SQLite schema.
- **DTOs (`crates/shared` - Implemented in S0006):** `NextEpisodeAirInfo { pub air_date: String, pub season_number: u32, pub episode_number: u32, pub name: String }` added to `crates/shared/src/models/details.rs` and integrated into `RichShowDetail`.
- **TMDB Hydration & SQLite Store (Implemented in S0006):** `parse_next_episode_to_air` in `crates/engine/src/tmdb/details.rs` parses the native payload during 1-call hydration, and `crates/engine/src/sqlite/details.rs` reads/writes the record atomically.
- **UI Impact Across the System (Active in S0006 & S0007):**
  - **"Up Next" on Pure Cards (S0007):** If a user has completed all currently aired episodes, but a new season/episode is scheduled, the card renders a clear subtitle: `"S3 Drops 15 Nov"` instead of a blank or completed state.
  - **Show Detail Hub (S0006):** Displays a prominent "Next Episode Airing" banner in the hero with countdown/air date.
  - **Upcoming Drops (S0007):** Enables zero-cost local aggregation of upcoming drop dates for tracked shows without needing external network calls.

## 4. Cloudflare Edge Deployment & Queue-Driven Background Ingestion (Experiment Seed)
*Suggested by the Director during the S0005 architectural review.*

**The Opportunity:**
Because TellyWatch is built on **SQLite, FTS5 search, sub-10ms queries, and static Leptos WASM**, its architecture maps directly to Cloudflare's serverless edge ecosystem. Deploying to Cloudflare enables an always-on, multi-device personal tracker without requiring a home server, VPS, or Docker host, operating 100% within Cloudflare's generous Free Tier ($0/month).

**The Proposed Edge Architecture:**
1. **Frontend (Cloudflare Pages):**
   - Host the compiled Leptos CSR WASM bundle (`.wasm`, `.js`, `.css`) globally on 300+ edge data centers with zero cold start.
2. **Database (Cloudflare D1):**
   - Use Cloudflare D1 (native serverless SQLite at the edge) with FTS5 virtual tables.
   - Executes the identical SQLite schema migrations (`0001` to `0016`). Total database footprint (~50–100MB) fits well under D1's 5 GB free limit.
3. **Poster Artwork Vault (Cloudflare R2):**
   - Store cached poster and backdrop images in Cloudflare R2 (zero egress fees, 10 GB free tier).
4. **Queue-Driven Background Ingestion (Cloudflare Queues or D1 Queue Table):**
   - **Producer (Cron Trigger):** A daily scheduled worker (03:00 UTC) queries TMDB `/tv/changes` and enqueues modified show IDs in `<20ms`, eliminating serverless CPU timeout risks.
   - **Consumer Worker (Rate-Limit Defense):** Consumes queue items in controlled batches (e.g. 5 shows). Automatically handles TMDB `429 Too Many Requests` using native exponential backoff retries (`message.retry({ delaySeconds: 15 })`).
   - **Free Plan Queue Fallback:** On the purely free plan without Workers Paid ($5/mo), a simple SQLite table in D1 (`ingestion_queue`) acts as the priority queue polled by the Cron trigger.
5. **Private Access Control (Cloudflare Zero Trust):**
   - Put Cloudflare Access in front of the domain for free (up to 50 users), providing one-time email PIN login to keep personal tracking private on the open web.

**Lean Native Wrangler Pipeline (Zero-Overhead & YAGNI-Compliant):**
- **Simplicity Over Heavy IaC Tooling (RE-33 YAGNI):**
  - OpenTofu/Terraform is massive overkill for a personal project with 1 database and 1 bucket. It adds external state management (`.tfstate`), S3 backend configuration, and a separate binary toolchain.
  - **Wrangler already provides native, idempotent deployment out-of-the-box:**
    1. **Idempotent Resource Provisioning:**
       A simple 4-line bootstrap check ensures edge resources exist without crashing if they already do:
       ```bash
       npx wrangler r2 bucket create tellywatch-posters 2>/dev/null || true
       npx wrangler d1 create tellywatch-db 2>/dev/null || true
       ```
    2. **Native Idempotent Schema Migrations:**
       `npx wrangler d1 migrations apply tellywatch-db --remote`
       (Wrangler maintains a native `d1_migrations` table inside D1 and only executes newly added SQL migration scripts, exactly like local `sqlx migrate`).
    3. **Auto-Provisioned Deployments:**
       - `npx wrangler pages deploy dist --project-name=tellywatch` automatically provisions the Pages project on first run and deploys the Leptos WASM bundle globally.
       - `npx wrangler deploy` publishes the Worker API, automatically binds the D1 database, R2 bucket, and registers the 03:00 UTC Cron triggers specified in `wrangler.toml`.
    4. **Zero Trust Access:**
       Configured once in 60 seconds via the Cloudflare web console (or a single curl to the `/access/apps` REST API), locking the app behind a personal email-OTP prompt forever.
  - **CI/CD Integration (`.github/workflows/deploy.yml`):**
    - **Specification-Gated Deployments (No Micro-Deploys):**
      Instead of deploying on every individual task commit (which creates churn, partial feature states, and wastes CI minutes), deployment triggers strictly when a complete specification is finished and tagged (e.g. `git tag v0.5.0` or `push: tags: ['v*']`):
      * Intermediate task commits to `main` remain lightweight (local verification or test-only checks).
      * Tagging a finished specification triggers the end-to-end edge pipeline: builds Leptos WASM, applies D1 migrations, updates the Worker API, and publishes globally.
      * Keeps monthly CI compute under 10 minutes total while guaranteeing production only ever runs complete, verified milestone releases.
    - **Minimal Runner Stack:** On release tag, GitHub Actions only needs Node.js, Rust/WASM toolchain, and `wrangler`. Zero Terraform state, zero cloud locking issues, and zero maintenance overhead.

**Implementation Considerations (Deferred to Post-Core Milestones):**
- Keep pure business logic (`shared` models, up-next math, BBFC parsing) independent of the runtime host so it can compile to both native desktop binaries and Cloudflare WASM Workers (`worker-rs`).
- Enables multi-device continuity (phone, tablet, laptop) while preserving the exact same SQLite data model.
