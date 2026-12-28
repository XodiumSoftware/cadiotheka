<div id="readme-top"></div>

<h1 align="center">
  <br />
    <a href="https://xodium.org/">
        <img src="crates/frontend/assets/static/favicon.svg" alt="Cadiotheka Logo" width="200">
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
- [Requirements](#requirements)
- [Running Locally](#running-locally)
- [Backend Deployment](#backend-deployment)
- [Built With](#built-with)
- [Contributing][contributing_url]
- [Code of Conduct][code_of_conduct_url]
- [Security][security_url]
- [License][license_url]

## About

Cadiotheka is an open hub for CAD creators. It collects, organizes, and provides resources, tooling, and references to support people working with computer-aided design. The hub runs as a browser application built with [GPUI](https://github.com/zed-industries/zed) (via the `gpui-pre` crates) and compiled to WebAssembly, backed by a Cloudflare Worker that uses D1, KV, R2, Queues, and rate limiting.

## Requirements

- [Rust](https://www.rust-lang.org/) — nightly, pinned by `rust-toolchain.toml`, with the `rust-src` component (the frontend rebuilds the wasm standard library for atomics)
- `wasm32-unknown-unknown` target (for the frontend)
- [Trunk](https://trunkrs.dev/) (for the frontend)
- [Node.js](https://nodejs.org/) and `npx` (for the backend)
- [`just`](https://github.com/casey/just) (for the task-runner commands)
- `worker-build` (to build the backend), plus `cargo-machete` and `cargo-deny` for the full validation suite
- A [Cloudflare](https://cloudflare.com/) account with D1, KV, R2, Queues, and Rate Limiting access (for backend deployment and the tracked remote bindings)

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
cd crates/frontend
trunk serve --port 8080
```

Then open <http://localhost:8080> in a browser.

Trunk proxies `/data/*`, `/login/*`, and `/auth/*` requests to the backend dev server on `http://localhost:8787`.

### Backend

The backend is a Cloudflare Worker. First build the WASM bundle, then run Wrangler:

```bash
cd crates/backend
cargo install worker-build --locked
worker-build
npx wrangler dev
```

The backend API is available at <http://localhost:8787/data/accounts> by default.

Project assets (IFC models) are uploaded through the backend and stored in the `PROJECT_ASSETS` R2 binding (backed by the `cadiotheka-assets` bucket). The database stores only the generated R2 object key, and the `/data/ifcs/:version_id/:filename` route redirects to the bucket's public domain (`ASSET_ORIGIN`).

The backend converts uploaded IFC models to GLB, and the project modal renders the selected version (newest initially) through separate Model and Cross section WebGL2 canvas overlays. Both support orbit, shift-drag pan, and wheel zoom; the Model tile also has a reset action and restores its per-project camera and theme from the signed-in account's viewer preferences. The Cross section tile has independent camera and X/Y/Z clipping controls. Both canvases and their listeners are removed when the modal closes.

The tracked `crates/backend/wrangler.toml` marks the D1, KV, R2, and queue producer bindings `remote = true`. Consequently, plain `npx wrangler dev` already reads and writes those deployed Cloudflare resources even though the Worker itself runs locally; `--remote` is not needed to select them. This includes production data when the configured IDs point at production.

For local emulation of those data bindings, disable the per-binding `remote` flags in your development configuration. Running `npx wrangler dev --remote` instead runs the Worker remotely as well.

The configured bindings are:

- `DB` for D1
- `AUTH` for KV
- `PROJECT_ASSETS` for R2
- `GLB_CONVERSION` for Queues
- `RATE_LIMITER` for per-client rate limits

When using local D1 emulation, apply the local migrations:

```bash
cd crates/backend
npx wrangler d1 migrations apply cadiotheka --local
```

Databases that predate tracked migrations should first apply the pending files in
`crates/backend/migrations/history/` manually, then run the command above so Wrangler
records the baseline and applies future migrations.

For asset uploads, also create or bind an R2 bucket in `wrangler.toml`:

```toml
[[r2_buckets]]
binding = "PROJECT_ASSETS"
bucket_name = "cadiotheka-assets"
```

IFC models are converted to GLB asynchronously by a queue consumer. Create both queues before deploying:

```bash
cd crates/backend
npx wrangler queues create cadiotheka-glb-conversion
npx wrangler queues create cadiotheka-glb-conversion-dlq
```

The `GLB_CONVERSION` producer and consumer bindings in `wrangler.toml` reference the first queue. Uploads enqueue a conversion job and return immediately; if the queue is unavailable the conversion still runs lazily the first time the viewer requests the GLB.

A job that exhausts the configured retries moves to the dead-letter queue instead of being discarded, where a consumer logs the project and IFC key. Watch for `glb conversion exhausted retries` in `wrangler tail` when conversions fail for a storage or network reason. A model the exporter refuses, such as one with no renderable geometry or one too large for a single GLB, is acknowledged immediately and logged as `conversion rejected`, since retrying cannot change the model.

A daily cron trigger (`[triggers] crons = ["0 3 * * *"]`) runs `maintenance::run_sweep`, which deletes expired KV tombstones, WebAuthn registration challenges whose account no longer exists, and orphaned project assets old enough to be safe to remove. No extra setup is required; the trigger is deployed with the Worker.

Anonymous `/data/projects` responses and public `/data/accounts` responses are cached at the edge for 60 seconds. Writes that change a listing invalidate its cached pages, so changes normally appear immediately; the short TTL bounds staleness if invalidation fails.

Create accounts and projects through the application UI or API as needed.

### Tests & Linting

The `justfile` mirrors what CI runs:

```bash
just validate   # lint, fmt-check, tests, cargo-machete, and cargo-deny
```

By hand, all three suites execute; the frontend's tests run on the host target because a wasm test binary cannot execute:

```bash
cargo test --locked -p backend -p shared
cargo test --locked -p frontend --lib
```

Lint the frontend and both backend targets:

```bash
cd crates/frontend
cargo clippy --locked --target wasm32-unknown-unknown --all-targets --all-features
cd ../backend
cargo clippy --locked --all-targets --all-features
cargo clippy --locked --target wasm32-unknown-unknown --all-targets --all-features
```

### Frontend Build

For a release build:

```bash
cd crates/frontend
trunk build --release
```

The static site is placed in `crates/frontend/dist/`.

Release builds call `https://api.cadiotheka.com` by default. Set
`CADIOTHEKA_API_ORIGIN` (an absolute origin without a trailing slash) to target
another backend, or leave it empty to use same-origin API paths. The CSP allows
any `https://*.cadiotheka.com` host; an API outside that domain also needs a
matching `_headers` entry. Non-PR frontend CI builds read the
`CADIOTHEKA_API_ORIGIN` repository variable for the same purpose; pull-request
previews use an empty origin and no backend, so API requests target the preview
host and fail.

## Backend Deployment

1. Create a D1 database:

    ```bash
    npx wrangler d1 create cadiotheka
    ```

2. Update `crates/backend/wrangler.toml` with the database ID from step 1.

    The backend uses these short Worker bindings:
    - `DB` for the D1 database
    - `AUTH` for the KV namespace used by OAuth state and sessions
    - `PROJECT_ASSETS` for the R2 bucket that stores project assets
    - `GLB_CONVERSION` for the queue that converts IFC models to GLB
    - `RATE_LIMITER` for per-client rate limits

3. Create a KV namespace for OAuth state and sessions:

    ```bash
    npx wrangler kv:namespace create AUTH
    ```

    Then copy the resulting ID into `crates/backend/wrangler.toml` under `[[kv_namespaces]]`.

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

5. Create the `cadiotheka-assets` bucket if it does not exist, attach a public domain, and point `ASSET_ORIGIN` at it. The backend redirects IFC downloads to this host, so without it downloads fail even though uploads succeed.

    ```bash
    npx wrangler r2 bucket create cadiotheka-assets
    npx wrangler r2 bucket domain add cadiotheka-assets --domain assets.cadiotheka.com
    ```

    Keep `ASSET_ORIGIN` in `crates/backend/wrangler.toml` pointing at that hostname.

6. Apply the tracked migrations:

    ```bash
    cd crates/backend
    npx wrangler d1 migrations apply cadiotheka --remote
    ```

    Databases that predate tracked migrations should first apply the pending
    files in `crates/backend/migrations/history/` manually, then run the command above.

    Create the first accounts and projects through the deployed application UI or API.

7. Build and deploy:
    ```bash
    cd crates/backend
    worker-build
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
