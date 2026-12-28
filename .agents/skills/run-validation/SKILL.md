---
name: run-validation
description: Run the full Cadiotheka validation suite (cargo test, clippy, fmt, cargo-machete, and cargo-deny) and report the results clearly.
---

# Run the Cadiotheka Validation Suite

Use this skill when the user wants to verify the project state or before finishing a change.

## Steps

1. Run the suite exactly as CI does:

    ```bash
    just validate
    ```

2. If `just` is unavailable, run the same pieces by hand from the repository root:

    ```bash
    (cd crates/frontend && cargo clippy --locked --target wasm32-unknown-unknown --all-targets --all-features -- -W clippy::pedantic -D warnings -A clippy::must_use_candidate -A clippy::too_many_lines)
    (cd crates/backend && cargo clippy --locked --all-targets --all-features -- -W clippy::pedantic -D warnings -A clippy::must_use_candidate -A clippy::too_many_lines)
    (cd crates/backend && cargo clippy --locked --target wasm32-unknown-unknown --all-targets --all-features -- -W clippy::pedantic -D warnings -A clippy::must_use_candidate -A clippy::too_many_lines)
    cargo fmt --all -- --check
    cargo test --locked -p backend -p shared
    cargo test --locked -p frontend --lib
    cargo machete
    cargo deny check
    ```

    If `cargo-machete` or `cargo-deny` is missing, install it first:

    ```bash
    cargo binstall cargo-machete --no-confirm --force
    cargo binstall cargo-deny --no-confirm --force
    ```

3. Report the outcome concisely:
    - List any failing command and the relevant error lines.
    - If everything passes, state that clearly.
    - Do not claim validation passed unless you ran the commands and saw success.

## Notes

- The frontend's tests run on the host target from the repository root; do not run them from `crates/frontend/`, whose `.cargo/config.toml` switches cargo to wasm, where a test binary cannot execute.
- The backend is linted for both the host and `wasm32-unknown-unknown` targets.
- `cargo machete` and `cargo deny check` are required checks; fix unused dependencies or dependency-policy failures before claiming validation passed.
- If a command fails, stop and report the error; do not hide it.
