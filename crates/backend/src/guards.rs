use worker::{Request, Response, Result, RouteContext};

use crate::api::accounts::Account;
use crate::api::session::read_session;
use crate::utils::{RateLimitNamespace, check_rate_limit, unauthorized};

/// Outcome of running authentication guards.
///
/// Guards either allow the handler to continue with an authenticated account,
/// or short-circuit the request with a response (e.g. rate limit exceeded).
pub(crate) enum GuardOutcome {
    /// The guard passed and the caller may proceed with the account.
    Account(Box<Account>),
    /// The guard failed; the caller should return this response immediately.
    Response(Box<Response>),
}

/// Requires a valid session, returning the authenticated account when one
/// exists.
///
/// Unauthenticated requests short-circuit with a `401 Unauthorized` response
/// the caller should return immediately. This is used for mutation handlers
/// that need authentication but no rate limiting.
pub(crate) async fn require_auth(req: &Request, ctx: &RouteContext<()>) -> Result<GuardOutcome> {
    Ok(match read_session(req, ctx).await? {
        Some(account) => GuardOutcome::Account(Box::new(account)),
        None => GuardOutcome::Response(Box::new(unauthorized("Unauthorized")?)),
    })
}

/// Verifies rate limit and session, returning the authenticated account when
/// both pass.
///
/// This is useful for mutation handlers that should be rate-limited and require
/// a logged-in user.
///
/// The rate limit is checked before the session, so unauthenticated requests
/// consume the same per-IP budget as authenticated ones. That is intended: the
/// limiter is keyed by client IP rather than by account, so an anonymous caller
/// is charged for its own traffic. Checking the session first would let an
/// unauthenticated flood reach the session lookup unthrottled, and would also
/// make the cost of a request depend on whether its cookie happened to be valid.
/// A caller that stays within the limit and still has no session gets the usual
/// `401`, so the ordering does not turn authentication failures into `429`s.
pub(crate) async fn require_auth_with_rate_limit(
    req: &Request,
    ctx: &RouteContext<()>,
    namespace: RateLimitNamespace,
) -> Result<GuardOutcome> {
    if let Some(response) = check_rate_limit(req, ctx, namespace).await? {
        return Ok(GuardOutcome::Response(Box::new(response)));
    }
    require_auth(req, ctx).await
}
