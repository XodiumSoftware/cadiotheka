use worker::{Headers, Request, Response, Result};

use crate::utils::{forbidden, is_https_request};

/// Credentialed browser access granted to one trusted origin.
///
/// Any other origin receives `Access-Control-Allow-Origin: *` without
/// `Access-Control-Allow-Credentials`, so it can read public data but cannot
/// read a signed-in response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CorsPolicy {
    allow_origin: String,
    credentials: bool,
}

impl CorsPolicy {
    /// Resolves the policy for a request from its `Origin` header and scheme.
    pub(crate) fn from_request(req: &Request) -> Self {
        let origin = req.headers().get("Origin").ok().flatten();
        resolve_cors(origin.as_deref(), !is_https_request(req))
    }
}

/// Resolves the CORS policy for an optional request origin.
///
/// `allow_local_dev` mirrors [`CorsPolicy::from_request`]: localhost is trusted
/// only when the API request itself arrived over plain HTTP.
fn resolve_cors(origin: Option<&str>, allow_local_dev: bool) -> CorsPolicy {
    match origin {
        Some(origin) if shared::origins::is_trusted_origin(origin, allow_local_dev) => CorsPolicy {
            allow_origin: origin.to_owned(),
            credentials: true,
        },
        _ => CorsPolicy {
            allow_origin: "*".to_owned(),
            credentials: false,
        },
    }
}

/// Adds CORS headers to a response so a trusted frontend can read its body.
///
/// Returns the original response unchanged if its headers are immutable
/// (e.g. redirects created with `Response::redirect`). Propagates any other
/// header error so CORS misconfigurations are not silently ignored.
pub(crate) fn add_cors_headers(mut resp: Response, policy: &CorsPolicy) -> Result<Response> {
    let headers = resp.headers_mut();
    match apply_cors_headers(headers, policy) {
        Ok(()) => Ok(resp),
        Err(err) if is_immutable_headers_error(&err) => Ok(resp),
        Err(err) => Err(err),
    }
}

/// Writes the CORS response headers described by `policy` into `headers`.
fn apply_cors_headers(headers: &Headers, policy: &CorsPolicy) -> Result<()> {
    headers.set("Access-Control-Allow-Origin", &policy.allow_origin)?;
    headers.set(
        "Access-Control-Allow-Methods",
        "GET, POST, PUT, PATCH, DELETE, OPTIONS",
    )?;
    headers.set("Access-Control-Allow-Headers", "Content-Type")?;
    if policy.credentials {
        headers.set("Access-Control-Allow-Credentials", "true")?;
    }
    headers.set("Access-Control-Expose-Headers", EXPOSED_HEADERS)?;
    add_vary(headers, "Origin")?;
    Ok(())
}

/// Adds `value` to the response's `Vary` header without dropping existing
/// entries such as the listing cache's `Cookie`.
fn add_vary(headers: &Headers, value: &str) -> Result<()> {
    let existing = headers.get("Vary")?.unwrap_or_default();
    if existing
        .split(',')
        .any(|item| item.trim().eq_ignore_ascii_case(value))
    {
        return Ok(());
    }
    let merged = if existing.is_empty() {
        value.to_owned()
    } else {
        format!("{existing}, {value}")
    };
    headers.set("Vary", &merged)
}

/// Response headers a cross-origin reader is allowed to see.
///
/// `X-Total-Count` carries the size of a filtered listing, which the client
/// cannot derive from a single page.
const EXPOSED_HEADERS: &str = crate::cache::TOTAL_COUNT_HEADER;

/// Heuristic to detect the immutable-headers error returned by `web_sys` when
/// trying to mutate a response with a guard such as a redirect.
fn is_immutable_headers_error(err: &worker::Error) -> bool {
    let message = err.to_string().to_lowercase();
    message.contains("immutable")
        || message.contains("guard")
        || message.contains("headers are immutable")
}

/// Responds to CORS preflight requests.
pub(crate) fn cors_preflight(policy: &CorsPolicy) -> Result<Response> {
    let mut resp = Response::empty()?;
    apply_cors_headers(resp.headers_mut(), policy)?;
    Ok(resp)
}

/// Rejects a browser request that did not originate from a trusted frontend.
///
/// CSRF is not prevented by CORS: a cross-site form POST is a simple request
/// that never asks for permission, and the session cookie rides along on
/// HTTPS. Checking the browser-supplied `Origin` (or, when it is absent,
/// `Sec-Fetch-Site`) before routing blocks those requests even when they do
/// not need to read the response.
///
/// This also covers `/login/*`, which is a GET but starts a stateful OAuth
/// flow and installs the state cookie. Callbacks keep their own state-cookie
/// check because they are top-level navigations from an identity provider.
///
/// Non-browser clients send neither header and are allowed through; they do not
/// carry a victim's browser cookies.
pub(crate) fn reject_untrusted_origin(req: &Request) -> Result<Option<Response>> {
    let headers = req.headers();
    let origin = headers.get("Origin")?;
    let site = headers.get("Sec-Fetch-Site")?;

    if browser_origin_allowed(origin.as_deref(), site.as_deref(), !is_https_request(req)) {
        Ok(None)
    } else {
        Ok(Some(forbidden("Cross-origin request rejected")?))
    }
}

