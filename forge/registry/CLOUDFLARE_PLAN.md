# Cloudflare Edge Deployment & Queue-Driven Background Ingestion

*Suggested by the Director during the S0005 architectural review.*
*Status: Post-Core Milestone Exploration (Target: Post-v1.0).*

## The Opportunity

Because TellyWatch is built on **SQLite, FTS5 search, sub-10ms queries, and static Leptos WASM**, its architecture maps directly to Cloudflare's serverless edge ecosystem. Deploying to Cloudflare enables an always-on, multi-device personal tracker without requiring a home server, VPS, or Docker host, operating 100% within Cloudflare's generous Free Tier ($0/month).

## The Proposed Edge Architecture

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

## Lean Native Wrangler Pipeline (Zero-Overhead & YAGNI-Compliant)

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

## Implementation Considerations (Deferred to Post-Core Milestones)

- Keep pure business logic (`shared` models, up-next math, BBFC parsing) independent of the runtime host so it can compile to both native desktop binaries and Cloudflare WASM Workers (`worker-rs`).
- Enables multi-device continuity (phone, tablet, laptop) while preserving the exact same SQLite data model.
