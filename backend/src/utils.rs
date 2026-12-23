use base64::Engine as _;
use shared::origins::is_trusted_origin;
use shared::pagination::{DEFAULT_LIST_LIMIT, MAX_LIST_LIMIT};
use worker::wasm_bindgen::JsCast;
use worker::{
    Bucket, D1Database, Env, KvStore, Queue, RateLimiter, Request, Response, Result, RouteContext,
    wasm_bindgen,
};

/// D1 database binding configured in `wrangler.toml`.
const DB_BINDING: &str = "DB";
/// KV namespace binding used for session state.
const AUTH_KV_BINDING: &str = "AUTH";
/// R2 bucket binding used for project assets (IFC models, icons, etc.).
pub(crate) const PROJECT_ASSETS_R2_BINDING: &str = "PROJECT_ASSETS";
/// Rate Limiting binding used to throttle requests per client and namespace.
const RATE_LIMIT_BINDING: &str = "RATE_LIMITER";
/// Queue binding used to offload GLB conversion from request handlers.
pub(crate) const GLB_CONVERSION_QUEUE_BINDING: &str = "GLB_CONVERSION";

/// Returns the D1 database binding configured for this worker.
pub(crate) fn db(ctx: &RouteContext<()>) -> Result<D1Database> {
    db_env(&ctx.env)
}

/// Returns the D1 database binding from an [`Env`], for use outside a request.
pub(crate) fn db_env(env: &Env) -> Result<D1Database> {
    env.d1(DB_BINDING)
}

/// Returns the KV namespace binding used for session state.
pub(crate) fn kv(ctx: &RouteContext<()>) -> Result<KvStore> {
    kv_env(&ctx.env)
}

/// Returns the KV namespace binding from an [`Env`], for use outside a request.
pub(crate) fn kv_env(env: &Env) -> Result<KvStore> {
    env.kv(AUTH_KV_BINDING)
}

/// Returns the R2 bucket used for project assets.
pub(crate) fn assets_bucket(ctx: &RouteContext<()>) -> Result<Bucket> {
    assets_bucket_env(&ctx.env)
}

/// Returns the R2 bucket from an [`Env`], for use outside a request.
pub(crate) fn assets_bucket_env(env: &Env) -> Result<Bucket> {
    env.bucket(PROJECT_ASSETS_R2_BINDING)
}

/// Returns the rate limiter binding used to throttle requests.
pub(crate) fn rate_limiter(ctx: &RouteContext<()>) -> Result<RateLimiter> {
    ctx.env.rate_limiter(RATE_LIMIT_BINDING)
}

/// Returns the queue used to schedule GLB conversions.
pub(crate) fn glb_conversion_queue(env: &Env) -> Result<Queue> {
    env.queue(GLB_CONVERSION_QUEUE_BINDING)
}

/// Namespaces used with the rate limiter binding.
///
/// Each variant produces a stable `snake_case` key so limits are grouped by
/// feature rather than by raw strings that are easy to mistype.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RateLimitNamespace {
    /// OAuth login initiation.
    OauthLogin,
    /// OAuth callback exchange.
    OauthCallback,
    /// Passkey registration and authentication ceremonies.
    Passkey,
    /// Project creation.
    ProjectCreate,
    /// Tag creation.
    TagCreate,
    /// IFC model upload.
    IfcUpload,
    /// IFC model deletion.
    IfcDelete,
    /// GLB conversion.
    GlbConvert,
    /// Project download counter.
    Downloads,
}

impl std::fmt::Display for RateLimitNamespace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::OauthLogin => "oauth_login",
            Self::OauthCallback => "oauth_callback",
            Self::Passkey => "passkey",
            Self::ProjectCreate => "project_create",
            Self::TagCreate => "tag_create",
            Self::IfcUpload => "ifc_upload",
            Self::IfcDelete => "ifc_delete",
            Self::GlbConvert => "glb_convert",
            Self::Downloads => "downloads",
        };
        write!(f, "{s}")
    }
}

/// Builds a JSON error response with the given message and HTTP status.
///
/// The response body has the shape `{"error": "message"}`. This is used
/// instead of `Response::error` so the frontend can reliably parse error
/// payloads as JSON.
pub(crate) fn error_response(message: &str, status: u16) -> Result<Response> {
    Ok(Response::from_json(&serde_json::json!({ "error": message }))?.with_status(status))
}

