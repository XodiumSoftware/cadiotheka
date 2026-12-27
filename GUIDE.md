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
- [Run Staging](#run-staging)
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

- `crates/frontend/` — GPUI browser app (via the `gpui-pre` crates) compiled to `wasm32-unknown-unknown`.
- `crates/backend/` — Cloudflare Worker using D1, KV, R2, and Queues.
- `crates/shared/` — Route paths, validation constants, and tag helpers shared by the worker.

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

The output is placed in `crates/frontend/dist/`.

The first build recompiles the wasm standard library with atomics and shared memory (`-Zbuild-std`), so it takes noticeably longer than a plain wasm build. Trunk and the deployed `_headers` both send COOP/COEP; the app needs that cross-origin isolation to create its shared wasm memory, and fails to start without it.

## Run Frontend Locally

The frontend needs the backend dev server running on port `8787`. Trunk will
proxy `/data/*`, `/login/*`, and `/auth/*` requests there automatically.

Start the backend first:

```bash
cd crates/backend
npx wrangler dev
```

In a second terminal, start Trunk:

```bash
cd crates/frontend
trunk serve --port 8080
```

Then open <http://localhost:8080> in a browser.

Trunk rebuilds automatically when you edit the project.

If you want local development to use your real Cloudflare resources instead of local emulation, start the backend with remote bindings:

```bash
cd crates/backend
worker-build
npx wrangler dev --remote
```

That uses the `DB`, `AUTH`, `PROJECT_ASSETS`, and `GLB_CONVERSION` bindings from `wrangler.toml`. Be careful: if those bindings point at production, your local app will read and write real production data.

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

The public JSON listings (`GET /data/projects` and `GET /data/accounts`) are served from the edge cache when warm, via `crates/backend/src/cache.rs`. Each page is cached per request URL for 60 seconds. Only the JSON body is cached: CORS headers are added per request in the fetch handler, because a baked-in `Access-Control-Allow-Origin` would otherwise be replayed to the wrong origin, or stripped when Cloudflare's own cache serves the entry. Project and account writes purge the listing so changes appear on the next request; if a purge fails, the short TTL limits how long stale data stays visible.

CORS grants credentialed reads only to trusted frontend origins, defined in `crates/shared/src/origins.rs`: the production hosts, the Xodium embedding site, `*.cadiotheka.pages.dev` previews, and `http://localhost` or private-network HTTP origins during local development. Public listings remain readable by any origin through `Access-Control-Allow-Origin: *` without credentials. State-changing requests, and OAuth login initiation, from an untrusted origin are rejected, so a cross-site form cannot toggle a favorite or log the user out. The session cookie stays `SameSite=None` on HTTPS because the API is a different host from the embedded frontend; credentialed reads are gated by the CORS allowlist. When adding a deployment host, extend the shared allowlist instead of weakening CORS.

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
files in `crates/backend/schema_history/` manually once, then run the tracked command so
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

A conversion that fails three times is moved to the dead-letter queue rather than discarded; its consumer logs the project and IFC key.

Create accounts and projects through the application UI or API as needed.

To apply the schema to a production database, omit the `--local` flag after updating `wrangler.toml` with the real `database_id`.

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
a staging or preview API. The CSP permits any `https://*.cadiotheka.com` host;
an API outside that domain also needs a matching `_headers` entry. The frontend
CI workflow reads the `CADIOTHEKA_API_ORIGIN` repository variable for the same
purpose.

## Run Tests

The `justfile` mirrors what CI runs:

```bash
just validate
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

    `WEBAUTHN_RP_ID` is the production passkey RP ID. Pages previews use
    `cadiotheka.pages.dev` automatically; a custom preview domain needs its own
    RP ID strategy.

5. Apply the tracked D1 migrations:

    ```bash
    cd crates/backend
    npx wrangler d1 migrations apply cadiotheka --remote
    ```

    Databases that predate tracked migrations should first apply the pending
    files in `crates/backend/schema_history/` manually, then run the command above.

6. Build and deploy:
    ```bash
    npx wrangler deploy
    ```

## Run Staging

Staging exists so pull-request previews can exercise the app against realistic
data without touching production. It is a second Worker (`cadiotheka-staging`),
configured by `crates/backend/wrangler.staging.toml`, with its own D1 database,
KV namespace, R2 bucket and queue, kept fresh from a scrubbed production
snapshot.

### Why not read production directly

A D1 binding has no read-only mode: read replication only routes *reads* to
replicas and still forwards writes to the primary. The backend also writes
outside D1 on every auth path (OAuth state and passkey challenges live in KV,
uploads land in R2). Pointing staging at the production bindings would write to
production on the first login.

### One-time setup

Staging infrastructure is created once. On the Xodium account it already exists;
this section records how it was made for another account or a rebuild.

1. Create the staging resources:
   - `wrangler d1 create cadiotheka-staging`
   - `wrangler kv namespace create AUTH`
   - `wrangler r2 bucket create cadiotheka-staging-assets`
   - `wrangler queues create cadiotheka-staging-glb-conversion`
   - `wrangler queues create cadiotheka-staging-glb-conversion-dlq`
   Put the returned ids into `crates/backend/wrangler.staging.toml`.
2. Point the staging API host (`api.staging.cadiotheka.com`) at the Worker with
   a custom domain or route.
3. Create the D1 tables with `just staging-migrate`.

### OAuth for staging

The Worker builds each callback from the request origin, so the OAuth apps must
register the staging API's callbacks exactly:

- `https://api.staging.cadiotheka.com/auth/github/callback`
- `https://api.staging.cadiotheka.com/auth/google/callback`

A callback is configured per OAuth app, so production's clients (which point at
the production callbacks) cannot drive staging: create a dedicated GitHub OAuth
app and a dedicated Google OAuth client for staging rather than editing the
production apps. Isolation means a staging failure never touches production and
a leaked staging secret cannot authenticate against it.

