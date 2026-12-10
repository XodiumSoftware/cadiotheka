use base64::Engine as _;
use cookie::{Cookie, SameSite};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use worker::{
    Headers, Request, Response, ResponseBody, ResponseBuilder, Result, RouteContext, console_log,
};

use crate::api::accounts::{Account, fetch_account};
use crate::utils::{
    bad_request, db, is_https_request, kv, public_origin, rust_err, safe_redirect_target,
    unauthorized,
};

const SESSION_COOKIE_NAME_PREFIX: &str = "__Host-session";
const SESSION_COOKIE_NAME_PLAIN: &str = "session";
const SESSION_TTL_SECONDS: u64 = 7 * 24 * 60 * 60;

/// Session lifetime as a `std::time::Duration` for the cookie builder.
fn session_ttl() -> std::time::Duration {
    std::time::Duration::from_secs(SESSION_TTL_SECONDS)
}

/// Stored session metadata, keyed by session id in KV.
#[derive(Debug, Serialize, Deserialize)]
struct SessionData {
    account_id: String,
}

/// A signed session cookie value.
#[derive(Debug, Serialize, Deserialize)]
struct SessionCookie {
    id: String,
    sig: String,
}

fn session_secret(ctx: &RouteContext<()>) -> Result<String> {
    Ok(ctx.env.secret("SESSION_SECRET")?.to_string())
}

type HmacSha256 = Hmac<Sha256>;

fn sign(secret: &str, id: &str) -> Result<String> {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).map_err(rust_err)?;
    mac.update(id.as_bytes());
    Ok(hex::encode(mac.finalize().into_bytes()))
}

fn verify_signature(secret: &str, id: &str, sig: &str) -> Result<bool> {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).map_err(rust_err)?;
    mac.update(id.as_bytes());
    let Ok(sig_bytes) = hex::decode(sig) else {
        return Ok(false);
    };
    Ok(mac.verify_slice(&sig_bytes).is_ok())
}

/// Returns the cookie name to use based on whether the request is HTTPS.
///
/// The `__Host-` prefix requires `Secure`, so it can only be used on HTTPS.
/// Plain HTTP (local dev) falls back to the unprefixed name without `Secure`.
fn session_cookie_name(is_https: bool) -> &'static str {
    if is_https {
        SESSION_COOKIE_NAME_PREFIX
    } else {
        SESSION_COOKIE_NAME_PLAIN
    }
}

fn is_https_origin(origin: &str) -> bool {
    origin.starts_with("https://")
}

/// Builds a `Set-Cookie` header value for a session.
///
/// HTTPS uses `SameSite=None` so the cookie is sent to the API subdomain from
/// the frontend origin. HTTP (local dev) uses `SameSite=Lax`.
///
/// The value is already base64url-encoded, so [`Cookie::encoded`] percent-encodes
/// it idempotently; `Cookie` itself no longer implements `Display`.
fn build_session_cookie(name: &str, encoded: &str, is_https: bool) -> String {
    let same_site = if is_https {
        SameSite::None
    } else {
        SameSite::Lax
    };
    Cookie::build((name, encoded))
        .max_age(session_ttl())
        .path("/")
        .http_only(true)
        .secure(is_https)
        .same_site(same_site)
        .build()
        .encoded()
        .to_string()
}

/// Builds a cookie-clearing `Set-Cookie` header value.
fn build_clear_cookie(name: &str, is_https: bool) -> String {
    let same_site = if is_https {
        SameSite::None
    } else {
        SameSite::Lax
    };
    Cookie::build((name, ""))
        .max_age(std::time::Duration::ZERO)
        .path("/")
        .http_only(true)
        .secure(is_https)
        .same_site(same_site)
        .build()
        .encoded()
        .to_string()
}

