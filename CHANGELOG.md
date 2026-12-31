# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.1.6] - 2026-12-30

### Changed
- **Pre-Indexed EPG Matching & Parallel Dashboard Assembly:** Added `ShowEpisodeMatcher` (`crates/engine/src/pure/xmltv.rs`) with inverted token postings, pushed the 540-day rerun cutoff into SQL and split numbered-only vs. unnumbered episode fetches in `crates/engine/src/sqlite/epg.rs` (offloaded via `spawn_blocking`), shared single EPG/streaming/watched/ignored/watchlist fetches concurrently via `tokio::try_join!` in `crates/engine/src/sqlite/dashboard.rs`, and deferred the initial boot-time `DailySyncService` run by 3 seconds (`crates/backend/src/worker/daily_sync.rs`, `crates/backend/src/main.rs`).
- **Lean Watchlist/Dashboard Payloads & Parallel Availability Resolution:** Added `skip_serializing_if = "BTreeMap::is_empty"` on `ShowAvailability::episode_status` (`crates/shared/src/models/availability.rs`), stripped unused `episode_status` maps in `get_watchlist_handler` and `get_dashboard_handler`, parallelized chunk/SQL queries and offloaded resolution in `crates/engine/src/sqlite/availability.rs`, and removed redundant sorting, full-vector cloning, and Active-grid DOM teardown on accordion toggles in `WatchlistView` (`crates/frontend/src/components/watchlist/`).

### Fixed
- **Ignored Page Search Focus & Redundant Refetch:** Moved `IgnoredContentBody`'s controls panel outside the filtered-memo closure (`crates/frontend/src/components/ignored.rs`) so typing in the search bar no longer recreates `<input>` or drops focus, and removed the redundant background `/api/v1/dashboard` refetch on unignore.
- **Worker Summary Error Reporting:** Updated `run_summary_logger` (`crates/backend/src/worker/pool.rs`) to report per-interval error deltas alongside session totals (`+N errors (M total)`) instead of repeating cumulative `errors: cat=N` on clean intervals.

## [1.1.5] - 2026-12-28

### Fixed
- **Safe Whole-Season Pruning:** Added `ShowDetailStore::delete_season_if_unwatched` and `prune_removed_seasons` in `crates/engine/src/sqlite/details.rs`, plus HTTP `404` cleanup in `execute_season_hydration` (`crates/backend/src/worker/pool.rs`), so seasons removed completely on TMDB are pruned (cascading their `episodes`) only when they have no `user_watch_history` rows.

## [1.1.4] - 2026-12-28

### Fixed
- **Zero-Episode Season Pruning:** Extended per-season episode pruning in `upsert_seasons_and_episodes` (`crates/engine/src/sqlite/details.rs`) with `prune_empty_seasons` so single-season re-hydrations (`upsert_season_and_episodes`) also prune stale local episode rows when TMDB reduces a season to `0` episodes, while leaving `upsert_rich_show_detail` with empty episode slices untouched.

## [1.1.3] - 2026-12-28

### Fixed
- **Per-Season Deleted-Episode Pruning:** Updated `upsert_seasons_and_episodes` in `crates/engine/src/sqlite/details.rs` to prune episodes removed/reverted upstream on TMDB per hydrated season in chunks of 200 without affecting other seasons, empty-episode upserts, or `user_watch_history` on surviving episodes.

## [1.1.2] - 2026-12-27

### Changed
- **Release Build WASM Reuse:** Added `TELLYWATCH_PREBUILT_DIST_DIR` support in `crates/backend/build.rs` and updated `.github/workflows/release.yml` to compile Trunk WASM once per Unix release runner instead of rebuilding it for each macOS target architecture.
- **SQLite WAL Truncation:** Added `SqliteEngine::wal_checkpoint_truncate()` (`PRAGMA wal_checkpoint(TRUNCATE)`) invoked at the end of daily sync and during clean server shutdown to reclaim WAL disk space.

