<div id="readme-top"></div>

<h1 align="center">
  <br />
    <a href="https://xodium.org/">
        <img src="frontend/assets/static/favicon.svg" alt="Cadiotheka Logo" width="200">
    </a>
  <br /><br />
  Cadiotheka
  <br />
  <br />
</h1>

<h4 align="center">The open hub for CAD creators</h4><br />

<div align="center">

[![Contributors][contributors_shield_url]][contributors_url]
[![Issues][issues_shield_url]][issues_url]
[![License][license_shield_url]][license_url]
[![Dependencies][deps_shield_url]][deps_url]
</div>

## Table of Contents

- [About](#about)
- [Usage](#usage)
- [Built With](#built-with)
- [Code of Conduct][code_of_conduct_url]
- [Contributing][contributing_url]
- [License][license_url]
- [Requirements](#requirements)
- [Running Locally](#running-locally)
- [Security][security_url]

## About

Cadiotheka is an open hub for CAD creators. It collects, organizes, and provides resources, tooling, and references to support people working with computer-aided design. The hub runs as a browser application built with [GPUI](https://github.com/zed-industries/zed) (via the `gpui-pre` crates) and compiled to WebAssembly, backed by a Cloudflare Worker that uses a D1 database and an R2 bucket for uploaded IFC models.

## Requirements

- [Rust](https://www.rust-lang.org/) — nightly, pinned by `rust-toolchain.toml`, with the `rust-src` component (the frontend rebuilds the wasm standard library for atomics)
- `wasm32-unknown-unknown` target (for the frontend)
- [Trunk](https://trunkrs.dev/) (for the frontend)
- [Node.js](https://nodejs.org/) and `npx` (for the backend)
- A [Cloudflare](https://cloudflare.com/) account with D1, KV, R2, and Queues access (for backend deployment)

Install the target and Trunk with:

```bash
rustup target add wasm32-unknown-unknown
cargo install --locked trunk
```

<p align="right"><a href="#readme-top">▲</a></p>

## Running Locally

Cadiotheka is a Cargo workspace with three members: `frontend`, `backend`, and `shared`.

### Frontend

With the backend running (see [Backend](#backend) below), start the local Trunk dev server:

```bash
cd frontend
trunk serve --port 8080
```

Then open <http://localhost:8080> in a browser.

Trunk proxies `/data/*`, `/login/*`, and `/auth/*` requests to the backend dev server on `http://127.0.0.1:8787`.

### Backend

The backend is a Cloudflare Worker. First build the WASM bundle, then run Wrangler:

```bash
cd backend
cargo install worker-build
worker-build
npx wrangler dev
```

The backend API is available at <http://localhost:8787/data/accounts> by default.

Project assets (IFC models) are uploaded through the backend and stored in the `PROJECT_ASSETS` R2 binding (backed by the `cadiotheka-assets` bucket). The database stores only the generated R2 object key, and the `/data/ifcs/:version_id/:filename` route redirects to the bucket's public domain (`ASSET_ORIGIN`).

The backend converts uploaded IFC models to GLB, and the project modal's Model tile renders an IFC version in a WebGL2 canvas overlay, defaulting to the newest version while letting the version list pick an older one. The viewer supports orbit, shift-drag pan, wheel zoom, and reset view, restores a per-project camera from the signed-in account's viewer preferences, and removes its canvas and listeners when the modal closes.

To use your real Cloudflare resources during local development, run Wrangler in remote mode:

```bash
cd backend
worker-build
npx wrangler dev --remote
```

This uses the bindings configured in `backend/wrangler.toml`:

- `DB` for D1
- `AUTH` for KV
- `PROJECT_ASSETS` for R2
- `GLB_CONVERSION` for Queues

Be careful: `--remote` reads and writes real data in those bound resources, including production data if your bindings point at production.

To create the local D1 database tables:

```bash
cd backend
npx wrangler d1 execute cadiotheka --file=schemas/accounts.sql --local
npx wrangler d1 execute cadiotheka --file=schemas/account_providers.sql --local
npx wrangler d1 execute cadiotheka --file=schemas/passkeys.sql --local
npx wrangler d1 execute cadiotheka --file=schemas/projects.sql --local
npx wrangler d1 execute cadiotheka --file=schemas/project_versions.sql --local
npx wrangler d1 execute cadiotheka --file=schemas/tags.sql --local
```

When upgrading an existing database, apply any pending files from `backend/migrations/` in order instead.

For asset uploads, also create or bind an R2 bucket in `wrangler.toml`:

```toml
[[r2_buckets]]
binding = "PROJECT_ASSETS"
bucket_name = "cadiotheka-assets"
```

IFC models are converted to GLB asynchronously by a queue consumer. Create both queues before deploying:

```bash
cd backend
npx wrangler queues create cadiotheka-glb-conversion
npx wrangler queues create cadiotheka-glb-conversion-dlq
```

The `GLB_CONVERSION` producer and consumer bindings in `wrangler.toml` reference the first queue. Uploads enqueue a conversion job and return immediately; if the queue is unavailable the conversion still runs lazily the first time the viewer requests the GLB.

A job that fails three times moves to the dead-letter queue instead of being discarded, where a consumer logs the project and IFC key. That log line is the only record of a permanently failed conversion, so watch for `glb conversion exhausted retries` in `wrangler tail`.

A daily cron trigger (`[triggers] crons = ["0 3 * * *"]`) runs `maintenance::run_sweep`, which deletes expired KV tombstones and WebAuthn registration challenges whose account no longer exists. No extra setup is required; the trigger is deployed with the Worker.

The public listings at `/data/projects` and `/data/accounts` are cached at the edge for 60 seconds. Writes that change a listing purge it, so changes normally appear immediately; the short TTL bounds staleness if a purge fails.

Create accounts and projects through the application UI or API as needed.

### Tests & Linting

The `justfile` mirrors what CI runs:

```bash
just validate   # lint, fmt-check, tests, and cargo-machete
```

By hand, all three suites execute; the frontend's tests run on the host target because a wasm test binary cannot execute:

```bash
cargo test -p backend -p shared
cargo test -p frontend --lib
```

Lint each crate:

```bash
cd frontend
cargo clippy --target wasm32-unknown-unknown --all-targets --all-features
cd ../backend
cargo clippy --all-targets --all-features
```

### Frontend Build

For a release build:

```bash
cd frontend
trunk build --release
```

The static site is placed in `frontend/dist/`.

Release builds call `https://api.cadiotheka.com` by default. Set
`CADIOTHEKA_API_ORIGIN` (an absolute origin without a trailing slash) to target
another backend, such as a staging or preview API. The CSP allows any
`https://*.cadiotheka.com` host; an API outside that domain also needs a
matching `_headers` entry. The frontend CI workflow reads the
`CADIOTHEKA_API_ORIGIN` repository variable for the same purpose.

## Backend Deployment

1. Create a D1 database:

    ```bash
    npx wrangler d1 create cadiotheka
    ```

2. Update `backend/wrangler.toml` with the database ID from step 1.

    The backend uses these short Worker bindings:
    - `DB` for the D1 database
    - `AUTH` for the KV namespace used by OAuth state and sessions
    - `PROJECT_ASSETS` for the R2 bucket that stores project assets
    - `GLB_CONVERSION` for the queue that converts IFC models to GLB

3. Create a KV namespace for OAuth state and sessions:

    ```bash
    npx wrangler kv:namespace create AUTH
    ```

    Then copy the resulting ID into `backend/wrangler.toml` under `[[kv_namespaces]]`.

    Also create the GLB conversion queue and its dead-letter queue:

    ```bash
    npx wrangler queues create cadiotheka-glb-conversion
    npx wrangler queues create cadiotheka-glb-conversion-dlq
    ```

4. Configure secrets for OAuth and session signing:

    ```bash
    npx wrangler secret put SESSION_SECRET
    npx wrangler secret put GITHUB_CLIENT_ID
    npx wrangler secret put GITHUB_CLIENT_SECRET
    npx wrangler secret put GOOGLE_CLIENT_ID
    npx wrangler secret put GOOGLE_CLIENT_SECRET
    ```

    - `SESSION_SECRET` can be any long random string.
    - GitHub and Google credentials come from OAuth apps registered at:
        - GitHub: `https://github.com/settings/developers`
        - Google: `https://console.cloud.google.com/apis/credentials`
    - Use callback URLs `https://api.cadiotheka.com/auth/github/callback` and `https://api.cadiotheka.com/auth/google/callback`.
    - If your backend is served from the same origin as the frontend (e.g. via a Cloudflare Pages Function or a zone route), use `https://cadiotheka.com/auth/...` instead.

5. Attach a public domain to the `cadiotheka-assets` bucket and point `ASSET_ORIGIN` at it. The frontend links IFC downloads straight at this host, so without it downloads fail even though uploads succeed.

    ```bash
    npx wrangler r2 bucket domain add cadiotheka-assets --domain assets.cadiotheka.com
    ```

    Keep `ASSET_ORIGIN` in `backend/wrangler.toml` pointing at that hostname.

6. Apply the schemas:

    ```bash
    npx wrangler d1 execute cadiotheka --file=backend/schemas/accounts.sql
    npx wrangler d1 execute cadiotheka --file=backend/schemas/account_providers.sql
    npx wrangler d1 execute cadiotheka --file=backend/schemas/passkeys.sql
    npx wrangler d1 execute cadiotheka --file=backend/schemas/projects.sql
    npx wrangler d1 execute cadiotheka --file=backend/schemas/project_versions.sql
    npx wrangler d1 execute cadiotheka --file=backend/schemas/tags.sql
    ```

    Create the first accounts and projects through the deployed application UI or API.

7. Build and deploy:
    ```bash
    npx wrangler deploy
    ```

<p align="right"><a href="#readme-top">▲</a></p>

## Built With

<div align="center">

[![Built With][built_with_shield_url]][built_with_url]
</div>

<p align="right"><a href="#readme-top">▲</a></p>

[code_of_conduct_url]: https://github.com/XodiumSoftware/cadiotheka?tab=coc-ov-file
[contributing_url]: https://github.com/XodiumSoftware/cadiotheka/blob/main/CONTRIBUTING.md
[contributors_shield_url]: https://img.shields.io/github/contributors/XodiumSoftware/cadiotheka?style=for-the-badge&color=blue
[contributors_url]: https://github.com/XodiumSoftware/cadiotheka/graphs/contributors
[issues_shield_url]: https://img.shields.io/github/issues/XodiumSoftware/cadiotheka?style=for-the-badge&color=yellow
[issues_url]: https://github.com/XodiumSoftware/cadiotheka/issues
[license_shield_url]: https://img.shields.io/github/license/XodiumSoftware/cadiotheka?style=for-the-badge&color=blue
[license_url]: https://github.com/XodiumSoftware/cadiotheka?tab=AGPL-3.0-1-ov-file
[deps_shield_url]: https://deps.rs/repo/github/XodiumSoftware/cadiotheka/status.svg?style=for-the-badge
[deps_url]: https://deps.rs/repo/github/XodiumSoftware/cadiotheka
[built_with_shield_url]: https://skillicons.dev/icons?i=rust,wasm,github,githubactions,cloudflare
[built_with_url]: https://skillicons.dev
[security_url]: https://github.com/XodiumSoftware/cadiotheka?tab=security-ov-file