### Worker secrets

Staging keeps its secrets in GitHub, and the `deploy-staging` job pushes them on
every deploy. Set them with `gh secret set <NAME>`:

- `STAGING_SESSION_SECRET` — any random value.
- `STAGING_GITHUB_CLIENT_ID` / `STAGING_GITHUB_CLIENT_SECRET` — from the staging
  GitHub OAuth app.
- `STAGING_GOOGLE_CLIENT_ID` / `STAGING_GOOGLE_CLIENT_SECRET` — from the staging
  Google OAuth client.

Worker secrets are write-only, so the deploy job pushes them rather than reading
them back. A secret whose GitHub value is empty is skipped, so staging still
deploys before the OAuth apps exist — but sign-in stays broken until the
`STAGING_GITHUB_*` and `STAGING_GOOGLE_*` values hold real client ids and secrets
whose apps register the callbacks above.

### Deploy and refresh staging

Deploy by running the **Backend CI/CD** workflow from `main` with **Run
workflow** (the `deploy-staging` job, which also pushes the secrets), or with
`just staging-deploy` once the Worker secrets exist locally.

```bash
just staging-refresh
```

That exports production, imports it into the staging database, then runs
`crates/backend/staging/scrub.sql` to blank emails, bios and avatars and to
delete passkeys and OAuth provider links. The export lands in
`crates/backend/staging/snapshot.sql`, which is git-ignored because it holds
production data until the scrub runs. Run it on a schedule (nightly is the
default) so previews see recent data.

### Staging project assets

The snapshot copies the `project_versions` rows but not the R2 objects they
point at. A preview whose viewer is empty is missing its IFC object rather than
broken: copy the object from `cadiotheka-assets` into
`cadiotheka-staging-assets` under the same `ifcs/` key.

### What staging refuses

`crates/backend/src/staging.rs` reads `CADIOTHEKA_STAGING` from `vars`. When set,
the Worker returns `403` for the writes a snapshot cannot safely absorb:

- account creation,
- passkey registration.

Everything else writes to the staging database and bucket, which the next
refresh replaces. Project uploads are allowed: they land in the staging R2
bucket, so testing the upload flow on a preview does not touch production.

### Previews

`.github/workflows/frontend.yml` builds pull requests with
`CADIOTHEKA_API_ORIGIN=https://api.staging.cadiotheka.com`, so a preview never
reads or writes production. Pushes and manual runs use the production API.

Staging passkeys and sessions are separate from production: the RP ID is
`staging.cadiotheka.com` and the session cookie is scoped to the staging host. A
passkey or login created on staging does not carry over to production, and the
reverse. A staging sign-in only identifies the user; the Worker still refuses to
create accounts there, so it never mints an account that reaches production.

---

<p align="right"><a href="#readme-top">▲</a></p>