/// Builds a 400 Bad Request error response.
pub(crate) fn bad_request(message: &str) -> Result<Response> {
    error_response(message, 400)
}

/// Extracts a required path parameter, returning `Ok(value)` when present and
/// an internal error (surfaced as a 500) when missing or empty.
///
/// Missing parameters indicate a route registered without its placeholder,
/// which is a server-side bug rather than a client error.
pub(crate) fn required_param(ctx: &RouteContext<()>, name: &str) -> Result<String> {
    match ctx.param(name) {
        Some(value) if !value.is_empty() => Ok(value.clone()),
        _ => Err(worker::Error::RustError(format!(
            "missing path parameter: {name}"
        ))),
    }
}

/// Builds a 401 Unauthorized error response.
pub(crate) fn unauthorized(message: &str) -> Result<Response> {
    error_response(message, 401)
}

/// Builds a 403 Forbidden error response.
pub(crate) fn forbidden(message: &str) -> Result<Response> {
    error_response(message, 403)
}

/// Builds a 404 Not Found error response.
pub(crate) fn not_found(message: &str) -> Result<Response> {
    error_response(message, 404)
}

/// Returns the best-effort client IP from Cloudflare/forwarded headers.
fn client_ip(req: &Request) -> String {
    let headers = req.headers();
    let header = |name: &str| headers.get(name).ok().flatten();
    resolve_client_ip(&header)
}

/// Resolves the client IP from the `CF-Connecting-IP` and `X-Forwarded-For`
/// headers, preferring Cloudflare's connecting IP and falling back to the first
/// hop of a forwarded chain. Returns `unknown` when neither is present.
///
/// `header` returns the value of a header by name, so the logic is testable
/// without a live [`Request`].
fn resolve_client_ip(header: &dyn Fn(&str) -> Option<String>) -> String {
    header("CF-Connecting-IP")
        .or_else(|| {
            header("X-Forwarded-For")
                .and_then(|value| value.split(',').next().map(str::trim).map(String::from))
        })
        .unwrap_or_else(|| "unknown".to_string())
}

/// Checks whether the request is within the rate limit for the given namespace.
///
/// Returns `Ok(None)` when the request may proceed. Returns `Ok(Some(response))`
/// with a `429 Too Many Requests` response when the limit is exceeded.
pub(crate) async fn check_rate_limit(
    req: &Request,
    ctx: &RouteContext<()>,
    namespace: RateLimitNamespace,
) -> Result<Option<Response>> {
    let key = format!("{namespace}:{}", client_ip(req));
    let outcome = rate_limiter(ctx)?.limit(key).await?;
    if !outcome.success {
        return Ok(Some(error_response(
            "Rate limit exceeded. Please try again later.",
            429,
        )?));
    }
    Ok(None)
}

/// Wraps an error value into a `worker::Error::RustError`.
pub(crate) fn rust_err<E: std::fmt::Display>(err: E) -> worker::Error {
    worker::Error::RustError(err.to_string())
}

/// Returns the current UTC time as an RFC 3339 timestamp.
#[must_use]
pub(crate) fn now_timestamp() -> String {
    String::from(worker::js_sys::Date::new_0().to_iso_string())
}

/// Fills a new byte array from the JavaScript `crypto.getRandomValues` API.
///
/// Workers exposes system randomness only through the `crypto` global, so this
/// is the shared entry point for identifiers and `WebAuthn` challenges.
pub(crate) fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let crypto = worker::js_sys::Reflect::get(&worker::js_sys::global(), &"crypto".into())
        .map_err(|err| rust_err(format!("crypto unavailable: {err:?}")))?;
    let crypto = crypto
        .dyn_into::<worker::js_sys::Object>()
        .map_err(|_| rust_err("crypto is not an object"))?;
    let get_random_values = worker::js_sys::Reflect::get(&crypto, &"getRandomValues".into())
        .map_err(|err| rust_err(format!("crypto.getRandomValues unavailable: {err:?}")))?;
    let get_random_values = get_random_values
        .dyn_into::<worker::js_sys::Function>()
        .map_err(|_| rust_err("crypto.getRandomValues is not a function"))?;
    let len = u32::try_from(N).map_err(|_| rust_err("random buffer is too large"))?;
    let array = worker::js_sys::Uint8Array::new_with_length(len);
    get_random_values
        .call1(&crypto, &array)
        .map_err(|err| rust_err(format!("crypto.getRandomValues failed: {err:?}")))?;
    let mut bytes = [0; N];
    array.copy_to(&mut bytes);
    Ok(bytes)
}

