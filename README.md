<p align="center">
  <img src="docs/assets/tellywatch-logo.png" alt="TellyWatch Logo" width="550" />
</p>

<p align="center">
  <strong>Local-First, Privacy-Focused Personal TV Series Tracker &amp; Discovery Engine</strong>
</p>

<p align="center">
  <a href="https://github.com/lbertrand/tellywatch/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/lbertrand/tellywatch/ci.yml?branch=main&label=CI&style=flat-square" alt="CI Status" /></a>
  <a href="https://github.com/lbertrand/tellywatch/releases"><img src="https://img.shields.io/github/v/release/lbertrand/tellywatch?style=flat-square" alt="Latest Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT License" /></a>
  <a href="https://lbertrand.github.io/tellywatch/"><img src="https://img.shields.io/badge/website-GitHub%20Pages-6366F1?style=flat-square" alt="Website" /></a>
</p>

<p align="center">
  <a href="https://lbertrand.github.io/tellywatch/">Website</a> •
  <a href="https://github.com/lbertrand/tellywatch/releases">Releases</a> •
  <a href="CHANGELOG.md">Changelog</a> •
  <a href="#key-features">Key Features</a> •
  <a href="#install">Install</a> •
  <a href="#quick-start">Quick Start</a> •
  <a href="#uk-provider-localization">UK Localization</a>
</p>

---

## Vision

**TellyWatch** is a local-first, privacy-focused TV series tracker and discovery engine designed for media enthusiasts who want complete ownership over their viewing history, sub-millisecond local performance, full offline usability, and accurate UK broadcast & streaming release schedules.

Combining the visual polish of modern streaming platforms with a high-performance **100% Rust** stack, running `tellywatch` launches a lightweight local backend and automatically opens a cinematic, responsive **Leptos WebAssembly (WASM)** Web UI in your browser.

---

## Key Features

* **Local-First & Privacy Focused:** All viewing history, watchlist items, and search indices remain strictly local on your machine (`~/.tellywatch/tellywatch.db`). No cloud tracking, telemetry, or user profiling.
* **Single-Binary Standalone Executable:** Embedded Leptos WASM Web UI and SQLite database engine bundled inside a single binary (`tellywatch`). Starts instantly and launches your system browser.
* **Unified Background Sync Pipeline:** Automated 24-hour daily synchronization that runs completely in the background without blocking the UI:
  * **Step 0**: Watch Provider synchronization (UK streaming tiers, linear networks, and deep links).
  * **Step 1**: TMDB Daily Cumulative Export Snapshot seeder (bypassed with instant sync on manual trigger).
  * **Steps 2 & 3 (Concurrent)**: TMDB Delta Sweeper (`/3/tv/changes`), Trending UK Refresher (`/3/trending/tv/week` filtered against user subscriptions), 14-day TVMaze UK linear + web schedule sync (with news bulletin filtering & stale-row pruning), UK XMLTV EPG sync, optional Movie of the Night Streaming Availability API sync, and watchlist season watch-provider sweeps, followed by a post-sync SQLite WAL truncation checkpoint.
* **High-Throughput Priority Worker Pool:** Single persistent prioritized job queue (`tmdb_jobs`):
  * Priority 100 for user-initiated clicks and detail views.
  * Priority 10 for automated daily delta updates and catalog backfills.
  * 16-worker async concurrency draining thousands of show and season hydration records in minutes.
* **Sub-Millisecond Offline Search & Zero-Latency UI:** All UI interactions (search dropdowns, show hubs, watchlists, filters, calendar) read directly from local SQLite with FTS5 (`< 10ms`), completely decoupling UI performance from external API latency.
* **UK Streaming & Broadcast Localization:** Native availability badges and filter controls tailored specifically to the UK market (BBC iPlayer, ITVX, Channel 4, Channel 5, UKTV Play / U, Sky TV, NOW, Netflix UK, Disney+ UK, Apple TV+ UK, Prime Video UK, Paramount+, HBO Max, Discovery+, and MGM+).
* **Tabbed Settings & Custom Subscriptions:** Settings are organized into **Subscriptions**, **APIs & Feeds**, **Catalog**, and **Backup** tabs — configure active UK providers (Free-to-Air, Streaming & Pay TV, and a collapsible Niche tier), optional Movie of the Night (direct or RapidAPI) and custom XMLTV EPG feeds, catalog sync, and backups.
* **Ignored Shows (`#ignored`):** Hide unwanted or recurring shows in one click from Home, Schedule, or Show Detail pages, manage and unignore them in the dedicated **Ignored** tab, and include them automatically in Tier 1 Google Drive backups.
* **14-Day UK Release Calendar & Up Next Queue:** Automatically calculates the next unwatched episode for active series and displays upcoming UK broadcast drops.
* **Optional BYO Google Drive Backup:** Keep everything strictly local, or optionally connect your own Google OAuth client in Settings for automated dual-tier backups to your own Google Drive.

---

## Tech Stack

```
 ┌─────────────────────────────────────────────────────────────┐
 │                    TellyWatch Executable                    │
 │                                                             │
 │   ┌───────────────────────────┐                             │
 │   │  Leptos Web UI (WASM)     │ (100% Shared Rust DTOs)     │
 │   └─────────────┬─────────────┘                             │
 │                 │ HTTP / REST JSON                          │
 │                 ▼                                           │
 │   ┌───────────────────────────┐                             │
 │   │  Axum HTTP Server (Rust)  │ (Port 127.0.0.1:9090)        │
 │   └─────────────┬─────────────┘                             │
 │                 │ Direct Query (< 10ms)                     │
 │                 ▼                                           │
 │   ┌───────────────────────────┐                             │
 │   │  SQLite + FTS5 Database   │ (~/.tellywatch/tellywatch.db)│
 │   └───────────────────────────┘                             │
 └─────────────────────────────────────────────────────────────┘
```