/// Builds the HTML bridge that installs the session cookies and sends the
/// browser to `redirect_to`.
///
/// OAuth and passkey sign-in both finish with a top-level navigation, so they
/// answer with a tiny HTML page rather than a `302`: the cookies are set on the
/// API origin before the browser moves to the frontend, and the meta refresh
/// plus script cover browsers that block one or the other.
pub(crate) fn session_redirect(redirect_to: &str, cookies: &[String]) -> Result<Response> {
    let redirect_to = html_escape::encode_text(redirect_to);
    let html = format!(
        r#"<!doctype html>
<html>
  <head>
    <meta charset="utf-8">
    <meta http-equiv='refresh' content='0; url={redirect_to}'>
    <title>Redirecting...</title>
  </head>
  <body>
    <p>Redirecting to <a href='{redirect_to}'>Cadiotheka</a>...</p>
    <script>window.location.replace('{redirect_to}');</script>
  </body>
</html>"#
    );

    let headers = Headers::new();
    headers.set("Content-Type", "text/html; charset=utf-8")?;
    for value in cookies {
        headers.append("Set-Cookie", value)?;
    }

    Ok(ResponseBuilder::new()
        .with_status(200)
        .with_headers(headers)
        .body(ResponseBody::Body(html.into())))
}

/// Creates a session for the given account and returns the `Set-Cookie` header
/// value the caller attaches to a redirect response.
pub(crate) async fn create_session(
    ctx: &RouteContext<()>,
    account: &Account,
    req: &Request,
) -> Result<Vec<String>> {
    let is_https = is_https_origin(&public_origin(req));
    let cookie_name = session_cookie_name(is_https);

    let secret = session_secret(ctx)?;
    let id = uuid::Uuid::new_v4().to_string();
    let sig = sign(&secret, &id)?;
    let data = SessionData {
        account_id: account.id.clone(),
    };

    kv(ctx)?
        .put(&id, &serde_json::to_string(&data).map_err(rust_err)?)?
        .expiration_ttl(SESSION_TTL_SECONDS)
        .execute()
        .await?;

    let cookie = serde_json::to_string(&SessionCookie { id, sig }).map_err(rust_err)?;
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(cookie);
    let value = build_session_cookie(cookie_name, &encoded, is_https);
    console_log!(
        "create_session: origin={} name={}",
        public_origin(req),
        cookie_name
    );
    Ok(vec![value])
}

/// Reads the session cookie from the request, validates its signature, looks it
/// up in KV, and returns the associated account. Returns `None` if there is
/// no session or it is invalid/expired.
pub(crate) async fn read_session(req: &Request, ctx: &RouteContext<()>) -> Result<Option<Account>> {
    let Some(cookie_header) = req.headers().get("Cookie")? else {
        console_log!(
            "read_session: no Cookie header present (origin={})",
            public_origin(req)
        );
        return Ok(None);
    };

    let is_https = is_https_origin(&public_origin(req));
    let cookie_name = session_cookie_name(is_https);
    console_log!(
        "read_session: public_origin={} is_https={} cookie_name={}",
        public_origin(req),
        is_https,
        cookie_name
    );

    let encoded = Cookie::split_parse(&cookie_header)
        .filter_map(Result::ok)
        .find(|cookie| cookie.name() == cookie_name)
        .map(|cookie| cookie.value().to_owned());

    let Some(encoded) = encoded else {
        console_log!(
            "read_session: cookie {} not found (origin={})",
            cookie_name,
            public_origin(req)
        );
        return Ok(None);
    };

    let Ok(decoded) = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(encoded) else {
        console_log!("read_session: failed to base64-decode session cookie");
        return Ok(None);
    };

    let Ok(cookie) = serde_json::from_slice::<SessionCookie>(&decoded) else {
        console_log!("read_session: failed to parse session cookie JSON");
        return Ok(None);
    };

    let secret = session_secret(ctx)?;
    if !verify_signature(&secret, &cookie.id, &cookie.sig)? {
        console_log!("read_session: session cookie signature invalid");
        return Ok(None);
    }

    let Some(value) = kv(ctx)?.get(&cookie.id).text().await? else {
        console_log!("read_session: session id not found in KV");
        return Ok(None);
    };

    let Ok(data) = serde_json::from_str::<SessionData>(&value) else {
        console_log!("read_session: failed to parse session data from KV");
        return Ok(None);
    };

    let account = fetch_account(ctx, &data.account_id).await?;
    if account.is_none() {
        console_log!("read_session: no account found for session");
    }
    Ok(account)
}