/// Returns a new opaque 128-bit identifier encoded as base64url text.
pub(crate) fn random_id() -> Result<String> {
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random_bytes::<16>()?))
}

/// Converts an optional string into a D1-compatible `JsValue`.
///
/// D1 rejects JavaScript `undefined` values, which is what `Option::into`
/// currently produces for `None`. This helper emits an explicit SQL `NULL`
/// (`JsValue::NULL`) instead.
pub(crate) fn js_option(value: Option<String>) -> wasm_bindgen::JsValue {
    match value {
        Some(s) => s.into(),
        None => wasm_bindgen::JsValue::NULL,
    }
}

/// Returns a public origin for the request, preferring the `X-Forwarded-Host`
/// and `X-Forwarded-Proto` headers used by Cloudflare, then falling back to
/// the request's own URL origin (including the port when present).
///
/// This is used to build OAuth redirect URLs that must match the registered
/// callback origin.
pub(crate) fn public_origin(req: &Request) -> String {
    let headers = req.headers();
    let host = headers
        .get("X-Forwarded-Host")
        .ok()
        .flatten()
        .or_else(|| {
            req.url().ok().map(|url| {
                let mut host = url.host_str().unwrap_or("").to_string();
                if let Some(port) = url.port() {
                    host.push(':');
                    host.push_str(&port.to_string());
                }
                host
            })
        })
        .unwrap_or_default();
    let proto = headers
        .get("X-Forwarded-Proto")
        .ok()
        .flatten()
        .unwrap_or_else(|| {
            req.url()
                .ok()
                .map_or_else(|| "https".to_string(), |url| url.scheme().to_string())
        });
    format!("{proto}://{host}")
}

/// Resolves the `limit` and `offset` query parameters of a list request into a
/// bounded D1 window.
///
/// Values that are missing, unparsable, or out of range fall back to safe
/// defaults instead of failing the request, keeping list endpoints tolerant of
/// sloppy clients while guaranteeing every query is bounded.
pub(crate) fn list_window(url: &worker::Url) -> (u32, u32) {
    let limit = query_param(url, "limit")
        .and_then(|value| value.parse::<u32>().ok())
        .map_or(DEFAULT_LIST_LIMIT, |limit| limit.clamp(1, MAX_LIST_LIMIT));
    let offset = query_param(url, "offset")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0);
    (limit, offset)
}

