//! Web entry point for the GPUI frontend.
//!
//! The application itself lives in the crate's library; this binary only
//! starts it, and a native build exists solely so `cargo test` can link the
//! binary target.

#[cfg(target_family = "wasm")]
fn main() {
    frontend::run();
}

#[cfg(not(target_family = "wasm"))]
fn main() {}
