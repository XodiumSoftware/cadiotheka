# Cadiotheka — Agents Context

## Project at a Glance

- **Name:** Cadiotheka
- **Type:** Rust workspace with three members:
    - `frontend` — browser-only WebAssembly app drawn with GPUI (`gpui-pre`) on a canvas backend, bundled by Trunk.
    - `backend` — Cloudflare Worker with D1, KV, R2, Queues, and rate limiting.
    - `shared` — wire types, route paths, validation constants, and tag helpers used by both crates.
- **Language:** Rust (edition 2024)
- **Build Tool:** Cargo + [Trunk](https://trunkrs.dev/)
- **Target:** `wasm32-unknown-unknown`
- **License:** AGPL-3.0

## APIs & Tools

| Category          | Technology                                                                             | Purpose                      |
| ----------------- | -------------------------------------------------------------------------------------- | ---------------------------- |
| **Core Language** | [Rust](https://www.rust-lang.org/) nightly (pinned; the backend also builds on stable) | Systems/application language |
| **UI Framework**  | [GPUI](https://github.com/zed-industries/zed) via the `gpui-pre` and `gpui-web` crates | Browser GUI                  |
| **Web Bundler**   | [Trunk](https://trunkrs.dev/)                                                          | WASM build and dev server    |
| **Build Tool**    | [Cargo](https://doc.rust-lang.org/cargo/)                                              | Build automation             |
| **CI/CD**         | GitHub Actions                                                                         | Builds, tests, releases      |

## Quick Commands

The `justfile` wraps the common flows; `just` with no argument lists the recipes.

```bash
# The local validation suite: lint, fmt-check, tests, cargo-machete, and cargo-deny.
just validate

# Dependency licenses, advisories, bans, and sources.
just deps-audit

# Lint the frontend, then both backend targets.
just lint

# Run the worker, shared, and frontend tests on the host.
just test

# Serve the web app locally (backend must be running on port 8787).
just serve-backend    # npx wrangler dev
just serve-frontend   # trunk serve on 8080

# Apply tracked D1 migrations.
just migrate-local    # local database
just migrate-remote   # production database

# The same work without just:
(cd crates/frontend && cargo clippy --target wasm32-unknown-unknown --all-targets --all-features)
(cd crates/backend && cargo clippy --all-targets --all-features)
(cd crates/backend && cargo clippy --target wasm32-unknown-unknown --all-targets --all-features)
cargo test -p backend -p shared
cargo test -p frontend --lib
(cd crates/frontend && trunk build --release)
(cd crates/backend && worker-build)
```

## Build Pipeline

- `crates/frontend/.cargo/config.toml` pins `target = "wasm32-unknown-unknown"`, so every cargo command run from `crates/frontend/` builds wasm; a `--target` flag there is redundant but explicit.
- The same config enables `+atomics`, shared memory, and `-Zbuild-std` because gpui-web's threaded dispatcher needs a `SharedArrayBuffer`-backed memory. It relies on the nightly toolchain's `rust-src` component (pinned in `rust-toolchain.toml`), and the first build recompiles the wasm standard library.
- The COOP/COEP headers in `Trunk.toml` and `assets/static/_headers` are load-bearing: without cross-origin isolation the browser refuses the shared memory and the app cannot start.
- `crates/frontend/Trunk.toml` serves on port 8080, proxies `/data/`, `/login/`, and `/auth/` to the backend on 8787, and sets the COOP/COEP headers the renderer needs.
- `crates/frontend/index.html` copies `assets/static/favicon.svg`, `assets/static/security.txt`, and `assets/static/_headers` into `dist/`. The `_headers` file carries the production CSP and the COOP/COEP pair, and the build job fails if it is missing.
- Fonts are embedded with `include_bytes!` in `crates/frontend/src/lib.rs`, so they need no copy step.
- The GitHub workflow pins Trunk's version with an inline `# renovate: datasource=... depName=...` comment.
- Builds go through `sccache`, set as `rustc-wrapper` in each crate's `.cargo/config.toml`. It caches `cargo build`, `cargo clippy` and `cargo test` across `cargo clean`, new worktrees and the other gpui projects; `sccache --show-stats` reports the hit rate and `sccache --stop-server` releases the daemon. The wrapper needs the server running, so a build that warns it cannot connect wants `sccache --start-server`.

## Testing

- `cargo test -p backend -p shared` and `cargo test -p frontend --lib` run the suites. The frontend's tests build and run on the host, which is why its modules live in `lib.rs`.
- The frontend's wasm target cannot execute a test binary; wasm-only breakage is caught by the clippy job, which compiles every target for `wasm32-unknown-unknown`.
- Add tests for new modules and edge cases where applicable.

## Data Sources

- The backend owns the canonical data in D1.
- The frontend does **not** embed JSON fixtures; it fetches accounts from `/data/accounts` and projects from `/data/projects`.
- Database layout is versioned in `crates/backend/migrations/`, starting with `0001_baseline.sql`; apply changes with `wrangler d1 migrations apply`. `crates/backend/migrations/history/` holds the pre-baseline manual migrations for databases created before tracking; Wrangler only reads top-level `.sql` files in `migrations/`, so this subdirectory is not applied as a tracked migration.

## Project Structure

```
cadiotheka/
├── Cargo.toml                         # Workspace configuration
├── justfile                           # Task runner mirroring CI
├── crates/
│   ├── frontend/
│   │   ├── .cargo/config.toml         # Pins the wasm32 target
│   │   ├── Cargo.toml
│   │   ├── Trunk.toml                 # Dev server, API proxy, wasm-opt level
│   │   ├── index.html                 # Trunk entry, copies assets into dist/
│   │   ├── assets/
│   │   │   ├── fonts/                 # Lilex, embedded at build
│   │   │   └── static/                # favicon.svg, security.txt and _headers
│   │   └── src/
│   │       ├── lib.rs                 # Module tree, fonts, GPUI bootstrap
│   │       ├── main.rs                # Wasm entry point calling `run()`
│   │       ├── app.rs                 # Root view: state, modals, keys, directives
│   │       ├── route.rs               # Hash routes and browser history
│   │       ├── theme.rs               # Palette and shape tokens
│   │       ├── hover.rs               # Eased hover colour transitions
│   │       ├── utils.rs               # Formatting and small shared helpers
│   │       ├── data/                  # Wire types and endpoint fetchers
│   │       ├── store.rs + store/      # One GPUI entity per state concern
│   │       ├── three_d_viewer/        # WebGL2 viewer: host, renderer, scene, upload, state
│   │       └── components/
│   │           ├── shortcuts.rs       # Keystroke matching and dispatch
│   │           ├── layout/            # Page bands: header, hero, footer
│   │           └── ui/                # Primitives, icons, and modals
│   ├── backend/
│   │   ├── Cargo.toml
│   │   ├── wrangler.toml              # D1 binding, worker entry
│   │   ├── migrations/                # Tracked D1 migrations, starting with the baseline
│   │   │   └── history/               # Pre-baseline migrations for existing databases
│   │   └── src/
│   │       ├── lib.rs                 # Router (build_router), fetch entry point
│   │       ├── cors.rs                # CORS headers and preflight handling
│   │       ├── guards.rs              # Auth/rate-limit guard helpers
│   │       ├── utils.rs               # Bindings (DB_BINDING etc.), error response helpers
│   │       └── api/                   # Route handlers (accounts.rs, projects.rs, ...)
│   └── shared/
│       └── src/                       # Wire types, routes, validation constants, tag helpers
└── .github/workflows/                 # CI/CD
```

## Architecture

### Entry Points

1. **`crates/frontend/src/lib.rs`** — declares the whole module tree, installs the embedded fonts, and runs `gpui::Application::run_embedded` on the web platform.
2. **`crates/frontend/src/main.rs`** — the wasm entry point, which just calls `frontend::run()`.
3. **`crates/frontend/src/app.rs`** — the `App` root view: grid state, modal host, keystroke observers, and search directives.
4. **`crates/frontend/src/components/layout/*.rs`** — the page bands, in reading order.
5. **`crates/backend/src/lib.rs`** — Cloudflare Worker entry point with `#[event(fetch)]` and route definitions.
6. **`crates/backend/src/api/*.rs`** — Route handlers grouped by entity.

### Frontend State

- `store.rs` builds `Store` from one GPUI entity per concern (accounts, projects, current user, modals, passkeys, search, toasts); each entity lives in its own file under `store/`.
- `app.rs` owns separate `Entity<ModelViewer>`s for the Model and Cross section tiles' DOM canvases. Each viewer fetches the selected GLB and owns a `three-d` renderer and animation loop; the Model viewer's state is saved, and both viewers are torn down when the project modal closes.
- `route.rs` mirrors the open modal into the URL fragment: `#/projects/<id>` deep-links a project, `#/accounts/<id>` a profile, and `#/login` sign-in. A project outside the loaded grid page is fetched by id, and a link the visitor may not see rewrites the address bar back to the grid. Opening a routed modal pushes a history entry and closing it steps back, so Back and Forward replay modal transitions; a deep link is seeded over the grid entry so closing it returns to the grid instead of leaving the site. The modal store stays the source of truth — routes only mirror it. The mouse's back and forward buttons drive the same traversal, since the web platform cancels the browser's default handling of them.
- `data/` holds wire types and fetchers. The project types, tags, routes, and search parameter names come from `shared`; the local account record adapts the shared account shape with a parsed timestamp and UI-specific defaults.
- `components/shortcuts.rs` matches a keystroke against the `KeyCombo`s that buttons and menu rows report.
- Tags are a global, user-created catalog stored in D1. `store/tags.rs` loads it once per session; the grid, the project modal, and the tag picker resolve project tag ids through `tag_badge` in `components/ui/overflow_row.rs`, falling back to the raw id when a tag is missing.

### GPUI Notes

- Hover only fires for elements with an id, and a child's hitbox covers just its own box. For area-wide hover, put `group(...)` on the container and `group_hover(...)` on the child that should react.
- `Div` wraps text by default (`WhiteSpace::Normal`); `.whitespace_nowrap()` is opt-in for labels that must stay on one line.
- `img()` fetches through the app's HTTP client, so avatar hosts need entries in the CSP `connect-src` as well as `img-src`. GitHub avatars live on `avatars.githubusercontent.com`; Google profile pictures live on `*.googleusercontent.com`.
- `motion::duration` and `motion::delay` collapse transitions, scroll easing, tooltips, and viewer teardown when the browser requests reduced motion; loaders swap to static text in that mode. `App::document_title` keeps `document.title` in step with the open modal and loaded project/profile.
- Release builds default to `https://api.cadiotheka.com`; `crates/frontend/src/data/origin.rs` reads `CADIOTHEKA_API_ORIGIN` at compile time to target another backend. An empty value keeps API paths same-origin: pull-request previews use this because they have no backend, so those requests fail rather than reaching production. `_headers` allows any `https://*.cadiotheka.com` host, so a custom API outside that domain also needs a CSP entry; any new host a fetcher targets needs the same addition.
- Browser-facing origin trust lives in `crates/shared/src/origins.rs`: credentialed CORS, OAuth and logout redirects, and passkey origin checks all use that allowlist, and `crates/backend/src/lib.rs` rejects state-changing requests and untrusted login initiation from browsers. Add new deployment hosts there rather than echoing `Origin` in `cors.rs`.
- Passkey RP IDs resolve by request: `localhost` for local dev, `cadiotheka.pages.dev` for Pages previews, and `WEBAUTHN_RP_ID` for production. A custom preview domain outside pages.dev needs its own RP ID strategy.
- The 3D viewers are fixed DOM canvases layered above GPUI's canvas. Their bounds, opacity, and visibility are re-applied from `three_d_viewer/host.rs` on every animation frame. They must stay hidden while nested dialogs or tile drags cover their tiles, because they would otherwise swallow pointer input, and GPUI controls over a model belong in its tile header, outside the canvas rectangle.

## Key Conventions

- Follow Rust naming conventions and idioms.
- Keep code safe: `unsafe_code` is forbidden via `[lints.rust]` in `Cargo.toml`.
- Address all `cargo clippy` warnings; the workspace denies all pedantic lints.
- Use clear module boundaries as the project grows.
- Prefer immutable data and explicit error handling (`Result`, `Option`).
- **Register every module in the crate root.** The frontend's root is `crates/frontend/src/lib.rs`; the backend's is `crates/backend/src/lib.rs`. Do not use `mod.rs` files, and do not nest `mod` declarations inside any other `.rs` file. Group the declarations in nested `mod` blocks that mirror the directory structure.
- Use `snake_case` for all Rust source filenames. Compound module names should be split with underscores (e.g. `project_card.rs`, `account_menu.rs`, `corner_frame.rs`), not concatenated.
- Icons live under `components/ui/icons/`, one file per category (`action`, `brand`, `detail`, `navigation`, `status`); add a glyph to the file matching its purpose, and delete icons that lose their last caller.
- When adding crate dependencies, look up the latest version on [crates.io](https://crates.io) rather than guessing or reusing an old version from another crate in the workspace.
- Pin every workflow `uses:` reference to a full commit SHA with a trailing `# vX.Y.Z` comment. Renovate updates the SHA and the comment together.
- Reserve `#[allow(dead_code)]` for API surface that is exercised by tests or kept for imminent work; if nothing will call it, remove it.
- Backend route handlers live under `crates/backend/src/api/` and are wired in `crates/backend/src/lib.rs`.
- Backend binding names (`DB_BINDING`, `AUTH_KV_BINDING`, ...) are private consts in `crates/backend/src/utils.rs` behind accessor helpers reused by API modules.
- Tags are user-created rows in the D1 `tags` table. Project rows store tag ids as JSON arrays; `crates/shared/src/tags.rs` owns slug normalization, the 20-tag/50-character limits, and the badge palette. New tags are created from the draft project editor, and tag editing is draft-only in the UI.
- `verified` columns are stored as SQLite integers (`0`/`1`), not booleans, because D1 returns them as numbers.
- **Do not add `//` inline comments.** Use `///` doc comments (or `//!` module docs) to explain intent; keep the code itself self-documenting.

## Important Notes

- This is a hub for CAD creators, not a programming library.
- The project is in early development; structure will evolve.
- The 3D IFC viewer renders the selected version (newest initially) in the project modal's Model and Cross section tiles. The Model tile's camera and theme are account-scoped: each project's saved view lives under `cameras.<project id>` in `viewer_preferences`, capped at 16 entries.

## Xodium Relationship

Cadiotheka is a Xodium project and runs as a live demo embedded on `xodium.org`. Two consequences:

- `crates/frontend/assets/static/_headers` keeps `frame-ancestors 'self' https://xodium.org https://www.xodium.org`. Setting it to `'none'` breaks the embed.
- OAuth supplies the app's own absolute origin as the callback return target, so an embedded session returns to Cadiotheka rather than the embedding site's origin; `API.md` describes the handoff.

## CI/CD

GitHub Actions workflows in `.github/workflows/` handle building, testing, and releases:

- **frontend.yml** — wasm clippy with `-D warnings`, `cargo fmt --check`, `cargo-machete`, `cargo-deny`, host-target frontend tests, a release Trunk build that asserts `dist/_headers` exists, then a Cloudflare Pages deploy (path-filtered). Push and manual builds read the `CADIOTHEKA_API_ORIGIN` repository variable, defaulting to the production API; pull-request previews use an empty origin and no backend, so API requests target the preview host and fail.
- **backend.yml** — clippy for the host and wasm targets, tests for both the worker and `shared`, `cargo-machete`, `cargo-deny`, `worker-build`, then a deploy on `main`.
- **audit.yml** — weekly `cargo audit` run against `Cargo.lock`; also available via `workflow_dispatch`.

The frontend and backend push/pull-request path filters both include `justfile` and `deny.toml` alongside their crate, shared, workspace, toolchain, and workflow files.

## Adding Components

### Adding a New Module

1. Create the file under the directory that matches its role (`components/layout`, `components/ui`, `data`, `store`, ...).
2. Declare it in the owning crate root (`crates/frontend/src/lib.rs`, `crates/backend/src/lib.rs`) inside the matching `mod` group.
3. Keep public APIs minimal and well-named.
4. Add tests for new behavior.

### Adding Utilities

1. Add small reusable helpers to an existing module or a new `src/utils.rs`.
2. Prefer pure functions and avoid global mutable state.

## Agent Memory

Any Claude Code memory under `.claude/` is local to one machine and gitignored
(`/.claude`), so it is not shared across PCs or committed. Keep durable project
knowledge in the tracked docs (`README.md`, `GUIDE.md`, `API.md`, this file)
rather than relying on `.claude/memory/`.
