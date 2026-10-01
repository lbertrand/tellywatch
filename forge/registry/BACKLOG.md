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