/// Updates the currently authenticated account.
///
/// Accepts a JSON body with the fields the user is allowed to edit themselves.
/// Currently only `bio` and `viewer_preferences` are supported.
pub(crate) async fn update_me(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    #[derive(Deserialize)]
    struct UpdatePayload {
        bio: Option<String>,
        viewer_preferences: Option<String>,
    }

    let Some(account) = read_session(&req, &ctx).await? else {
        return unauthorized("Unauthorized");
    };
    let payload: UpdatePayload = req.json().await?;

    if let Some(bio) = &payload.bio
        && shared::validation::exceeds(bio, shared::validation::MAX_BIO_LENGTH)
    {
        return bad_request(&shared::validation::bio_too_long_message());
    }

    if let Some(prefs) = &payload.viewer_preferences
        && prefs.len() > shared::validation::MAX_VIEWER_PREFERENCES_BYTES
    {
        return bad_request(&shared::validation::viewer_preferences_too_large_message());
    }

    let db = db(&ctx)?;
    match (payload.bio, payload.viewer_preferences) {
        (Some(bio), Some(prefs)) => {
            db.prepare("UPDATE accounts SET bio = ?1, viewer_preferences = ?2 WHERE id = ?3")
                .bind(&[bio.into(), prefs.into(), account.id.into()])?
                .run()
                .await?;
        }
        (Some(bio), None) => {
            db.prepare("UPDATE accounts SET bio = ?1 WHERE id = ?2")
                .bind(&[bio.into(), account.id.into()])?
                .run()
                .await?;
        }
        (None, Some(prefs)) => {
            db.prepare("UPDATE accounts SET viewer_preferences = ?1 WHERE id = ?2")
                .bind(&[prefs.into(), account.id.into()])?
                .run()
                .await?;
        }
        (None, None) => {}
    }

    match kv(&ctx) {
        Ok(kv) => crate::cache::invalidate_list(&kv, crate::cache::ACCOUNTS_LIST_PATH).await,
        Err(err) => worker::console_log!("update_me: no KV binding: {err:?}"),
    }

    Response::empty()
}

/// Reports whether the request carries a valid session.
///
/// Returns only a boolean: the session cookie is `HttpOnly`, and the frontend
/// runs on a different origin from the API, so a page has no other way to find
/// out. Nothing about the account is returned, and the endpoint is safe to
/// call for anonymous visitors — it answers `401` to nobody.
pub(crate) async fn session_status(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let authenticated = read_session(&req, &ctx).await?.is_some();
    Response::from_json(&serde_json::json!({ "authenticated": authenticated }))
}

/// Returns the currently authenticated account wrapped in `{ "account": ... }`,
/// or 401 if the request is not authenticated.
pub(crate) async fn me(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    match read_session(&req, &ctx).await? {
        Some(account) => Response::from_json(&serde_json::json!({ "account": account })),
        None => unauthorized("Unauthorized"),
    }
}

/// Row shape used when reading the `viewer_preferences` column.
#[derive(Deserialize)]
struct PreferencesRow {
    viewer_preferences: String,
}

/// Returns the viewer preferences for the currently authenticated account,
/// or 401 if not authenticated.
pub(crate) async fn me_viewer_preferences(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let Some(account) = read_session(&req, &ctx).await? else {
        return unauthorized("Unauthorized");
    };

    let row = db(&ctx)?
        .prepare("SELECT viewer_preferences FROM accounts WHERE id = ?1")
        .bind(&[account.id.into()])?
        .all()
        .await?
        .results::<PreferencesRow>()?
        .into_iter()
        .next();

    let preferences = row.map_or_else(|| "{}".to_string(), |r| r.viewer_preferences);
    Response::from_json(&serde_json::json!({ "viewer_preferences": preferences }))
}

