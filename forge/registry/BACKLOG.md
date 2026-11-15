# Architecture Backlog & Deferred Work

This document tracks architectural improvements, technical debt, and refactoring ideas that were deferred from active specifications to keep their scope focused. These items serve as seeds for future specifications.

## 1. Database State Normalization (Retired / Superseded by S0011)
*Suggested by the Director during the S0009 architectural review; reviewed prior to S0007 execution.*
*Status: RETIRED / SUPERSEDED BY S0011 (Migrations 0029–0036).*

**Resolution Note:**
Migrations `0029`–`0031` removed the multi-column sync flags (`poster_status`, `metadata_status`, `episodes_status`) from `shows`, and migrations `0032`–`0036` consolidated all background hydration scheduling and retry state into the single `tmdb_jobs` queue table. Splitting `shows` into a `show_sync_state` companion table for those retired flags is no longer needed.

**Original Problem (Historical Context):**
Previously, the core domain `shows` table contained both pure business data (`id`, `title`, `overview`, `poster_url`, `imdb_id`) and internal background worker state flags (`metadata_status`, `poster_status`, `episodes_status`, `priority`, `needs_update`, `last_attempted_at`, `created_at`, `updated_at`), coupling the domain entity to background synchronization machinery and firing SQLite FTS5 update triggers on internal worker state mutations.

## 2. Continuous Ingestion & New Release Delta Sweeping (Connecting S0005, S0006, S0007, and S0011)
*Suggested by the Director during the S0005 architectural review.*
*Status: COMPLETED (Delivered across S0006, S0007, and S0011 unified `tmdb_jobs` queue).*

**The Problem:**
Initial catalog ingestion (S0004) and episode prefetching (S0005) operated on a "first-fill" model without automatically re-checking hydrated shows for newly released seasons or episodes aired after initial ingestion.

**The Solution Delivered:**
Established a tiered continuous lifecycle synchronization strategy to detect and ingest new releases without brute-force polling all 10,000+ catalog shows:
1. **Global Delta Sweeper via TMDB Changes API (`/3/tv/changes`):**
   - **Implemented in S0006 & S0011:** `crates/engine/src/tmdb/changes.rs` implements `fetch_changed_show_ids(&self, start_date, end_date)` to query TMDB changes across all pagination and enqueues changed shows into the unified `tmdb_jobs` priority queue.
   - **Integrated in S0007 & S0011:** Automated 24h background sync loop connects `TmdbChangesClient` and `push_tmdb_jobs_batch` directly into `WorkerCoordinator`.
2. **Watchlist Priority Cross-Referencing (S0007 - T02):**
   - High-frequency priority check specifically for series in the user's `watchlist`.
   - Cross-references upcoming UK release drops against active watchlist entries to flag imminent premieres and trigger proactive season ingestion.
3. **Strict Zero-Network UI Invariant (Air-Gapped Navigation):**
   - **Implemented in S0006 & S0007 (Invariant P-1/P-3):** Navigating anywhere in the application (including opening Show Detail, viewing the Home Dashboard, or browsing Watchlist) read-serves metadata exclusively from local SQLite in <10ms.
   - Background sync jobs remain decoupled from interactive UI browsing.

## 3. Native `next_episode_to_air` Caching & Upcoming Release Surfacing (S0006 & S0007)
*Suggested by the Director during the S0005 architectural review.*
*Status: COMPLETED (Delivered in S0006 & S0007).*

**The Opportunity:**
When fetching show details from TMDB (`GET /3/tv/{id}`), TMDB natively provides a top-level `next_episode_to_air` object containing the upcoming `air_date`, `season_number`, `episode_number`, and `name`.

**The Solution Delivered in S0006 & S0007:**
Formalized `next_episode_to_air` as a first-class citizen in the local database schema and UI presentation:
- **Database Schema (Implemented in S0006):** Migration `0017_show_details.sql` added `next_episode_air_date TEXT`, `next_episode_season INTEGER`, `next_episode_number INTEGER`, `next_episode_name TEXT`, and `next_episode_to_air TEXT` to the `show_details` SQLite schema.
- **DTOs (`crates/shared` - Implemented in S0006):** `NextEpisodeAirInfo { pub air_date: String, pub season_number: u32, pub episode_number: u32, pub name: String }` added to `crates/shared/src/models/details.rs` and integrated into `RichShowDetail`.
- **TMDB Hydration & SQLite Store (Implemented in S0006):** `parse_next_episode_to_air` in `crates/engine/src/tmdb/details.rs` parses the native payload during 1-call hydration, and `crates/engine/src/sqlite/details.rs` reads/writes the record atomically.
- **UI Impact Across the System (Delivered in S0007 - T05):**
  - **Show Detail Hub (T05):** Displays a prominent "Next Episode Airing" banner in `HeroBanner` with countdown and formatted air date.
  - **"Up Next" on Pure Cards (T05):** If a user has completed all currently aired episodes, but a new season/episode is scheduled, the card renders a clear subtitle (`Drops ...`).
  - **Upcoming Drops (T01/T06):** Enables zero-cost local aggregation of upcoming drop dates for tracked shows without needing external network calls.