### Fixed
- **TVMaze News Filtering & Stale Row Pruning:** Filtered TVMaze `type == "News"` bulletins (such as daily news broadcasts) during schedule ingestion and atomically replaced current/future `tvmaze_%` schedule rows while pruning expired TVMaze rows older than 2 days.

## [1.1.1] - 2026-12-27

### Changed
- **4-Tab Settings Layout:** Reorganized Settings (modal and standalone page) into **Subscriptions**, **APIs & Feeds**, **Catalog**, and **Backup** tabs with `#settings/{subscriptions,apis,catalog,backup}` deep-linking, updated Google OAuth callback redirect (`/#settings/backup`), and pinned legal attribution footer.
- **Compact APIs & Feeds and Backup Cards:** Split UK Schedule Feeds into uniform compact cards (**Streaming Availability API** and **UK TV Guide (XMLTV EPG)** with collapsible custom feed URLs), tightened the **TMDB Configuration** card with inline actions, and reorganized **Cloud Backup & Sync (Google Drive)** into dedicated Connection (collapsible OAuth credentials when connected), Sync & Backup (per-tier action buttons), and Recovery cards.

### Fixed
- **Settings Tab Dividers:** Removed duplicate top border dividers and excess vertical spacing when sections appear first inside `.settings-tab-panel`.

## [1.1.0] - 2026-12-27

### Added
- **Streaming Availability API v4 Integration (BYO Free Key):** Added optional Movie of the Night Streaming Availability API v4 (`/changes`) sync for `country=gb` (`show`/`season`/`episode`), supporting both direct (`X-API-Key`) and RapidAPI (`X-RapidAPI-Key`) modes, 24-hour cooldown caching, an isolated 10-page `now` episode pass with UTC-day boxset flood skipping, bidirectional `sky_tv` ↔ `now_tv` subscription matching at read time, and an independent `streaming_upcoming_drops` table (migration `0043`) merged at read/resolution time across Home Dashboard, Schedule, and Watchlist/Show Detail availability.
- **Multi-Feed 7-Day UK XMLTV EPG:** Expanded default UK EPG sync to combine `open-epg.com` and `dp247/Freeview-EPG` (7-day Freeview), supporting comma/newline-separated custom URLs and per-feed fault isolation so one failing feed never breaks healthy feeds or wipes cached programmes.
- **Dedicated Ignored Shows Tab (`#ignored`) & Persistence:** Added an independent `ignored_shows` table (migration `0044`), REST endpoints (`/api/v1/ignored`, `/api/v1/ignored/{id}`, `/api/v1/ignored/remove`), read-time filtering across Home (`Upcoming Drops`, `New Series Premieres`, `Trending in UK`) and Schedule (TVMaze, Streaming Availability, EPG), hover/hero ignore triggers, a Watchlist-styled `#ignored` card grid with search and one-click Unignore, and Tier 1 backup/restore inclusion.
- **Settings UI & Legal Attribution:** Added a `UK Streaming & EPG Feeds` card in Settings (`GET/POST /api/v1/config/streaming-availability`, `POST /api/v1/schedule/streaming-availability/sync`, and extended `GET /api/v1/config/epg`) plus Movie of the Night Streaming Availability API attribution in `AttributionFooter` (Settings modal and Settings page).

### Fixed
- **TVMaze 14-Day Inclusive Lookahead:** Changed TVMaze lookahead from 14 to 15 days (`0..=14`) so day +14 is fetched and matches the Dashboard's inclusive 14-day window.
- **Verified EPG Drops in Home Dashboard:** Surfaced positively matched, non-rerun `epg_programmes` entries in `Upcoming Drops` and `New Series Premieres` while excluding unnumbered repeats and >18-month-old syndication reruns.
- **ABC → Disney+ UK Dashboard Alignment:** Aligned `DashboardStore` candidate episode filtering with `ShowAvailabilityResolver`'s day-and-date ABC → Disney+ UK rule.
- **Cross-Source Episode Deduplication:** Deduplicated overlapping `(season, episode)` entries in `DropDeduplicator` and `ScheduleStore` so `total_episodes_in_window` never double-counts across TVMaze, Streaming Availability, and EPG.
- **Watched Episode Filtering & Watchlist Boxset Surfacing:** Excluded regular episodes already marked watched in `user_watch_history` from Home (`Upcoming Drops`, `New Series Premieres`) and Schedule (TVMaze, Streaming Availability, EPG), while surfacing unwatched back-catalogue boxset arrivals for shows on the user's watchlist.