/// Builds an HTTP redirect response that clears the session cookie.
/// Clears the session cookie and removes the session from KV, then redirects
/// the browser to a safe frontend location.
///
/// The redirect target is read from the `redirect_to` query parameter. If it
/// is missing or not a safe relative path or allowed origin, the request's
/// public origin is used as a fallback.
pub(crate) async fn logout(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let is_https = is_https_request(&req);
    let cookie_name = session_cookie_name(is_https);

    let redirect_to = req
        .url()
        .ok()
        .and_then(|url| safe_redirect_target(is_https, &url, "redirect_to"))
        .unwrap_or_else(|| public_origin(&req));

    let Some(cookie_header) = req.headers().get("Cookie")? else {
        return build_logout_response(redirect_to, cookie_name, is_https);
    };

    let encoded = Cookie::split_parse(&cookie_header)
        .filter_map(Result::ok)
        .find(|cookie| cookie.name() == cookie_name)
        .map(|cookie| cookie.value().to_owned());

    if let Some(encoded) = encoded
        && let Ok(decoded) = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(encoded)
        && let Ok(cookie) = serde_json::from_slice::<SessionCookie>(&decoded)
    {
        let secret = session_secret(&ctx)?;
        if verify_signature(&secret, &cookie.id, &cookie.sig)?
            && let Err(err) = kv(&ctx)?.delete(&cookie.id).await
        {
            console_log!("logout: failed to delete session {}: {err:?}", cookie.id);
        }
    }

    build_logout_response(redirect_to, cookie_name, is_https)
}

#[allow(clippy::needless_pass_by_value)]
fn build_logout_response(origin: String, cookie_name: &str, is_https: bool) -> Result<Response> {
    let headers = Headers::new();
    headers.append("Set-Cookie", &build_clear_cookie(cookie_name, is_https))?;
    headers.set("Location", &origin)?;

    Ok(ResponseBuilder::new()
        .with_status(302)
        .with_headers(headers)
        .empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_signature_roundtrips() -> Result<(), worker::Error> {
        let secret = "test-secret";
        let id = "session-id";
        let sig = sign(secret, id)?;
        assert!(verify_signature(secret, id, &sig)?);
        Ok(())
    }

    #[test]
    fn session_signature_rejects_wrong_secret() -> Result<(), worker::Error> {
        let id = "session-id";
        let sig = sign("correct-secret", id)?;
        assert!(!verify_signature("wrong-secret", id, &sig)?);
        Ok(())
    }

    #[test]
    fn session_signature_rejects_malformed_hex() -> Result<(), worker::Error> {
        assert!(!verify_signature("secret", "session-id", "not-hex")?);
        Ok(())
    }

    #[test]
    fn session_cookie_is_base64_encoded_json() -> Result<(), Box<dyn std::error::Error>> {
        let id = "session-id".to_string();
        let sig = "session-sig".to_string();
        let cookie = SessionCookie { id, sig };
        let json = serde_json::to_string(&cookie)?;
        let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&json);
        let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(&encoded)?;
        let parsed: SessionCookie = serde_json::from_slice(&decoded)?;
        assert_eq!(parsed.id, cookie.id);
        assert_eq!(parsed.sig, cookie.sig);
        Ok(())
    }

    #[test]
    fn https_origin_detected() {
        assert!(is_https_origin("https://cadiotheka.com"));
        assert!(!is_https_origin("http://localhost:8080"));
        assert!(!is_https_origin("http://localhost:8787"));
    }

    #[test]
    fn session_cookie_name_matches_scheme() {
        assert_eq!(session_cookie_name(true), SESSION_COOKIE_NAME_PREFIX);
        assert_eq!(session_cookie_name(false), SESSION_COOKIE_NAME_PLAIN);
    }

    #[test]
    fn session_cookie_is_secure_and_cross_site_on_https() {
        let cookie = build_session_cookie("__Host-session", "abc", true);
        assert!(cookie.contains("Secure"));
        assert!(cookie.contains("SameSite=None"));
        assert!(cookie.contains("__Host-session"));
    }

    #[test]
    fn session_cookie_is_not_secure_on_http() {
        let cookie = build_session_cookie("session", "abc", false);
        assert!(!cookie.contains("Secure"));
        assert!(cookie.contains("SameSite=Lax"));
    }

    #[test]
    fn session_cookie_is_httponly_on_https() {
        let cookie = build_session_cookie("__Host-session", "abc", true);
        assert!(
            cookie.to_lowercase().contains("httponly"),
            "the session cookie must never be readable from JavaScript: {cookie}"
        );
    }
}
