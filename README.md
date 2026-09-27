<p align="center">
  <img src="docs/assets/tellywatch-logo.png" alt="TellyWatch Logo" width="550" />
</p>

<p align="center">
  <strong>Local-First, Privacy-Focused Personal TV Series Tracker & Discovery Engine</strong>
</p>

<p align="center">
  <a href="#key-features">Key Features</a> •
  <a href="#tech-stack">Tech Stack</a> •
  <a href="#documentation">Documentation</a> •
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
* **Single-Binary Executable:** Embedded Leptos WASM Web UI and SQLite database engine bundled inside a single standalone executable file (`tellywatch`).
* **UK Streaming & Broadcast Localization:** Native availability badges and filter controls tailored specifically to the UK market (Sky TV, BBC iPlayer, ITVX, Channel 4, Netflix UK, Disney+ UK, Apple TV+, Prime Video UK, and NOW).
* **Custom Subscriptions Filter:** Configure the services you subscribe to in `/settings` so TellyWatch only recommends content available on channels you actually have access to.
* **Sub-Millisecond Offline Search:** SQLite FTS5 full-text search index allows sub-10ms title queries without requiring an active internet connection.
* **Expanded "Bobble" Hover Cards:** Interactive 2:3 poster cards with smooth hover scale-up, backdrop preview, maturity rating, and smart viewport edge collision detection.
* **14-Day UK Release Calendar & Up Next Queue:** Automatically calculates the next unwatched episode for active series and displays upcoming UK episode drops.
* **In-App & Desktop Launch Alerts:** Highlights "Dropping Today" banners and triggers native desktop alerts when tracked shows drop new episodes in the UK.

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
  * **TVMaze API**: Secondary zero-cost provider for 100% accurate UK broadcast schedule verification (`country=GB`).

---

## Documentation

Detailed documentation is available in the [`docs/`](docs/) directory:

* **[Product Requirements Document (PRD)](docs/prd.md)** — Vision, functional requirements, user persona, and scope breakdown.
* **[Architecture Reference Document (ARD)](docs/ard.md)** — Detailed database schema, REST API specification, Leptos component tree, and implementation roadmap.

---

## UK Provider Localization

TellyWatch is built from the ground up for UK viewers. You can select your active subscriptions in the Settings page:

| Provider | Type | Direct Links / Search Fallbacks |
| :--- | :--- | :--- |
| **Sky TV** | Pay TV / Broadcast | Deep link & Sky Go search |
| **BBC iPlayer** | Free-to-Air Broadcast | BBC iPlayer direct playback |
| **ITVX** | Free-to-Air Broadcast | ITVX show link |
| **Channel 4** | Free-to-Air Broadcast | All4 / Channel 4 direct link |
| **Netflix UK** | Streaming | Netflix direct title launch |
| **Disney+ UK** | Streaming | Disney+ direct playback link |
| **Apple TV+ UK** | Streaming | Apple TV+ direct link |
| **Prime Video UK** | Streaming | Amazon Prime Video direct link |
| **NOW** | Pay TV / Streaming | NOW TV direct show link |

---

## Quick Start

### Prerequisites
* [Rust toolchain](https://www.rust-lang.org/) (Cargo, `wasm32-unknown-unknown` target)
* `cargo-leptos` (for compiling the Leptos WebAssembly UI)

### Running Locally

```bash
# Clone the repository
git clone https://github.com/your-username/tellywatch.git
cd tellywatch

# Run in development mode (launches local server & opens browser)
cargo run --bin tellywatch
```

On first launch, if no TMDB API key is configured in `~/.tellywatch/tellywatch.toml`, TellyWatch will display a quick onboarding modal in the Web UI to enter your free key.

---

## License

Distributed under the MIT License. See `LICENSE` for more information.
