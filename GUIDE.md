# Guide

## Table of Contents

- [Prerequisites](#prerequisites)
- [Project Layout](#project-layout)
- [Build the Frontend](#build-the-frontend)
- [Run Frontend Locally](#run-frontend-locally)
- [Run Backend Locally](#run-backend-locally)
- [3D IFC Viewer](#3d-ifc-viewer)
- [Create the Database Tables](#create-the-database-tables)
- [Build the Backend](#build-the-backend)
- [Build for Release](#build-for-release)
- [Run Tests](#run-tests)
- [Run Linting](#run-linting)
- [Deploy the Backend](#deploy-the-backend)
- [Troubleshooting](#troubleshooting)

---

## Prerequisites

- [Rust](https://www.rust-lang.org/) — nightly, pinned by `rust-toolchain.toml` with the `rust-src` component (the frontend rebuilds the wasm standard library for atomics)
- `wasm32-unknown-unknown` target
- [Trunk](https://trunkrs.dev/)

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

- `frontend/` — GPUI browser app (via the `gpui-pre` crates) compiled to `wasm32-unknown-unknown`.
- `backend/` — Cloudflare Pages Functions Rust backend using D1.
- `shared/` — Route paths, validation constants, and tag helpers shared by the worker.

Most day-to-day development commands are run from inside one of those crates.

## Build the Frontend

1. Clone the repository:

    ```bash
    git clone https://github.com/XodiumSoftware/cadiotheka.git
    cd cadiotheka/frontend
    ```

2. Build and bundle the web app with Trunk:

    ```bash
    trunk build
    ```

3. For an optimized release build:
    ```bash
    trunk build --release
    ```

The output is placed in `frontend/dist/`.

The first build recompiles the wasm standard library with atomics and shared memory (`-Zbuild-std`), so it takes noticeably longer than a plain wasm build. Trunk and the deployed `_headers` both send COOP/COEP; the app needs that cross-origin isolation to create its shared wasm memory, and fails to start without it.

## Run Frontend Locally

The frontend needs the backend dev server running on port `8787`. Trunk will
proxy `/data/*`, `/login/*`, and `/auth/*` requests there automatically.

Start the backend first:

```bash
cd backend
npx wrangler dev
```

In a second terminal, start Trunk:

```bash
cd frontend
trunk serve --port 8080
```

Then open <http://localhost:8080> in a browser.

Trunk rebuilds automatically when you edit the project.

If you want local development to use your real Cloudflare resources instead of local emulation, start the backend with remote bindings:

```bash
cd backend
worker-build
npx wrangler dev --remote
```

That uses the `DB`, `AUTH`, `PROJECT_ASSETS`, and `GLB_CONVERSION` bindings from `wrangler.toml`. Be careful: if those bindings point at production, your local app will read and write real production data.

## Run Backend Locally

The backend is a Cloudflare Pages Functions Rust worker. First build the WASM bundle, then run Wrangler:

```bash
cd backend
cargo install worker-build
worker-build
npx wrangler dev
```

The local API is available at <http://localhost:8787/data/accounts> by default.

Project assets (IFC models) are uploaded through the backend and stored in the `PROJECT_ASSETS` R2 binding (backed by the `cadiotheka-assets` bucket). D1 stores only the generated object key, and `/data/ifcs/:version_id/:filename` redirects to the bucket's public domain (`ASSET_ORIGIN`).

Uploaded IFC models are converted to GLB asynchronously: the upload handler sends a `GlbConversionJob` to the `GLB_CONVERSION` queue, and the queue consumer (`handle_glb_conversion_queue` in `backend/src/api/projects.rs`) does the CPU-heavy export and caches the result in R2. Failed conversions are retried by the queue; if the queue is unavailable, conversion still happens lazily the first time the viewer requests the GLB.

A daily cron trigger (`[triggers] crons = ["0 3 * * *"]` in `wrangler.toml`) runs the KV maintenance sweep in `backend/src/maintenance.rs`. It deletes expired KV tombstones and `passkey_register:` challenges whose account no longer exists in D1, keeping KV listing costs from growing over time.

The public JSON listings (`GET /data/projects` and `GET /data/accounts`) are served from the edge cache when warm, via `backend/src/cache.rs`. Each page is cached per request URL for 60 seconds. Only the JSON body is cached: CORS headers are added per request in the fetch handler, because a baked-in `Access-Control-Allow-Origin` would otherwise be replayed to the wrong origin, or stripped when Cloudflare's own cache serves the entry. Project and account writes purge the listing so changes appear on the next request; if a purge fails, the short TTL limits how long stale data stays visible.

CORS echoes the requesting page's `Origin` rather than checking it against a list, so a preview deployment or a LAN address can call the API without a backend change. The session cookie is sent with `SameSite=None` and CORS is credentialed (`Access-Control-Allow-Credentials: true`), so every origin that calls the API can also read a signed-in response. Treat any credentialed endpoint as exposed to cross-origin reads.

### 3D IFC viewer

The GPUI frontend mounts the viewer inside the project modal's Model tile. A DOM canvas overlay is positioned over the tile on every animation frame and renders an IFC version through the backend's GLB endpoint. The newest version is selected by default, and the version list lets the viewer render an older one.

What the viewer currently offers:

- Loading, empty, no-geometry, and error states in the tile. Only the error state shows a Retry action; the empty and no-geometry states describe what is missing without one.
- Orbit (left drag), pan (shift-drag), and wheel zoom, translated from raw DOM pointer events into `three-d`'s orbit control.
- An X/Y/Z axes gizmo scaled to the model size, and a Reset view action in the tile header.
- Camera and theme state saved per project in the signed-in account's `viewer_preferences` blob (`{"cameras":{"<project id>":{...}}}`, capped at 16 projects) and restored when the project is reopened. Anonymous visitors keep the default framing.
- The canvas, listeners, renderer, and animation are removed when the project modal closes or gives way to a profile modal.

Still planned: a conversion-pipeline status after upload, a ground grid, and toggles for the grid, axes, and a debug overlay.

For local emulation, use plain `npx wrangler dev`. To hit the bound remote Cloudflare resources instead, use `npx wrangler dev --remote`.

## Create the Database Tables

Apply the schemas to the local D1 database:

```bash
cd backend
npx wrangler d1 execute cadiotheka --file=schemas/accounts.sql --local
npx wrangler d1 execute cadiotheka --file=schemas/account_providers.sql --local
npx wrangler d1 execute cadiotheka --file=schemas/passkeys.sql --local
npx wrangler d1 execute cadiotheka --file=schemas/projects.sql --local
npx wrangler d1 execute cadiotheka --file=schemas/project_versions.sql --local
npx wrangler d1 execute cadiotheka --file=schemas/tags.sql --local
```

Schemas describe the current table layout for fresh databases. When upgrading an existing database, apply any pending files from `migrations/` in order (e.g. `0008_remove_orthographic_viewer_preference.sql`, then `0009_drop_project_versions_state.sql`, then the later files up to `0016`). Files are not tracked as applied, so run only the ones your database is missing.

Migration `0008` drops the retired `orthographic` camera flag from every account's `viewer_preferences` blob. It is idempotent, so it is safe to re-run:

```bash
cd backend
npx wrangler d1 execute cadiotheka --file=migrations/0008_remove_orthographic_viewer_preference.sql          # remote
npx wrangler d1 execute cadiotheka --file=migrations/0008_remove_orthographic_viewer_preference.sql --local  # local
```

Migration `0009` drops the retired `state` column from `project_versions`: versions are published as soon as they are uploaded. Run it once per database:

```bash
cd backend
npx wrangler d1 execute cadiotheka --file=migrations/0009_drop_project_versions_state.sql          # remote
npx wrangler d1 execute cadiotheka --file=migrations/0009_drop_project_versions_state.sql --local  # local
```

Migrations `0008`, `0010`, and `0011` each drop one retired viewer setting from the `viewer_preferences` JSON blob (`orthographic`, `wireframe`, and `skybox_color` respectively). They rewrite only the matching key, leave the rest of the blob untouched, and skip rows whose blob is not valid JSON. All three are idempotent, so they are safe to re-run:

```bash
cd backend
npx wrangler d1 execute cadiotheka --file=migrations/0010_remove_wireframe_viewer_preference.sql          # remote
npx wrangler d1 execute cadiotheka --file=migrations/0010_remove_wireframe_viewer_preference.sql --local  # local
npx wrangler d1 execute cadiotheka --file=migrations/0011_remove_skybox_color_viewer_preference.sql          # remote
npx wrangler d1 execute cadiotheka --file=migrations/0011_remove_skybox_color_viewer_preference.sql --local  # local
```

Migration `0012` drops the retired `ifc_url` column from `projects`. IFC models live in `project_versions` now, so the column had been unused. Run it once per database:

```bash
cd backend
npx wrangler d1 execute cadiotheka --file=migrations/0012_drop_projects_ifc_url.sql          # remote
npx wrangler d1 execute cadiotheka --file=migrations/0012_drop_projects_ifc_url.sql --local  # local
```

Migration `0013` indexes the columns the public project and account listings sort by, and backfills the lookup indexes `0007` was meant to add, so a page request walks an index instead of sorting the whole table. It is idempotent and safe to re-run:

```bash
cd backend
npx wrangler d1 execute cadiotheka --file=migrations/0013_add_listing_indexes.sql          # remote
npx wrangler d1 execute cadiotheka --file=migrations/0013_add_listing_indexes.sql --local  # local
```

Migration `0016` recreates the tag catalog empty and clears every tag id stored on existing projects. It is destructive by design: the old hardcoded tag set is retired, and users create tags from the draft project editor. Run it once per database when deploying dynamic tags:

```bash
cd backend
npx wrangler d1 execute cadiotheka --file=migrations/0016_create_tags.sql          # remote
npx wrangler d1 execute cadiotheka --file=migrations/0016_create_tags.sql --local  # local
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
cd backend
npx wrangler queues create cadiotheka-glb-conversion
npx wrangler queues create cadiotheka-glb-conversion-dlq
```

A conversion that fails three times is moved to the dead-letter queue rather than discarded; its consumer logs the project and IFC key.

Create accounts and projects through the application UI or API as needed.

To apply the schema to a production database, omit the `--local` flag after updating `wrangler.toml` with the real `database_id`.

## Build the Backend

Build the WASM bundle that Wrangler serves:

```bash
cd backend
worker-build
```

The generated worker shim is placed in `backend/build/`.

## Build for Release

```bash
cd frontend
trunk build --release
```

The release site is placed in `frontend/dist/`. Upload that folder to
your static host (e.g. Cloudflare Pages alongside the backend).

## Run Tests

The `justfile` mirrors what CI runs:

```bash
just validate
```

All three suites execute. The frontend's tests run on the host target, because a wasm test binary cannot execute:

```bash
cargo test -p backend -p shared
cargo test -p frontend --lib
```

## Run Linting

Lint the frontend with the WASM target:

```bash
cd frontend
cargo clippy --target wasm32-unknown-unknown --all-targets --all-features -- -D warnings
```

Lint the backend:

```bash
cd backend
cargo clippy --all-targets --all-features -- -D warnings
```

To also run tests and checks together, use the task runner:

```bash
just validate
```

## Troubleshooting

### Build fails

- Verify the latest stable Rust toolchain is installed and active:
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

- Ensure `npx wrangler dev` is run from `backend/`.
- The D1 database ID in `wrangler.toml` must match the database you created for production; local dev uses a local D1 binding automatically.

## Deploy the Backend

1. Create a D1 database:

    ```bash
    cd backend
    npx wrangler d1 create cadiotheka
    ```

2. Create an R2 bucket for project assets:

    ```bash
    npx wrangler r2 bucket create cadiotheka-assets
    ```

3. Update `wrangler.toml` with:
    - the D1 database ID from step 1
    - the short bindings `DB`, `AUTH`, and `PROJECT_ASSETS` as needed
    - the R2 binding:

    ```toml
    [[r2_buckets]]
    binding = "PROJECT_ASSETS"
    bucket_name = "cadiotheka-assets"
    ```

4. Attach a public domain to the bucket and point `ASSET_ORIGIN` at it. The
   frontend links IFC downloads straight at this host, so without it downloads
   fail even though uploads succeed. Either use the free `r2.dev` subdomain or a
   custom domain on the Cloudflare zone:

    ```bash
    npx wrangler r2 bucket domain add cadiotheka-assets --domain assets.cadiotheka.com
    ```

    Then set the matching origin in `wrangler.toml`:

    ```toml
    [vars]
    ASSET_ORIGIN = "https://assets.cadiotheka.com"
    ```

5. Apply the schemas:

    ```bash
    npx wrangler d1 execute cadiotheka --file=schemas/accounts.sql
    npx wrangler d1 execute cadiotheka --file=schemas/account_providers.sql
    npx wrangler d1 execute cadiotheka --file=schemas/passkeys.sql
    npx wrangler d1 execute cadiotheka --file=schemas/projects.sql
    npx wrangler d1 execute cadiotheka --file=schemas/project_versions.sql
    npx wrangler d1 execute cadiotheka --file=schemas/tags.sql
    ```

    When upgrading an existing database, apply any pending files from `migrations/` in order instead.

6. Build and deploy:
    ```bash
    npx wrangler deploy
    ```

---

<p align="right"><a href="#readme-top">▲</a></p>