/// Decides whether a browser request carries a trustworthy origin.
fn browser_origin_allowed(
    origin: Option<&str>,
    sec_fetch_site: Option<&str>,
    allow_local_dev: bool,
) -> bool {
    match origin {
        Some(origin) => shared::origins::is_trusted_origin(origin, allow_local_dev),
        None => sec_fetch_site.is_none_or(|site| matches!(site, "same-origin" | "none")),
    }
}

/// Builds a generic 500 response with CORS headers so trusted frontend error
/// handlers can read it when an unhandled worker error occurs.
///
/// The raw error is logged server-side and never sent to the client: error
/// strings can contain database details, OAuth response bodies, or other
/// internals that must not leak to browsers.
pub(crate) fn error_response_with_cors(
    err: &worker::Error,
    policy: &CorsPolicy,
) -> Result<Response> {
    worker::console_error!("unhandled request error: {err}");
    let resp = crate::utils::error_response("Internal Server Error", 500)?;
    add_cors_headers(resp, policy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_origins_get_credentialed_cors() {
        let policy = resolve_cors(Some("https://cadiotheka.com"), false);
        assert_eq!(
            policy,
            CorsPolicy {
                allow_origin: "https://cadiotheka.com".to_owned(),
                credentials: true,
            }
        );
        assert_eq!(
            resolve_cors(Some("https://xodium.org"), false),
            CorsPolicy {
                allow_origin: "https://xodium.org".to_owned(),
                credentials: true,
            }
        );
    }

    #[test]
    fn preview_origins_get_credentialed_cors() {
        assert_eq!(
            resolve_cors(Some("https://dev.cadiotheka.pages.dev"), false),
            CorsPolicy {
                allow_origin: "https://dev.cadiotheka.pages.dev".to_owned(),
                credentials: true,
            }
        );
    }

    #[test]
    fn unknown_origins_get_public_cors_without_credentials() {
        assert_eq!(
            resolve_cors(Some("https://evil.example"), false),
            CorsPolicy {
                allow_origin: "*".to_owned(),
                credentials: false,
            }
        );
    }

    #[test]
    fn malformed_origins_get_public_cors() {
        for origin in [
            "https://evil.example/path",
            "null",
            "https://cadiotheka.com, https://evil.example",
        ] {
            assert_eq!(
                resolve_cors(Some(origin), false),
                CorsPolicy {
                    allow_origin: "*".to_owned(),
                    credentials: false,
                },
                "{origin}"
            );
        }
    }

    #[test]
    fn missing_origin_gets_public_cors() {
        assert_eq!(
            resolve_cors(None, false),
            CorsPolicy {
                allow_origin: "*".to_owned(),
                credentials: false,
            }
        );
    }

    #[test]
    fn localhost_gets_credentialed_cors_only_in_http_dev() {
        let origin = Some("http://localhost:8080");
        assert_eq!(
            resolve_cors(origin, true),
            CorsPolicy {
                allow_origin: "http://localhost:8080".to_owned(),
                credentials: true,
            }
        );
        assert_eq!(
            resolve_cors(origin, false),
            CorsPolicy {
                allow_origin: "*".to_owned(),
                credentials: false,
            }
        );
    }

    #[test]
    fn trusted_origins_may_mutate() {
        for origin in [
            Some("https://cadiotheka.com"),
            Some("https://www.cadiotheka.com"),
            Some("https://dev.cadiotheka.pages.dev"),
            Some("https://xodium.org"),
        ] {
            assert!(browser_origin_allowed(origin, None, false), "{origin:?}");
        }
    }

    #[test]
    fn untrusted_origins_may_not_mutate() {
        assert!(!browser_origin_allowed(
            Some("https://evil.example"),
            None,
            false
        ));
    }

    #[test]
    fn missing_origin_falls_back_to_fetch_metadata() {
        assert!(browser_origin_allowed(None, None, false));
        assert!(browser_origin_allowed(None, Some("same-origin"), false));
        assert!(browser_origin_allowed(None, Some("none"), false));
        assert!(!browser_origin_allowed(None, Some("same-site"), false));
        assert!(!browser_origin_allowed(None, Some("cross-site"), false));
    }

    #[test]
    fn localhost_mutations_require_http_dev() {
        let origin = Some("http://localhost:8080");
        assert!(browser_origin_allowed(origin, None, true));
        assert!(!browser_origin_allowed(origin, None, false));
    }
}