/// Returns the value of a query parameter from a URL, if present.
pub(crate) fn query_param(url: &worker::Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

/// Returns a safe redirect target from a query parameter.
///
/// Accepts:
/// - relative paths starting with `/` (returned as-is),
/// - absolute URLs whose origin is trusted by
///   [`shared::origins::is_trusted_origin`], including Pages previews,
/// - `http://localhost` origins on any port when the request itself is not
///   HTTPS.
///
/// URLs containing credentials or protocol-relative URLs are rejected.
/// Relative paths containing control characters are rejected because the
/// target is written into a `Location` header. Any other value returns
/// `None`.
pub(crate) fn safe_redirect_target(
    is_https: bool,
    url: &worker::Url,
    param: &str,
) -> Option<String> {
    let target = query_param(url, param)?;
    if target.starts_with('/') && !target.starts_with("//") {
        if target.chars().any(char::is_control) {
            return None;
        }
        return Some(target);
    }

    let parsed = worker::Url::parse(&target).ok()?;
    let host = parsed.host_str()?;
    let origin = format!(
        "{}://{}{}",
        parsed.scheme(),
        host,
        format_port(parsed.port())
    );

    if parsed.username() != "" || parsed.password().is_some() {
        return None;
    }

    is_trusted_origin(&origin, !is_https).then_some(target)
}

fn format_port(port: Option<u16>) -> String {
    match port {
        Some(p) => format!(":{p}"),
        None => String::new(),
    }
}

/// Returns whether a request was made over HTTPS based on its URL scheme.
pub(crate) fn is_https_request(req: &Request) -> bool {
    req.url().ok().is_none_or(|u| u.scheme() == "https")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_ip_prefers_cf_connecting_header() {
        let header = |name: &str| match name {
            "CF-Connecting-IP" => Some("203.0.113.7".to_string()),
            "X-Forwarded-For" => Some("198.51.100.1, 10.0.0.1".to_string()),
            _ => None,
        };
        assert_eq!(resolve_client_ip(&header), "203.0.113.7");
    }

    #[test]
    fn client_ip_falls_back_to_first_forwarded_hop() {
        let header = |name: &str| match name {
            "X-Forwarded-For" => Some("198.51.100.1, 10.0.0.1".to_string()),
            _ => None,
        };
        assert_eq!(resolve_client_ip(&header), "198.51.100.1");
    }

    #[test]
    fn client_ip_trims_whitespace_in_forwarded_hop() {
        let header = |name: &str| match name {
            "X-Forwarded-For" => Some("  192.0.2.9 , 10.0.0.1".to_string()),
            _ => None,
        };
        assert_eq!(resolve_client_ip(&header), "192.0.2.9");
    }

    #[test]
    fn client_ip_is_unknown_without_headers() {
        let header = |_: &str| None;
        assert_eq!(resolve_client_ip(&header), "unknown");
    }

    #[test]
    fn rate_limit_namespaces_have_distinct_stable_keys() {
        let namespaces = [
            RateLimitNamespace::OauthLogin,
            RateLimitNamespace::OauthCallback,
            RateLimitNamespace::Passkey,
            RateLimitNamespace::ProjectCreate,
            RateLimitNamespace::TagCreate,
            RateLimitNamespace::IfcUpload,
            RateLimitNamespace::IfcDelete,
            RateLimitNamespace::GlbConvert,
            RateLimitNamespace::Downloads,
        ];
        let keys: Vec<String> = namespaces.iter().map(ToString::to_string).collect();
        assert_eq!(
            keys,
            [
                "oauth_login",
                "oauth_callback",
                "passkey",
                "project_create",
                "tag_create",
                "ifc_upload",
                "ifc_delete",
                "glb_convert",
                "downloads",
            ]
        );
        let mut unique = keys.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), keys.len(), "namespace keys must be distinct");
    }

    #[test]
    fn list_window_defaults_when_params_are_missing() -> Result<(), worker::url::ParseError> {
        let url = worker::Url::parse("https://api.cadiotheka.com/data/projects")?;
        assert_eq!(list_window(&url), (DEFAULT_LIST_LIMIT, 0));
        Ok(())
    }

    #[test]
    fn list_window_parses_limit_and_offset() -> Result<(), worker::url::ParseError> {
        let url =
            worker::Url::parse("https://api.cadiotheka.com/data/projects?limit=25&offset=50")?;
        assert_eq!(list_window(&url), (25, 50));
        Ok(())
    }

    #[test]
    fn list_window_clamps_limit_to_bounds() -> Result<(), worker::url::ParseError> {
        let url = worker::Url::parse("https://api.cadiotheka.com/data/projects?limit=99999")?;
        assert_eq!(list_window(&url), (MAX_LIST_LIMIT, 0));
        let url = worker::Url::parse("https://api.cadiotheka.com/data/projects?limit=0")?;
        assert_eq!(list_window(&url), (1, 0));
        Ok(())
    }

    #[test]
    fn list_window_falls_back_for_unparsable_params() -> Result<(), worker::url::ParseError> {
        let url =
            worker::Url::parse("https://api.cadiotheka.com/data/projects?limit=abc&offset=-5")?;
        assert_eq!(list_window(&url), (DEFAULT_LIST_LIMIT, 0));
        Ok(())
    }

    #[test]
    fn safe_redirect_target_accepts_relative_paths() -> Result<(), worker::url::ParseError> {
        let url =
            worker::Url::parse("https://api.cadiotheka.com/auth/logout?redirect_to=/projects")?;
        assert_eq!(
            safe_redirect_target(true, &url, "redirect_to"),
            Some("/projects".to_string())
        );
        Ok(())
    }

    #[test]
    fn safe_redirect_target_accepts_allowed_origin() -> Result<(), worker::url::ParseError> {
        let url = worker::Url::parse(
            "https://api.cadiotheka.com/auth/logout?redirect_to=https://cadiotheka.com/",
        )?;
        assert_eq!(
            safe_redirect_target(true, &url, "redirect_to"),
            Some("https://cadiotheka.com/".to_string())
        );
        Ok(())
    }

    #[test]
    fn safe_redirect_target_accepts_pages_preview() -> Result<(), worker::url::ParseError> {
        let url = worker::Url::parse(
            "https://api.cadiotheka.com/auth/logout?redirect_to=https://dev.cadiotheka.pages.dev/",
        )?;
        assert_eq!(
            safe_redirect_target(true, &url, "redirect_to"),
            Some("https://dev.cadiotheka.pages.dev/".to_string())
        );
        Ok(())
    }

    #[test]
    fn safe_redirect_target_accepts_localhost_for_http_dev() -> Result<(), worker::url::ParseError>
    {
        let url = worker::Url::parse(
            "http://localhost:8787/auth/logout?redirect_to=http://localhost:8080/index.html%23dev",
        )?;
        assert_eq!(
            safe_redirect_target(false, &url, "redirect_to"),
            Some("http://localhost:8080/index.html#dev".to_string())
        );
        Ok(())
    }

    #[test]
    fn safe_redirect_target_rejects_control_characters() -> Result<(), worker::url::ParseError> {
        let url = worker::Url::parse(
            "https://api.cadiotheka.com/auth/logout?redirect_to=/%0d%0aInjected:%20yes",
        )?;
        assert_eq!(safe_redirect_target(true, &url, "redirect_to"), None);
        Ok(())
    }

    #[test]
    fn safe_redirect_target_rejects_protocol_relative_url() -> Result<(), worker::url::ParseError> {
        let url =
            worker::Url::parse("https://api.cadiotheka.com/auth/logout?redirect_to=//evil.com")?;
        assert_eq!(safe_redirect_target(true, &url, "redirect_to"), None);
        Ok(())
    }

    #[test]
    fn safe_redirect_target_rejects_unknown_origin() -> Result<(), worker::url::ParseError> {
        let url = worker::Url::parse(
            "https://api.cadiotheka.com/auth/logout?redirect_to=https://evil.com/",
        )?;
        assert_eq!(safe_redirect_target(true, &url, "redirect_to"), None);
        Ok(())
    }

    #[test]
    fn safe_redirect_target_accepts_any_localhost_port_for_http_dev()
    -> Result<(), worker::url::ParseError> {
        let url = worker::Url::parse(
            "http://localhost:8787/auth/logout?redirect_to=http://localhost:9999/",
        )?;
        assert_eq!(
            safe_redirect_target(false, &url, "redirect_to"),
            Some("http://localhost:9999/".to_string())
        );
        Ok(())
    }

    #[test]
    fn safe_redirect_target_rejects_localhost_over_https() -> Result<(), worker::url::ParseError> {
        let url = worker::Url::parse(
            "https://api.cadiotheka.com/auth/logout?redirect_to=http://localhost:8080/",
        )?;
        assert_eq!(safe_redirect_target(true, &url, "redirect_to"), None);
        Ok(())
    }

    #[test]
    fn safe_redirect_target_rejects_https_localhost_for_http_dev()
    -> Result<(), worker::url::ParseError> {
        let url = worker::Url::parse(
            "http://localhost:8787/auth/logout?redirect_to=https://localhost:8080/",
        )?;
        assert_eq!(safe_redirect_target(false, &url, "redirect_to"), None);
        Ok(())
    }

    #[test]
    fn safe_redirect_target_rejects_port_on_other_hosts() -> Result<(), worker::url::ParseError> {
        let url = worker::Url::parse(
            "http://localhost:8787/auth/logout?redirect_to=https://example.com:8443/",
        )?;
        assert_eq!(safe_redirect_target(false, &url, "redirect_to"), None);
        Ok(())
    }

    #[test]
    fn safe_redirect_target_rejects_url_with_credentials() -> Result<(), worker::url::ParseError> {
        let url = worker::Url::parse(
            "http://localhost:8787/auth/logout?redirect_to=http://user:pass@localhost:8080/",
        )?;
        assert_eq!(safe_redirect_target(false, &url, "redirect_to"), None);
        Ok(())
    }

    #[test]
    fn safe_redirect_target_returns_none_for_missing_param() -> Result<(), worker::url::ParseError>
    {
        let url = worker::Url::parse("https://api.cadiotheka.com/auth/logout")?;
        assert_eq!(safe_redirect_target(true, &url, "redirect_to"), None);
        Ok(())
    }
}
