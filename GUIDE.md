# Guide

## Table of Contents

- [Prerequisites](#prerequisites)
- [Project Layout](#project-layout)
- [Build the Frontend](#build-the-frontend)
- [Run Frontend Locally](#run-frontend-locally)
- [Run Backend Locally](#run-backend-locally)
- [3D IFC Viewer](#3d-ifc-viewer)
- [Apply the Database Migrations](#apply-the-database-migrations)
- [Build the Backend](#build-the-backend)
- [Build for Release](#build-for-release)
- [Run Tests](#run-tests)
- [Run Linting](#run-linting)
- [Troubleshooting](#troubleshooting)
- [Deploy the Backend](#deploy-the-backend)
- [Preview Deployments](#preview-deployments)

---

## Prerequisites

- [Rust](https://www.rust-lang.org/) — nightly, pinned by `rust-toolchain.toml` with the `rust-src` component (the frontend rebuilds the wasm standard library for atomics)
- `wasm32-unknown-unknown` target
- [Trunk](https://trunkrs.dev/)
- [Node.js](https://nodejs.org/) and `npx` (for Wrangler)
- `worker-build` (for the backend)
- [`just`](https://github.com/casey/just), `cargo-machete`, and `cargo-deny` for the full validation suite

Install Rust via [rustup](https://rustup.rs/):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup toolchain install nightly --component rust-src
rustup target add wasm32-unknown-unknown
```

Install Trunk:

```bash
cargo install --locked trunk
```

Verify your toolchain:

```bash
rustc --version
cargo --version
trunk --version
```

## Project Layout

This repository is a Cargo workspace with three members:

- `crates/frontend/` — GPUI browser app (via the `gpui-pre` crates) compiled to `wasm32-unknown-unknown`.
- `crates/backend/` — Cloudflare Worker using D1, KV, R2, and Queues.
- `crates/shared/` — Wire types, route paths, validation constants, search parameters, origin rules, and tag helpers shared by the frontend and worker.

Most day-to-day development commands are run from inside one of those crates.

## Build the Frontend

1. Clone the repository:

    ```bash
    git clone https://github.com/XodiumSoftware/cadiotheka.git
    cd cadiotheka/crates/frontend
    ```

2. Build and bundle the web app with Trunk:

    ```bash
    trunk build
    ```

3. For an optimized release build:
    ```bash
    trunk build --release
    ```

The output is placed in `crates/frontend/dist/`.

The first build recompiles the wasm standard library with atomics and shared memory (`-Zbuild-std`), so it takes noticeably longer than a plain wasm build. Trunk and the deployed `_headers` both send COOP/COEP; the app needs that cross-origin isolation to create its shared wasm memory, and fails to start without it.

## Run Frontend Locally

The frontend needs the backend dev server running on port `8787`. Trunk will
proxy `/data/*`, `/login/*`, and `/auth/*` requests there automatically.

Start the backend first:

```bash
cd crates/backend
worker-build
npx wrangler dev
```

In a second terminal, start Trunk:

```bash
cd crates/frontend
trunk serve --port 8080
```

Then open <http://localhost:8080> in a browser.

Trunk rebuilds automatically when you edit the project.

The tracked backend configuration marks the D1, KV, R2, and queue producer
bindings `remote = true`. Plain `npx wrangler dev` therefore uses those deployed
Cloudflare resources even though the Worker runs locally; `--remote` is not
needed to select them. If the configured IDs point at production, local requests
read and write production data. Disable the per-binding `remote` flags in your
development configuration for local emulation of those data bindings, or use
`npx wrangler dev --remote` to run the Worker itself remotely as well.

## Run Backend Locally

The backend is a Cloudflare Worker. First build the WASM bundle, then run Wrangler:

```bash
cd crates/backend
cargo install worker-build
worker-build
npx wrangler dev
```

The local API is available at <http://localhost:8787/data/accounts> by default.

Project assets (IFC models) are uploaded through the backend and stored in the `PROJECT_ASSETS` R2 binding (backed by the `cadiotheka-assets` bucket). D1 stores only the generated object key, and `/data/ifcs/:version_id/:filename` redirects to the bucket's public domain (`ASSET_ORIGIN`).

Uploaded IFC models are converted to GLB asynchronously: the upload handler sends a `GlbConversionJob` to the `GLB_CONVERSION` queue, and the queue consumer (`handle_glb_conversion_queue` in `crates/backend/src/api/projects/glb.rs`) does the CPU-heavy export and caches the result in R2. Transient conversion failures are retried by the queue, while a model the exporter refuses (no geometry, or too large for one GLB) is acknowledged and logged instead; if the queue is unavailable, conversion still happens lazily the first time the viewer requests the GLB.

A daily cron trigger (`[triggers] crons = ["0 3 * * *"]` in `wrangler.toml`) runs the maintenance sweep in `crates/backend/src/maintenance.rs`. It deletes expired KV tombstones and `passkey_register:` challenges whose account no longer exists in D1, keeping KV listing costs from growing over time. The same sweep reconciles the assets bucket against `project_versions`: IFC objects and their cached GLB and metadata files with no remaining version row are deleted once they are an hour old, so a missed best-effort delete cannot leave storage behind indefinitely.

The public anonymous JSON listings (`GET /data/projects` and `GET /data/accounts`) are served from the edge cache when warm, via `crates/backend/src/cache.rs`; signed-in project listings bypass that shared cache so private drafts are not stored there. Each anonymous page is cached per request URL for 60 seconds. Only the JSON body and project total count are cached: CORS headers are added per request in the fetch handler, because a baked-in `Access-Control-Allow-Origin` would otherwise be replayed to the wrong origin, or stripped when Cloudflare's own cache serves the entry. Project and account writes invalidate the listing so changes appear on the next request; if invalidation fails, the short TTL limits how long stale data stays visible.

CORS grants credentialed reads only to trusted frontend origins, defined in `crates/shared/src/origins.rs`: the production hosts, the Xodium embedding site, `*.cadiotheka.pages.dev` previews, and `http://localhost` or private-network HTTP origins during local development. Public listings remain readable by any origin through `Access-Control-Allow-Origin: *` without credentials. State-changing requests, and OAuth login initiation, from an untrusted origin are rejected, so a cross-site form cannot toggle a favorite or log the user out. The session cookie stays `SameSite=None` on HTTPS because the API is a different host from the embedded frontend; credentialed reads are gated by the CORS allowlist. When adding a deployment host, extend the shared allowlist instead of weakening CORS.

### 3D IFC viewer

The GPUI frontend mounts a tiled viewer pane inside the project modal. Its Model and Cross section tiles each position a DOM canvas overlay on every animation frame, while the Parameters tile describes the open project and selected version. The newest version is selected by default, and the version list lets both viewers render an older one.

What the viewer currently offers:

- Loading, empty, no-geometry, and error states in the tile. Only the error state shows a Retry action; the empty and no-geometry states describe what is missing without one.
- Orbit (left drag), pan (shift-drag), and wheel zoom on both viewer tiles, translated from raw DOM pointer events into `three-d`'s orbit control.
- An X/Y/Z axes gizmo scaled to the model size, and a Reset view action in the Model tile header.
- Independent X/Y/Z clipping-plane controls and camera framing in the Cross section tile.
- Resizable, dockable tiles and a sortable, resizable Parameters table.
- Camera and theme state for the Model tile saved per project in the signed-in account's `viewer_preferences` blob (`{"cameras":{"<project id>":{...}}}`, capped at 16 projects) and restored when the project is reopened. Anonymous visitors keep the default framing.
- Both canvases, listeners, renderers, and animations are removed when the project modal closes or gives way to a profile modal.


## Apply the Database Migrations

Cadiotheka uses Wrangler's tracked D1 migrations. For a fresh local database:

```bash
cd crates/backend
npx wrangler d1 migrations apply cadiotheka --local
```

`crates/backend/migrations/0001_baseline.sql` contains the full schema. Add new changes as
the next numbered file; Wrangler records applied migrations in D1, so a database
only runs each file once.

Databases created before tracking have no migration history. Apply the pending
files in `crates/backend/migrations/history/` manually once, then run the tracked command so
Wrangler records the baseline. A few legacy migrations are worth knowing:

- The `00xx_remove_*_viewer_preference.sql` files each drop one retired camera setting from the `viewer_preferences` JSON blob. They rewrite only the matching key, leave the rest of the blob untouched, and skip rows that are not valid JSON, so they are safe to re-run.
- `0016_create_tags.sql` is destructive by design: it recreates the tag catalog empty and clears every tag id stored on existing projects. Users recreate tags from the draft project editor.

When you add a migration, follow the `add-schema` skill (`.agents/skills/add-schema/SKILL.md`) for naming and file layout. Apply it with:

```bash
cd crates/backend
npx wrangler d1 migrations apply cadiotheka --local
# or, after the change is reviewed:
npx wrangler d1 migrations apply cadiotheka --remote
```

The backend uses these short Worker bindings:

- `DB` for the D1 database
- `AUTH` for the KV namespace used by OAuth state and sessions
- `PROJECT_ASSETS` for the R2 bucket that stores project assets
- `GLB_CONVERSION` for the queue that converts IFC models to GLB

For project asset uploads, also ensure `wrangler.toml` includes an R2 bucket binding:

```toml
[[r2_buckets]]
binding = "PROJECT_ASSETS"
bucket_name = "cadiotheka-assets"
```

Create the GLB conversion queue and its dead-letter queue before running with remote bindings:

```bash
cd crates/backend
npx wrangler queues create cadiotheka-glb-conversion
npx wrangler queues create cadiotheka-glb-conversion-dlq
```

A conversion that exhausts its configured retries is moved to the dead-letter queue rather than discarded; its consumer logs the project and IFC key.

Create accounts and projects through the application UI or API as needed.

To apply the schema to a production database, use `--remote` after updating `wrangler.toml` with the real `database_id`.

## Build the Backend

Build the WASM bundle that Wrangler serves:

```bash
cd crates/backend
worker-build
```

The generated worker shim is placed in `crates/backend/build/`.

## Build for Release

```bash
cd crates/frontend
trunk build --release
```

The release site is placed in `crates/frontend/dist/`. Upload that folder to
your static host (e.g. Cloudflare Pages alongside the backend).

Release builds call `https://api.cadiotheka.com` by default. Set
`CADIOTHEKA_API_ORIGIN` (an absolute origin without a trailing slash) to target
another API, or leave it empty to use same-origin API paths. The CSP permits any
`https://*.cadiotheka.com` host; an API outside that domain also needs a matching
`_headers` entry. Non-PR frontend CI builds read the `CADIOTHEKA_API_ORIGIN`
repository variable for the same purpose; pull-request previews use an empty
origin and no backend, so API requests target the preview host and fail.

## Run Tests

The `justfile` mirrors the CI checks:

```bash
just validate   # lint, fmt-check, tests, cargo-machete, and cargo-deny
```

All three suites execute. The frontend's tests run on the host target, because a wasm test binary cannot execute:

```bash
cargo test --locked -p backend -p shared
cargo test --locked -p frontend --lib
```

## Run Linting

Lint the frontend with the WASM target:

```bash
cd crates/frontend
cargo clippy --locked --target wasm32-unknown-unknown --all-targets --all-features -- -D warnings
```

Lint the backend:

```bash
cd crates/backend
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo clippy --locked --target wasm32-unknown-unknown --all-targets --all-features -- -D warnings
```

To also run tests and checks together, use the task runner:

```bash
just validate
```

## Troubleshooting

### Build fails

- Verify the pinned nightly toolchain is installed and active (see `rust-toolchain.toml`):
    ```bash
    rustc --version
    cargo --version
    rustup show
    ```
- Ensure the `wasm32-unknown-unknown` target is installed:
    ```bash
    rustup target list --installed
    ```
- Try cleaning the build:
    ```bash
    cargo clean
    trunk build
    ```

### Clippy warnings

- Address all warnings; the project aims for a clean `cargo clippy` run.
- For forbidden unsafe code, do not use `unsafe` blocks. This is enforced via `[lints.rust]` in each crate's `Cargo.toml`.

### Backend local dev issues

- Ensure `npx wrangler dev` is run from `crates/backend/`.
- The D1 database ID in `wrangler.toml` must match the database you created for production; local dev uses a local D1 binding automatically.

## Deploy the Backend

1. Create a D1 database:

    ```bash
    cd crates/backend
    npx wrangler d1 create cadiotheka
    ```

2. Create an R2 bucket for project assets:

    ```bash
    npx wrangler r2 bucket create cadiotheka-assets
    ```

3. Update `wrangler.toml` with:
    - the D1 database ID from step 1
    - the `DB`, `AUTH`, `PROJECT_ASSETS`, `GLB_CONVERSION`, and `RATE_LIMITER` bindings
    - the KV namespace, both queues, and required OAuth/session secrets described in [Backend Deployment](README.md#backend-deployment)
    - the R2 binding:

    ```toml
    [[r2_buckets]]
    binding = "PROJECT_ASSETS"
    bucket_name = "cadiotheka-assets"
    ```

4. Attach a public domain to the bucket and point `ASSET_ORIGIN` at it. The
   backend redirects IFC downloads to this host, so without it downloads fail
   even though uploads succeed. Either use the free `r2.dev` subdomain or a
   custom domain on the Cloudflare zone:

    ```bash
    npx wrangler r2 bucket domain add cadiotheka-assets --domain assets.cadiotheka.com
    ```

    Then set the matching origin in `wrangler.toml`:

    ```toml
    [vars]
    ASSET_ORIGIN = "https://assets.cadiotheka.com"
    ```

    `WEBAUTHN_RP_ID` is the production passkey RP ID. Pages previews use
    `cadiotheka.pages.dev` automatically; a custom preview domain needs its own
    RP ID strategy.

5. Apply the tracked D1 migrations:

    ```bash
    cd crates/backend
    npx wrangler d1 migrations apply cadiotheka --remote
    ```

    Databases that predate tracked migrations should first apply the pending
    files in `crates/backend/migrations/history/` manually, then run the command above.

6. Build and deploy:
    ```bash
    worker-build
    npx wrangler deploy
    ```

## Preview Deployments

`.github/workflows/frontend.yml` builds a pull-request preview when the PR matches
its frontend/shared/workspace path filters (including `justfile` and `deny.toml`)
and publishes it to `<hash>.cadiotheka.pages.dev` (alias
`pr-<n>.cadiotheka.pages.dev`).
A preview is a frontend-only build: it is compiled with an empty
`CADIOTHEKA_API_ORIGIN`, so API requests go to the preview host and fail because
that host has no backend. Sign-in, project listings, and uploads therefore do not
work. This limitation is tracked in
[#125](https://github.com/XodiumSoftware/cadiotheka/issues/125), and exists
because the staging backend was removed.

Pushes and manual runs build against `https://api.cadiotheka.com`, unless the
`CADIOTHEKA_API_ORIGIN` repository variable overrides it.

---

<p align="right"><a href="#guide">▲</a></p>