## [1.0.5] - 2026-12-22

### Fixed
- **Amazon MX Player / Freevee Consolidation:** Mapped `Amazon MX Player`, `Amazon Freevee`, and `Freevee` into `prime_video_uk` and added migration `0042` to clean existing database tables and JSON arrays.
- **Show Detail Provider Badges:** Synthesized missing inferred UK providers (e.g. `HBO Max` for HBO series) into `provider_links` and visually dimmed unsubscribed services (`provider-badge-unsubscribed`) while keeping enabled subscriptions sorted first.
- **Tighter Day-and-Date SVOD Rules:** Prevented non-SVOD foreign networks and other-SVOD originals (e.g. `MGM+` shows with Netflix back-catalogue deals or `FOX` shows with Prime Video) from falsely claiming day-and-date SVOD releases for future seasons.

## [1.0.4] - 2026-12-22

### Fixed
- **Completed Show Season Sweep:** `ShowAvailability::seasons_needing_uk_provider_check()` now skips `Completed` shows and shows with no `next_to_watch` episode, avoiding unnecessary daily TMDB season watch-provider requests on finished shows.

## [1.0.3] - 2026-12-22

### Fixed
- **Tier 3 UK Provider Confirmation:** Broadened Tier 3 season-level `watch/providers` confirmation to all enabled canonical UK providers (`uktv_play`, `bbc_iplayer`, `itvx`, `channel4`, `channel5`, `discovery_plus`, etc.) sorted by display priority while keeping Sky/NOW label formatting.
- **Multi-Season Watch-Provider Sweep:** Added `ShowAvailability::seasons_needing_uk_provider_check` and updated the daily sync sweep and show-detail background check to inspect every unconfirmed regular season from `next_to_watch` up to the latest season.
- **Open-EPG Episode & Title Matching:** Extended EPG title prefix/tag stripping (`Brand New:`, `**Visually Signed**`, `(BSL)`, `(AD)`, `(S)`, etc.) and added `<desc>` episode-title prefix extraction (`"<Episode Title>: <Synopsis>"`) before synopsis-overlap matching.

### Changed
- **Release Workflow:** Combined `aarch64-apple-darwin` and `x86_64-apple-darwin` builds onto a single `macos-latest` runner to avoid parallel macOS arm64 runner acquisition timeouts.

## [1.0.2] - 2026-12-22

### Fixed
- **Homonym Schedule Isolation:** Restricted `schedule_items` title fallback in availability and dashboard queries to unlinked rows (`show_id IS NULL`) so homonym shows do not cross-match schedules from a different show.
- **Disambiguated Schedule Title Linking:** Ordered title-fallback subqueries in schedule insertion and filtered schedule queries by matching `provider_id`, `watchlist`, `release_year`, and `popularity`, and purged mislinked `tvmaze_%` homonym rows in migration `0041`.
- **National Geographic Wild Mapping:** Mapped `National Geographic Wild` to `disney_plus_uk` across the provider normalizer, TVMaze client, and migration `0041`.

## [1.0.1] - 2026-12-22

### Changed

- **Startup Logging:** Include the application version (`vX.Y.Z`) in the initial server startup log line.

### Fixed

- **Season 0 (`Specials`) Hydration:** Included Season 0 (`episode_count > 0`) during TMDB show hydration so specials (such as Christmas specials) are fetched and kept up to date, preserving TMDB's season name and falling back to `Specials` when omitted.
- **Show Detail Specials Tab:** Normalized empty or `Season 0` tab labels to `Specials` and updated Season 0 watch-toggle accessibility labels (`Mark Specials Watched` / `Specials Watched`), while continuing to exclude Season 0 from completion progress, `Caught Up`, and `Up Next`.
- **Tier 1 Backup Watch History:** Included Season 0 (`Specials`) episodes in Tier 1 user backup export and restore.