* **Frontend**: [Leptos](https://leptos.dev/) (Rust WebAssembly)
* **Backend**: [Axum](https://github.com/tokio-rs/axum) (Rust Async Web Framework)
* **Database**: SQLite with FTS5 Full-Text Search
* **Metadata Adapters**:
  * **TMDB API**: Primary catalog, posters, backdrops, and JustWatch UK provider data.
  * **TVMaze API**: Zero-cost 14-day UK linear broadcast & web schedule sync (`country=GB`) with IMDb show linking.
  * **UK XMLTV EPG**: Linear UK broadcast programme enrichment combining Open-EPG and 7-day Freeview XMLTV feeds (overridable via `TELLYWATCH_XMLTV_URL` or Settings).
  * **Movie of the Night Streaming Availability API**: Optional BYO free-tier key for upcoming UK SVOD and NOW streaming drops.

---

## Documentation

Detailed documentation is available in [`CHANGELOG.md`](CHANGELOG.md) and the [`docs/`](docs/) directory (original design documents):

* **[Changelog](CHANGELOG.md)** — Release history and notable changes.
* **[Product Requirements Document (PRD)](docs/prd.md)** — Original vision, functional requirements, user persona, and scope breakdown.
* **[Architecture Reference Document (ARD)](docs/ard.md)** — Original database schema, REST API specification, Leptos component tree, and architecture notes.

---

## UK Provider Localization

TellyWatch is built from the ground up for UK viewers. You can select your active subscriptions in the Settings page:

| Provider | Type | Direct Links / Search Fallbacks |
| :--- | :--- | :--- |
| **Sky TV** | Pay TV / Broadcast | Deep link & Sky Go search |
| **BBC iPlayer** | Free-to-Air Broadcast | BBC iPlayer direct playback |
| **ITVX** | Free-to-Air Broadcast | ITVX show link |
| **Channel 4** | Free-to-Air Broadcast | All4 / Channel 4 direct link |
| **Channel 5** | Free-to-Air Broadcast | My5 / Channel 5 direct link |
| **UKTV Play (U)** | Free-to-Air Broadcast | U / UKTV Play direct link |
| **Netflix UK** | Streaming | Netflix direct title launch |
| **Disney+ UK** | Streaming | Disney+ direct playback link |
| **Apple TV+ UK** | Streaming | Apple TV+ direct link |
| **Prime Video UK** | Streaming | Amazon Prime Video direct link |
| **NOW** | Pay TV / Streaming | NOW TV direct show link |
| **Paramount+** | Streaming | Paramount+ UK direct link |
| **HBO Max** | Streaming | HBO Max direct / search link |
| **Discovery+** | Streaming | Discovery+ UK direct link |
| **MGM+** | Streaming | MGM+ direct / search link |

---

## Install

### Shell Installer (macOS & Linux)

```sh
curl -fsSL https://lbertrand.github.io/tellywatch/install.sh | sh
```

### Pre-built Binaries (macOS, Linux, Windows)

Download the latest archive and `SHA256SUMS.txt` from [GitHub Releases](https://github.com/lbertrand/tellywatch/releases).

---

## Quick Start

### Prerequisites (Building from Source)
* [Rust toolchain](https://www.rust-lang.org/) (stable, with `wasm32-unknown-unknown` target):
  ```bash
  rustup target add wasm32-unknown-unknown
  ```
* [Trunk](https://trunkrs.dev/) (WASM web application bundler for Rust):
  ```bash
  cargo install --locked trunk
  ```

### Running Locally

```bash
# Clone the repository
git clone https://github.com/lbertrand/tellywatch.git
cd tellywatch

# Run in development mode (automatically builds the WASM frontend, launches Axum, and opens your browser)
cargo run
```

On first launch, if no TMDB API key is configured in `~/.tellywatch/tellywatch.toml`, TellyWatch will display a quick onboarding modal in the Web UI to enter your free key.

### Building for Release

```bash
cargo build --release
# Standalone binary produced at: target/release/tellywatch

# Or install directly onto your $PATH (~/.cargo/bin/tellywatch):
cargo install --path crates/backend
```

### CLI Options & Environment Variables

* `tellywatch --port <PORT>` (`-p <PORT>`) — Bind to a custom local port (default `9090`, fallback `PORT` env var).
* `tellywatch --no-browser` (`--headless`) — Start the server without launching the system browser.
* `tellywatch --help` / `tellywatch --version` — Print usage or version information.
* `TELLYWATCH_DB_PATH` — Override the SQLite database path (default `~/.tellywatch/tellywatch.db`).
* `TELLYWATCH_XMLTV_URL` — Override the default UK XMLTV EPG feed URLs (supports comma-separated URLs).

### Optional Cloud Backup

TellyWatch ships with **no hardcoded OAuth credentials** and keeps your data strictly local by default. If you want automated backups, you can optionally enter your own Google OAuth 2.0 Client ID and Secret in Settings to enable dual-tier Google Drive snapshots (debounced user-data sync and full SQLite DB recovery).

---

## Acknowledgements & Attribution

* **TMDB:** This product uses the TMDB API but is not endorsed or certified by TMDB.
* **TVMaze:** UK linear broadcast schedule data powered by [TVMaze](https://www.tvmaze.com/) under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
* **Movie of the Night:** Upcoming UK streaming release data provided by the [Movie of the Night Streaming Availability API](https://www.movieofthenight.com/about/api).

---

## License

Distributed under the MIT License. See [`LICENSE`](LICENSE) for more information.
