# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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

[Unreleased]: https://github.com/lbertrand/tellywatch/compare/v1.0.5...HEAD
[1.0.5]: https://github.com/lbertrand/tellywatch/compare/v1.0.4...v1.0.5
[1.0.4]: https://github.com/lbertrand/tellywatch/compare/v1.0.3...v1.0.4
[1.0.3]: https://github.com/lbertrand/tellywatch/compare/v1.0.2...v1.0.3
[1.0.2]: https://github.com/lbertrand/tellywatch/compare/v1.0.1...v1.0.2
[1.0.1]: https://github.com/lbertrand/tellywatch/compare/v1.0.0...v1.0.1
[1.0.0]: https://github.com/lbertrand/tellywatch/releases/tag/v1.0.0