## [1.0.0] - 2026-12-20

Initial public release of **TellyWatch** — a local-first, privacy-focused TV series tracker and UK release schedule engine.

### Added

- **Single-Binary Architecture & Local Storage:** Standalone `tellywatch` executable bundling an Axum HTTP backend, SQLite WAL + FTS5 local database (`~/.tellywatch/tellywatch.db`), and embedded Leptos WebAssembly (WASM) UI with the Midnight dark theme.
- **First-Run Onboarding & Configuration:** Local TOML configuration (`~/.tellywatch/tellywatch.toml`), first-run onboarding modal with live TMDB API key validation, and a Settings modal for managing subscriptions, API keys, EPG feed, and cloud backups.
- **Unified UK Availability & Schedule Engine:** Tiered UK availability resolver combining UK XMLTV linear EPG feeds (`open-epg.com`, overridable via `TELLYWATCH_XMLTV_URL`), 14-day TVMaze UK linear and web schedules (`country=GB`) with IMDb show linking, and grouped UK TMDB watch providers across BBC iPlayer, ITVX, Channel 4, Sky TV, NOW, Netflix UK, Disney+ UK, Apple TV+ UK, Prime Video UK, Paramount+, HBO Max, MGM+, UKTV Play, and Discovery+.
- **Watchlist, Home Dashboard & Show Detail Hub:** Sub-10ms offline FTS5 predictive search, Up Next progress calculation, collapsible Caught Up section, 14-day UK release calendar strips, episode/season/series watch toggles, BBFC ratings, cast & trailers, and UK broadcaster deep links.
- **Background Sync & Priority Worker Pool:** Automated 24-hour daily sync pipeline (provider sync, TMDB daily export seeder, delta sweeper, trending UK refresher, TVMaze schedule sync, EPG & season watch-provider sweeps) backed by a 16-worker SQLite priority queue (`tmdb_jobs`).
- **Optional Dual-Tier Google Drive Cloud Backup:** Bring-your-own Google OAuth 2.0 loopback flow in Settings supporting debounced user-data sync and full SQLite snapshot (`VACUUM INTO`) backup and recovery.
- **CLI & GitHub Distribution:** `--port`/`-p`, `--no-browser`/`--headless`, `--parent-pid`, `--help`/`-h`, and `--version`/`-V` CLI flags; cross-platform GitHub Releases (macOS Apple Silicon & Intel, Linux x86_64, Windows x86_64) with SHA-256 checksums, POSIX `install.sh`, and GitHub Pages site.

[Unreleased]: https://github.com/lbertrand/tellywatch/compare/v1.1.6...HEAD
[1.1.6]: https://github.com/lbertrand/tellywatch/compare/v1.1.5...v1.1.6
[1.1.5]: https://github.com/lbertrand/tellywatch/compare/v1.1.4...v1.1.5
[1.1.4]: https://github.com/lbertrand/tellywatch/compare/v1.1.3...v1.1.4
[1.1.3]: https://github.com/lbertrand/tellywatch/compare/v1.1.2...v1.1.3
[1.1.2]: https://github.com/lbertrand/tellywatch/compare/v1.1.1...v1.1.2
[1.1.1]: https://github.com/lbertrand/tellywatch/compare/v1.1.0...v1.1.1
[1.1.0]: https://github.com/lbertrand/tellywatch/compare/v1.0.5...v1.1.0
[1.0.5]: https://github.com/lbertrand/tellywatch/compare/v1.0.4...v1.0.5
[1.0.4]: https://github.com/lbertrand/tellywatch/compare/v1.0.3...v1.0.4
[1.0.3]: https://github.com/lbertrand/tellywatch/compare/v1.0.2...v1.0.3
[1.0.2]: https://github.com/lbertrand/tellywatch/compare/v1.0.1...v1.0.2
[1.0.1]: https://github.com/lbertrand/tellywatch/compare/v1.0.0...v1.0.1
[1.0.0]: https://github.com/lbertrand/tellywatch/releases/tag/v1.0.0
