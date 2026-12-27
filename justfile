# Cadiotheka task runner
# Install `just` once: https://github.com/casey/just

# PowerShell is the default shell on Windows (the plain `sh` there rejects `&&`).
[windows]
set shell := ["powershell.exe", "-NoProfile", "-Command"]

# The frontend's build output directory
_pages-dir := "crates/frontend/dist"

_default:
    @just --list

# Lint the frontend (its `.cargo/config.toml` pins the wasm32 target)
[unix]
lint-frontend:
    cd crates/frontend && cargo clippy --locked --target wasm32-unknown-unknown --all-targets --all-features -- -W clippy::pedantic -D warnings -A clippy::must_use_candidate -A clippy::too_many_lines

[windows]
lint-frontend:
    Set-Location crates/frontend; cargo clippy --locked --target wasm32-unknown-unknown --all-targets --all-features -- -W clippy::pedantic -D warnings -A clippy::must_use_candidate -A clippy::too_many_lines

# Lint the backend for the native target (lints configured in workspace Cargo.toml)
[unix]
lint-backend:
    cd crates/backend && cargo clippy --locked --all-targets --all-features -- -W clippy::pedantic -D warnings -A clippy::must_use_candidate -A clippy::too_many_lines

[windows]
lint-backend:
    Set-Location crates/backend; cargo clippy --locked --all-targets --all-features -- -W clippy::pedantic -D warnings -A clippy::must_use_candidate -A clippy::too_many_lines

# Lint the backend for the WASM target (lints configured in workspace Cargo.toml)
[unix]
lint-backend-wasm:
    cd crates/backend && cargo clippy --locked --target wasm32-unknown-unknown --all-targets --all-features -- -W clippy::pedantic -D warnings -A clippy::must_use_candidate -A clippy::too_many_lines

[windows]
lint-backend-wasm:
    Set-Location crates/backend; cargo clippy --locked --target wasm32-unknown-unknown --all-targets --all-features -- -W clippy::pedantic -D warnings -A clippy::must_use_candidate -A clippy::too_many_lines

# Run all lints (frontend, then both backend targets)
lint: lint-frontend lint-backend lint-backend-wasm

# Check formatting across the workspace
fmt-check:
    cargo fmt --all -- --check

# Format the workspace
fmt:
    cargo fmt --all

# Run the test suite (the frontend's tests run on the host)
test: test-backend test-frontend

# Run backend and shared tests
test-backend:
    cargo test --locked -p backend -p shared

# Run the frontend's tests on the host target
#
# The wasm target cannot execute a test binary, and `crates/frontend/.cargo/config.toml`
# pins wasm, so this must run from the workspace root.
test-frontend:
    cargo test --locked -p frontend --lib

# Find unused dependencies
machete:
    cargo machete

# Check dependency licenses, advisories, bans, and sources
deps-audit:
    cargo deny check

# Run the full validation suite used in CI
validate: lint fmt-check test machete

# Serve the backend locally with Wrangler
[unix]
serve-backend:
    cd crates/backend && npx wrangler dev

[windows]
serve-backend:
    Set-Location crates/backend; npx wrangler dev

# Serve the frontend locally (backend must be running on port 8787)
[unix]
serve-frontend:
    cd crates/frontend && trunk serve --port 8080

[windows]
serve-frontend:
    Set-Location crates/frontend; trunk serve --port 8080

# Apply tracked D1 migrations to the local database
[unix]
migrate-local:
    cd crates/backend && npx wrangler d1 migrations apply cadiotheka --local

[windows]
migrate-local:
    Set-Location crates/backend; npx wrangler d1 migrations apply cadiotheka --local

# Apply tracked D1 migrations to the remote database
[unix]
migrate-remote:
    cd crates/backend && npx wrangler d1 migrations apply cadiotheka --remote

[windows]
migrate-remote:
    Set-Location crates/backend; npx wrangler d1 migrations apply cadiotheka --remote

# Build the frontend for release
[unix]
build-frontend:
    cd crates/frontend && trunk build --release

[windows]
build-frontend:
    Set-Location crates/frontend; trunk build --release

# Build the backend worker bundle for Wrangler
[unix]
build-backend:
    cd crates/backend && worker-build

