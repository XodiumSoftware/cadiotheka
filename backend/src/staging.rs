//! Guards that keep a staging deployment pointed at a snapshot, not at
//! production.
//!
//! Staging serves realistic data by importing a scrubbed production D1 export,
//! so the safest possible failure is a request that would write to something
//! unreachable from the snapshot. This module exposes the switch the staging
//! configuration turns on and the predicates the write paths consult, keeping
//! the safety rule testable without a Worker.
//!
//! A staging Worker has its own D1 database, KV namespace and R2 bucket, so its
//! writes never reach production. The guard adds a second, independent check:
//! an environment flagged as staging refuses the write-shaped behaviour that a
//! snapshot cannot absorb safely — account creation, passkey registration, and
//! asset mutation — so a misconfigured binding fails closed rather than quietly
//! writing into a production namespace.

use worker::{Env, Response, RouteContext};

use crate::utils::forbidden;

/// Variable that marks an environment as staging.
const STAGING_VAR: &str = "CADIOTHEKA_STAGING";

/// Returns whether this Worker is the staging deployment.
///
/// Read from `vars`, so it is a build-time property of the deployment rather
/// than something a request can influence.
#[must_use]
pub(crate) fn is_staging(env: &Env) -> bool {
    env.var(STAGING_VAR)
        .map(|value| value.to_string())
        .is_ok_and(|value| is_truthy(&value))
}

/// Parses the staging marker.
///
/// Only an explicit affirmative counts, so a typo in the variable fails toward
/// production behaviour rather than silently disabling it.
#[must_use]
fn is_truthy(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

/// Refuses a write whose result the snapshot cannot safely absorb.
///
/// Returns `Some(403)` in staging and `None` in production and local dev, so a
/// handler can short-circuit with `?` semantics:
///
/// ```ignore
/// if let Some(response) = staging::refuse_write(&ctx, "account creation")? {
///     return Ok(response);
/// }
/// ```
///
/// Account creation, passkey registration and asset uploads are the operations
/// a scrubbed snapshot cannot represent: the first two would leave credentials
/// that only work on staging, and the third would mix staging models into a
/// shared asset store. Everything else writes to the staging database, which is
/// rebuilt from the next snapshot.
pub(crate) fn refuse_write(
    ctx: &RouteContext<()>,
    reason: &str,
) -> worker::Result<Option<Response>> {
    if !is_staging(&ctx.env) {
        return Ok(None);
    }
    forbidden(&format!("{reason} is unavailable on staging")).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn affirmative_values_enable_staging() {
        for value in ["1", "true", "TRUE", "yes", "on", " true "] {
            assert!(is_truthy(value), "{value:?}");
        }
    }

    #[test]
    fn other_values_keep_production_behaviour() {
        for value in ["", "0", "false", "no", "off", "staging", "2"] {
            assert!(!is_truthy(value), "{value:?}");
        }
    }
}