## 4. Cloudflare Edge Deployment & Queue-Driven Background Ingestion (Experiment Seed)
*Suggested by the Director during the S0005 architectural review.*
*Status: Post-Core Milestone Exploration (Target: Post-v1.0).*

**The Opportunity:**
Because TellyWatch is built on **SQLite, FTS5 search, sub-10ms queries, and static Leptos WASM**, its architecture maps directly to Cloudflare's serverless edge ecosystem. Deploying to Cloudflare enables an always-on, multi-device personal tracker without requiring a home server, VPS, or Docker host, operating 100% within Cloudflare's generous Free Tier ($0/month).

**The Proposed Edge Architecture:**
1. **Frontend (Cloudflare Pages):**
   - Host the compiled Leptos CSR WASM bundle (`.wasm`, `.js`, `.css`) globally on 300+ edge data centers with zero cold start.
2. **Database (Cloudflare D1):**
   - Use Cloudflare D1 (native serverless SQLite at the edge) with FTS5 virtual tables.
   - Executes the identical SQLite schema migrations (`0001` to `0036`). Total database footprint (~50–100MB) fits well under D1's 5 GB free limit.
3. **Poster & Backdrop Artwork (Direct TMDB CDN Delivery):**
   - Resolve artwork paths directly to `image.tmdb.org` URLs in the frontend, eliminating local binary asset storage (`cached_images`) and R2 bucket egress/storage overhead.
4. **Queue-Driven Background Ingestion (Unified `tmdb_jobs` Queue):**
   - **Producer (Cron Trigger):** A daily scheduled worker (03:00 UTC) queries TMDB `/tv/changes` and enqueues modified show IDs into the unified `tmdb_jobs` queue table in `<20ms`, eliminating serverless CPU timeout risks.
   - **Consumer Worker (Rate-Limit Defense):** Consumes `tmdb_jobs` items in controlled batches (e.g. 5 shows). Automatically handles TMDB `429 Too Many Requests` using exponential backoff retries.
   - **Free Plan Native Support:** On the purely free plan without Workers Paid ($5/mo), the SQLite `tmdb_jobs` table in D1 already acts as the persistent priority queue polled by the Cron trigger.
5. **Private Access Control (Cloudflare Zero Trust):**
   - Put Cloudflare Access in front of the domain for free (up to 50 users), providing one-time email PIN login to keep personal tracking private on the open web.

**Lean Native Wrangler Pipeline (Zero-Overhead & YAGNI-Compliant):**
- **Simplicity Over Heavy IaC Tooling (RE-33 YAGNI):**
  - OpenTofu/Terraform is massive overkill for a personal project with 1 database. It adds external state management (`.tfstate`), S3 backend configuration, and a separate binary toolchain.
  - **Wrangler already provides native, idempotent deployment out-of-the-box:**
    1. **Idempotent Resource Provisioning:**
       A simple bootstrap check ensures edge D1 resources exist without crashing if they already do:
       ```bash
       npx wrangler d1 create tellywatch-db 2>/dev/null || true
       ```
    2. **Native Idempotent Schema Migrations:**
       `npx wrangler d1 migrations apply tellywatch-db --remote`
       (Wrangler maintains a native `d1_migrations` table inside D1 and only executes newly added SQL migration scripts, exactly like local `sqlx migrate`).
    3. **Auto-Provisioned Deployments:**
       - `npx wrangler pages deploy dist --project-name=tellywatch` automatically provisions the Pages project on first run and deploys the Leptos WASM bundle globally.
       - `npx wrangler deploy` publishes the Worker API, automatically binds the D1 database, and registers the 03:00 UTC Cron triggers specified in `wrangler.toml`.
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