[windows]
build-backend:
    Set-Location crates/backend; worker-build

# Build both targets for a manual Cloudflare Pages deploy
build: build-frontend build-backend
    @echo "Deploy with: npx wrangler pages deploy {{ _pages-dir }} --project-name=cadiotheka"

# Apply tracked D1 migrations to the staging database
[unix]
staging-migrate:
    cd crates/backend && npx wrangler d1 migrations apply cadiotheka-staging --remote --config wrangler.staging.toml

[windows]
staging-migrate:
    Set-Location crates/backend; npx wrangler d1 migrations apply cadiotheka-staging --remote --config wrangler.staging.toml

# Export a production snapshot to crates/backend/staging/snapshot.sql
#
# The migration bookkeeping and SQLite's sequence table are dropped from the
# dump: staging tracks its own migrations, and importing theirs collides on the
# primary key.
[unix]
staging-export:
    mkdir -p crates/backend/staging
    cd crates/backend && npx wrangler d1 export cadiotheka --remote --output staging/snapshot.raw.sql --no-schema
    grep -vE 'INSERT INTO "(d1_migrations|sqlite_sequence)"' crates/backend/staging/snapshot.raw.sql > crates/backend/staging/snapshot.sql
    rm crates/backend/staging/snapshot.raw.sql

[windows]
staging-export:
    New-Item -ItemType Directory -Force crates/backend/staging | Out-Null
    Set-Location crates/backend; npx wrangler d1 export cadiotheka --remote --output staging/snapshot.raw.sql --no-schema
    Get-Content crates/backend/staging/snapshot.raw.sql | Where-Object { $_ -notmatch 'INSERT INTO "(d1_migrations|sqlite_sequence)"' } | Set-Content crates/backend/staging/snapshot.sql
    Remove-Item crates/backend/staging/snapshot.raw.sql

# Import the last snapshot into the staging database (schema comes from migrations)
[unix]
staging-import:
    cd crates/backend && npx wrangler d1 execute cadiotheka-staging --remote --config wrangler.staging.toml --file staging/reset.sql -y
    cd crates/backend && npx wrangler d1 execute cadiotheka-staging --remote --config wrangler.staging.toml --file staging/snapshot.sql -y

[windows]
staging-import:
    Set-Location crates/backend; npx wrangler d1 execute cadiotheka-staging --remote --config wrangler.staging.toml --file staging/reset.sql -y
    Set-Location crates/backend; npx wrangler d1 execute cadiotheka-staging --remote --config wrangler.staging.toml --file staging/snapshot.sql -y

# Strip PII and credentials from the imported staging data
[unix]
staging-scrub:
    cd crates/backend && npx wrangler d1 execute cadiotheka-staging --remote --config wrangler.staging.toml --file staging/scrub.sql -y

[windows]
staging-scrub:
    Set-Location crates/backend; npx wrangler d1 execute cadiotheka-staging --remote --config wrangler.staging.toml --file staging/scrub.sql -y

# Rebuild staging from a fresh, scrubbed production snapshot
staging-refresh: staging-export staging-import staging-scrub
    @echo "Staging refreshed from the snapshot in crates/backend/staging/snapshot.sql"

# Deploy the Worker to staging
[unix]
staging-deploy:
    cd crates/backend && worker-build && npx wrangler deploy --config wrangler.staging.toml

[windows]
staging-deploy:
    Set-Location crates/backend; worker-build; npx wrangler deploy --config wrangler.staging.toml

# Remove frontend build output and cached tooling
[unix]
clean-frontend:
    rm -rf {{ _pages-dir }}
    rm -rf crates/frontend/.trunk

[windows]
clean-frontend:
    Remove-Item -Recurse -Force {{ _pages-dir }}, crates/frontend/.trunk -ErrorAction SilentlyContinue; exit 0

# Remove the backend worker bundle and local Wrangler state
[unix]
clean-backend:
    rm -rf crates/backend/build
    rm -rf crates/backend/.wrangler

[windows]
clean-backend:
    Remove-Item -Recurse -Force crates/backend/build, crates/backend/.wrangler -ErrorAction SilentlyContinue; exit 0

# Remove every build artifact, including Cargo's cache
clean: clean-frontend clean-backend
    cargo clean
