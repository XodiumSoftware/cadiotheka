//! Shared origin constants used when validating post-auth redirects.
//!
//! Both the backend redirect validator and any frontend redirect logic should
//! agree on which origins are safe.

/// Production origins allowed for post-auth browser redirects.
pub const ALLOWED_REDIRECT_ORIGINS: &[&str] =
    &["https://cadiotheka.com", "https://www.cadiotheka.com"];

/// Hosts allowed for non-HTTPS development origins, on any port.
///
/// Trunk serves the frontend on a configurable port, so the port cannot be
/// part of the allow list.
pub const ALLOWED_LOCALHOST_HOSTS: &[&str] = &["localhost"];
