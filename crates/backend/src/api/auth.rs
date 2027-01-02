use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use worker::url::form_urlencoded;
use worker::{
    Fetch, Headers, Method, Request, RequestInit, Response, Result, RouteContext, wasm_bindgen,
};

use crate::api::accounts::{
    Account, OAuthProfile, create_oauth_account, fetch_account, fetch_account_by_provider,
    link_oauth_account,
};
use crate::api::session::{cookie_value, create_session, read_session, session_redirect};
use crate::utils::{
    RateLimitNamespace, bad_request, check_rate_limit, is_https_request, kv, public_origin,
    random_bytes, rust_err, safe_redirect_target,
};

const OAUTH_STATE_TTL_SECONDS: u64 = 10 * 60;

/// Cookie names carrying the browser-bound OAuth state token.
const OAUTH_STATE_COOKIE_NAME_PREFIX: &str = "__Host-oauth_state";
const OAUTH_STATE_COOKIE_NAME_PLAIN: &str = "oauth_state";

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Provider {
    #[default]
    #[serde(rename = "github")]
    GitHub,
    #[serde(rename = "google")]
    Google,
}

impl Provider {
    fn as_str(self) -> &'static str {
        match self {
            Self::GitHub => "github",
            Self::Google => "google",
        }
    }

    fn credentials(self) -> (&'static str, &'static str) {
        match self {
            Self::GitHub => ("GITHUB_CLIENT_ID", "GITHUB_CLIENT_SECRET"),
            Self::Google => ("GOOGLE_CLIENT_ID", "GOOGLE_CLIENT_SECRET"),
        }
    }

    fn callback_path(self) -> &'static str {
        match self {
            Self::GitHub => crate::routes::AUTH_GITHUB_CALLBACK,
            Self::Google => crate::routes::AUTH_GOOGLE_CALLBACK,
        }
    }

    fn auth_url(self) -> &'static str {
        match self {
            Self::GitHub => "https://github.com/login/oauth/authorize",
            Self::Google => "https://accounts.google.com/o/oauth2/v2/auth",
        }
    }

    fn token_url(self) -> &'static str {
        match self {
            Self::GitHub => "https://github.com/login/oauth/access_token",
            Self::Google => "https://oauth2.googleapis.com/token",
        }
    }

    fn scopes(self) -> &'static [&'static str] {
        match self {
            Self::GitHub => &["read:user", "user:email"],
            Self::Google => &["openid", "email", "profile"],
        }
    }
}

impl std::fmt::Display for Provider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl std::str::FromStr for Provider {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "github" => Ok(Self::GitHub),
            "google" => Ok(Self::Google),
            _ => Err("unknown provider"),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct OAuthState {
    provider: Provider,
    pkce_verifier: String,
    redirect_to: String,
    link_account_id: Option<String>,
    /// Random value echoed in the browser's state cookie.
    ///
    /// The callback only accepts a state whose token matches the cookie, which
    /// prevents an attacker from starting a login and handing its authorize URL
    /// to a victim (login CSRF). Defaulted so states created before this field
    /// existed fail closed rather than failing to deserialize.
    #[serde(default)]
    browser_token: String,
}

fn client_id(ctx: &RouteContext<()>, provider: Provider) -> Result<String> {
    let (id_key, _) = provider.credentials();
    Ok(ctx.env.secret(id_key)?.to_string())
}

fn client_secret(ctx: &RouteContext<()>, provider: Provider) -> Result<String> {
    let (_, secret_key) = provider.credentials();
    Ok(ctx.env.secret(secret_key)?.to_string())
}

fn callback_url(origin: &str, provider: Provider) -> String {
    format!("{origin}{}", provider.callback_path())
}

/// Returns the cookie name to use based on whether the request is HTTPS.
///
/// The `__Host-` prefix requires `Secure`, so plain HTTP development falls back
/// to the unprefixed name.
fn oauth_state_cookie_name(is_https: bool) -> &'static str {
    if is_https {
        OAUTH_STATE_COOKIE_NAME_PREFIX
    } else {
        OAUTH_STATE_COOKIE_NAME_PLAIN
    }
}

/// Builds the `Set-Cookie` value that binds an OAuth state to the browser.
///
/// HTTPS uses `SameSite=None` so the cookie survives the cross-site fetch that
/// starts OAuth from the embedded app; HTTP development uses `Lax`.
fn build_oauth_state_cookie(name: &str, value: &str, is_https: bool) -> String {
    let secure = if is_https { "; Secure" } else { "" };
    let same_site = if is_https { "None" } else { "Lax" };
    format!(
        "{name}={value}; Max-Age={OAUTH_STATE_TTL_SECONDS}; Path=/; HttpOnly{secure}; SameSite={same_site}"
    )
}

/// Builds the `Set-Cookie` value that expires the OAuth state cookie.
fn build_clear_oauth_state_cookie(name: &str, is_https: bool) -> String {
    let secure = if is_https { "; Secure" } else { "" };
    let same_site = if is_https { "None" } else { "Lax" };
    format!("{name}=; Max-Age=0; Path=/; HttpOnly{secure}; SameSite={same_site}")
}

/// Compares two byte slices in constant time.
fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0_u8, |acc, (left, right)| acc | (*left ^ *right))
            == 0
}

fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn generate_pkce() -> Result<(String, String)> {
    let verifier = URL_SAFE_NO_PAD.encode(random_bytes::<32>()?);
    let challenge = pkce_challenge(&verifier);
    Ok((challenge, verifier))
}

fn authorize_url(
    provider: Provider,
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    challenge: &str,
) -> Result<String> {
    let mut url = worker::Url::parse(provider.auth_url()).map_err(rust_err)?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", &provider.scopes().join(" "))
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256");
    Ok(url.to_string())
}

fn token_request_body(
    code: &str,
    redirect_uri: &str,
    verifier: &str,
    client_id: &str,
    client_secret: &str,
) -> String {
    form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", "authorization_code")
        .append_pair("code", code)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("code_verifier", verifier)
        .append_pair("client_id", client_id)
        .append_pair("client_secret", client_secret)
        .finish()
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

async fn login(req: Request, ctx: RouteContext<()>, provider: Provider) -> Result<Response> {
    if let Some(response) = check_rate_limit(&req, &ctx, RateLimitNamespace::OauthLogin).await? {
        return Ok(response);
    }
    let redirect_to = req
        .url()
        .ok()
        .and_then(|url| safe_redirect_target(is_https_request(&req), &url, "redirect_to"))
        .unwrap_or_else(|| "/".to_string());
    let link_account_id = read_session(&req, &ctx).await?.map(|a| a.id);
    let (url, cookie) = login_url(req, ctx, provider, &redirect_to, link_account_id).await?;
    let mut response = Response::from_json(&serde_json::json!({ "url": url }))?;
    response.headers_mut().set("Cache-Control", "no-store")?;
    response.headers_mut().append("Set-Cookie", &cookie)?;
    Ok(response)
}

pub(crate) async fn github_login(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    login(req, ctx, Provider::GitHub).await
}

pub(crate) async fn google_login(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    login(req, ctx, Provider::Google).await
}

async fn login_url(
    req: Request,
    ctx: RouteContext<()>,
    provider: Provider,
    redirect_to: &str,
    link_account_id: Option<String>,
) -> Result<(String, String)> {
    let client_id = client_id(&ctx, provider)?;
    let redirect_uri = callback_url(&public_origin(&req), provider);
    let (challenge, verifier) = generate_pkce()?;
    let state_token = URL_SAFE_NO_PAD.encode(random_bytes::<32>()?);
    let browser_token = URL_SAFE_NO_PAD.encode(random_bytes::<32>()?);

    let url = authorize_url(
        provider,
        &client_id,
        &redirect_uri,
        &state_token,
        &challenge,
    )?;

    let state = OAuthState {
        provider,
        pkce_verifier: verifier,
        redirect_to: redirect_to.to_string(),
        link_account_id,
        browser_token: browser_token.clone(),
    };

    kv(&ctx)?
        .put(
            &format!("oauth_state:{state_token}"),
            &serde_json::to_string(&state).map_err(rust_err)?,
        )?
        .expiration_ttl(OAUTH_STATE_TTL_SECONDS)
        .execute()
        .await?;

    let is_https = is_https_request(&req);
    let cookie =
        build_oauth_state_cookie(oauth_state_cookie_name(is_https), &browser_token, is_https);
    Ok((url, cookie))
}

pub(crate) async fn github_callback(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    callback(req, ctx, Provider::GitHub).await
}

pub(crate) async fn google_callback(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    callback(req, ctx, Provider::Google).await
}

/// Reads the `code` and `state` parameters from an OAuth callback URL.
///
/// Providers append only these two values; any other parameter is ignored.
/// Missing either value is a client error, so the caller answers with a 400.
fn parse_callback_query(url: &worker::Url) -> Option<(String, String)> {
    let mut code = None;
    let mut state = None;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "code" => code = Some(value.into_owned()),
            "state" => state = Some(value.into_owned()),
            _ => {}
        }
    }
    code.zip(state)
}

async fn callback(req: Request, ctx: RouteContext<()>, provider: Provider) -> Result<Response> {
    if let Some(response) = check_rate_limit(&req, &ctx, RateLimitNamespace::OauthCallback).await? {
        return Ok(response);
    }
    let is_https = is_https_request(&req);
    let url = req.url()?;

    let Some((code, state_token)) = parse_callback_query(&url) else {
        return bad_request("missing code or state");
    };

    let key = format!("oauth_state:{state_token}");

    let value = kv(&ctx)?
        .get(&key)
        .text()
        .await?
        .ok_or_else(|| rust_err("invalid oauth state"))?;

    let state: OAuthState = serde_json::from_str(&value).map_err(rust_err)?;

    if state.provider != provider {
        return bad_request("invalid provider");
    }

    if state.browser_token.is_empty() {
        kv(&ctx)?.delete(&key).await?;
        return bad_request("invalid oauth state");
    }

    let Some(cookie_header) = req.headers().get("Cookie")? else {
        return bad_request("missing oauth state cookie");
    };
    let Some(browser_token) = cookie_value(&cookie_header, oauth_state_cookie_name(is_https))
    else {
        return bad_request("missing oauth state cookie");
    };
    if !constant_time_eq(browser_token.as_bytes(), state.browser_token.as_bytes()) {
        return bad_request("invalid oauth state");
    }

    kv(&ctx)?.delete(&key).await?;

    let token = exchange_code(&ctx, provider, code, state.pkce_verifier, &req).await?;

    let account = if let Some(account_id) = state.link_account_id {
        let (provider_id, _profile) = fetch_provider_profile(&ctx, provider, &token).await?;
        link_oauth_account(&ctx, &account_id, provider, &provider_id).await?;
        fetch_account(&ctx, &account_id)
            .await?
            .ok_or_else(|| rust_err("account to link not found"))?
    } else {
        fetch_or_create_account(&ctx, provider, &token).await?
    };

    let mut cookies = create_session(&ctx, &account, &req).await?;
    cookies.push(build_clear_oauth_state_cookie(
        oauth_state_cookie_name(is_https),
        is_https,
    ));
    session_redirect(&state.redirect_to, &cookies)
}

async fn exchange_code(
    ctx: &RouteContext<()>,
    provider: Provider,
    code: String,
    verifier: String,
    req: &Request,
) -> Result<String> {
    let client_id = client_id(ctx, provider)?;
    let client_secret = client_secret(ctx, provider)?;
    let redirect_uri = callback_url(&public_origin(req), provider);
    let body = token_request_body(&code, &redirect_uri, &verifier, &client_id, &client_secret);

    let headers = Headers::new();
    headers.set("Accept", "application/json")?;
    headers.set("Content-Type", "application/x-www-form-urlencoded")?;

    let mut init = RequestInit::new();
    init.with_method(Method::Post)
        .with_headers(headers)
        .with_body(Some(wasm_bindgen::JsValue::from_str(&body)));

    let request = Request::new_with_init(provider.token_url(), &init)?;
    let mut response = Fetch::Request(request).send().await?;
    let status = response.status_code();
    let text = response.text().await?;

    if !(200..300).contains(&status) {
        return Err(rust_err(format!(
            "token exchange failed ({status}): {text}"
        )));
    }

    let token: TokenResponse = serde_json::from_str(&text)
        .map_err(|err| rust_err(format!("token exchange failed: {err}; body: {text}")))?;
    if let Some(error) = token.error {
        let detail = token
            .error_description
            .map(|description| format!("{error}: {description}"))
            .unwrap_or(error);
        return Err(rust_err(format!(
            "token exchange failed: {detail}; body: {text}"
        )));
    }
    token.access_token.ok_or_else(|| {
        rust_err(format!(
            "token exchange failed: missing access token; body: {text}"
        ))
    })
}

async fn fetch_or_create_account(
    ctx: &RouteContext<()>,
    provider: Provider,
    access_token: &str,
) -> Result<Account> {
    let (provider_id, profile) = fetch_provider_profile(ctx, provider, access_token).await?;

    if let Some(account) = fetch_account_by_provider(ctx, provider, &provider_id).await? {
        return Ok(account);
    }

    create_oauth_account(ctx, provider, &provider_id, profile).await
}

async fn fetch_provider_profile(
    ctx: &RouteContext<()>,
    provider: Provider,
    access_token: &str,
) -> Result<(String, OAuthProfile)> {
    match provider {
        Provider::GitHub => fetch_github_profile(ctx, access_token).await,
        Provider::Google => fetch_google_profile(ctx, access_token).await,
    }
}

async fn fetch_github_profile(
    _ctx: &RouteContext<()>,
    access_token: &str,
) -> Result<(String, OAuthProfile)> {
    let headers = Headers::new();
    headers.set("Authorization", &format!("Bearer {access_token}"))?;
    headers.set("Accept", "application/vnd.github+json")?;
    headers.set("User-Agent", "cadiotheka")?;

    let mut init = RequestInit::new();
    init.with_method(Method::Get).with_headers(headers.clone());

    let user_req = Request::new_with_init("https://api.github.com/user", &init)?;
    let user: GitHubUser = fetch_json(user_req).await?;

    let mut email_init = RequestInit::new();
    email_init.with_method(Method::Get).with_headers(headers);

    let email_req = Request::new_with_init("https://api.github.com/user/emails", &email_init)?;
    let emails: Vec<GitHubEmail> = fetch_json(email_req).await?;
    let email = emails
        .iter()
        .find(|e| e.primary && e.verified)
        .map(|e| e.email.clone())
        .or_else(|| user.email.clone())
        .unwrap_or_default();

    let provider_id = user.id.to_string();
    let profile = OAuthProfile {
        preferred_username: user.login.clone(),
        display_name: user.name.unwrap_or_else(|| user.login.clone()),
        email,
        avatar_url: user.avatar_url,
        bio: user.bio.unwrap_or_default(),
    };

    Ok((provider_id, profile))
}

async fn fetch_google_profile(
    _ctx: &RouteContext<()>,
    access_token: &str,
) -> Result<(String, OAuthProfile)> {
    let headers = Headers::new();
    headers.set("Authorization", &format!("Bearer {access_token}"))?;

    let mut init = RequestInit::new();
    init.with_method(Method::Get).with_headers(headers);

    let user_req = Request::new_with_init("https://www.googleapis.com/oauth2/v3/userinfo", &init)?;
    let user: GoogleUser = fetch_json(user_req).await?;

    let provider_id = user.sub;
    let email = user.email.clone().unwrap_or_default();
    let preferred_username = email.split('@').next().unwrap_or("user");

    let profile = OAuthProfile {
        preferred_username: preferred_username.to_string(),
        display_name: user.name.unwrap_or_else(|| preferred_username.to_string()),
        email,
        avatar_url: user.picture,
        bio: String::new(),
    };

    Ok((provider_id, profile))
}

async fn fetch_json<T: serde::de::DeserializeOwned>(req: Request) -> Result<T> {
    let mut response = Fetch::Request(req).send().await?;
    let text = response.text().await?;
    if response.status_code() != 200 {
        return Err(rust_err(format!("provider api request failed: {text}")));
    }
    serde_json::from_str(&text).map_err(rust_err)
}

#[derive(Debug, Deserialize)]
struct GitHubUser {
    id: u64,
    login: String,
    name: Option<String>,
    email: Option<String>,
    avatar_url: Option<String>,
    bio: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubEmail {
    email: String,
    primary: bool,
    verified: bool,
}

#[derive(Debug, Deserialize)]
struct GoogleUser {
    sub: String,
    name: Option<String>,
    email: Option<String>,
    picture: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_query_reads_code_and_state() -> Result<(), worker::url::ParseError> {
        let url = worker::Url::parse(
            "https://api.cadiotheka.com/auth/github/callback?code=abc%20123&state=xyz&extra=ignored",
        )?;
        assert_eq!(
            parse_callback_query(&url),
            Some(("abc 123".to_owned(), "xyz".to_owned()))
        );
        Ok(())
    }

    #[test]
    fn callback_query_requires_both_values() -> Result<(), worker::url::ParseError> {
        let url = worker::Url::parse("https://api.cadiotheka.com/auth/github/callback?code=abc")?;
        assert_eq!(parse_callback_query(&url), None);
        Ok(())
    }

    #[test]
    fn pkce_challenge_matches_rfc7636_vector() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn token_request_body_contains_the_exchange_parameters() {
        let body = token_request_body(
            "the-code",
            "https://api.example/cb",
            "the-verifier",
            "the-client",
            "the-secret",
        );
        let pairs: Vec<(String, String)> = form_urlencoded::parse(body.as_bytes())
            .into_owned()
            .collect();
        assert!(pairs.contains(&("grant_type".to_owned(), "authorization_code".to_owned())));
        assert!(pairs.contains(&("code".to_owned(), "the-code".to_owned())));
        assert!(pairs.contains(&("client_id".to_owned(), "the-client".to_owned())));
        assert!(pairs.contains(&("client_secret".to_owned(), "the-secret".to_owned())));
        assert!(pairs.contains(&(
            "redirect_uri".to_owned(),
            "https://api.example/cb".to_owned()
        )));
        assert!(pairs.contains(&("code_verifier".to_owned(), "the-verifier".to_owned())));
    }

    #[test]
    fn authorize_url_contains_the_expected_parameters() -> Result<(), String> {
        let url = authorize_url(
            Provider::GitHub,
            "client",
            "https://api.example/auth/github/callback",
            "state-token",
            "challenge",
        )
        .map_err(|err| err.to_string())?;
        let parsed = worker::Url::parse(&url).map_err(|err| err.to_string())?;
        let pairs: Vec<(String, String)> = parsed.query_pairs().into_owned().collect();

        assert_eq!(parsed.host_str(), Some("github.com"));
        assert!(pairs.contains(&("client_id".to_owned(), "client".to_owned())));
        assert!(pairs.contains(&(
            "redirect_uri".to_owned(),
            "https://api.example/auth/github/callback".to_owned()
        )));
        assert!(pairs.contains(&("response_type".to_owned(), "code".to_owned())));
        assert!(pairs.contains(&("scope".to_owned(), "read:user user:email".to_owned())));
        assert!(pairs.contains(&("state".to_owned(), "state-token".to_owned())));
        assert!(pairs.contains(&("code_challenge".to_owned(), "challenge".to_owned())));
        assert!(pairs.contains(&("code_challenge_method".to_owned(), "S256".to_owned())));
        Ok(())
    }

    #[test]
    fn callback_url_joins_the_origin_and_provider_path() {
        assert_eq!(
            callback_url("https://api.example", Provider::GitHub),
            format!("https://api.example{}", crate::routes::AUTH_GITHUB_CALLBACK)
        );
        assert_eq!(
            callback_url("https://api.example", Provider::Google),
            format!("https://api.example{}", crate::routes::AUTH_GOOGLE_CALLBACK)
        );
    }

    #[test]
    fn provider_callback_paths_match_the_routes() {
        assert_eq!(
            Provider::GitHub.callback_path(),
            crate::routes::AUTH_GITHUB_CALLBACK
        );
        assert_eq!(
            Provider::Google.callback_path(),
            crate::routes::AUTH_GOOGLE_CALLBACK
        );
    }

    #[test]
    fn token_response_decodes_the_access_token() -> Result<(), serde_json::Error> {
        let token: TokenResponse = serde_json::from_str(r#"{"access_token":"abc"}"#)?;
        assert_eq!(token.access_token.as_deref(), Some("abc"));
        Ok(())
    }

    #[test]
    fn token_response_decodes_provider_errors() -> Result<(), serde_json::Error> {
        let token: TokenResponse = serde_json::from_str(
            r#"{"error":"bad_verification_code","error_description":"The code is invalid"}"#,
        )?;
        assert_eq!(token.access_token, None);
        assert_eq!(token.error.as_deref(), Some("bad_verification_code"));
        assert_eq!(
            token.error_description.as_deref(),
            Some("The code is invalid")
        );
        Ok(())
    }

    #[test]
    fn constant_time_eq_matches_equal_bytes() {
        assert!(constant_time_eq(b"same-token", b"same-token"));
    }

    #[test]
    fn constant_time_eq_rejects_different_bytes() {
        assert!(!constant_time_eq(b"same-token", b"other-token"));
        assert!(!constant_time_eq(b"short", b"longer"));
    }

    #[test]
    fn oauth_state_cookie_is_secure_and_cross_site_on_https() {
        let cookie = build_oauth_state_cookie("__Host-oauth_state", "token", true);
        assert!(cookie.starts_with("__Host-oauth_state=token;"));
        assert!(cookie.contains("; Secure"));
        assert!(cookie.contains("SameSite=None"));
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("Path=/"));
        assert!(cookie.contains("Max-Age=600"));
    }

    #[test]
    fn oauth_state_cookie_is_lax_on_http() {
        let cookie = build_oauth_state_cookie("oauth_state", "token", false);
        assert!(cookie.starts_with("oauth_state=token;"));
        assert!(!cookie.contains("; Secure"));
        assert!(cookie.contains("SameSite=Lax"));
    }

    #[test]
    fn clear_oauth_state_cookie_expires_the_cookie() {
        let cookie = build_clear_oauth_state_cookie("__Host-oauth_state", true);
        assert!(cookie.starts_with("__Host-oauth_state=;"));
        assert!(cookie.contains("Max-Age=0"));
        assert!(cookie.contains("; Secure"));
    }

    #[test]
    fn oauth_state_roundtrips_with_browser_token() -> Result<(), serde_json::Error> {
        let state = OAuthState {
            provider: Provider::GitHub,
            pkce_verifier: "verifier".to_owned(),
            redirect_to: "/".to_owned(),
            link_account_id: None,
            browser_token: "browser-token".to_owned(),
        };
        let decoded: OAuthState = serde_json::from_str(&serde_json::to_string(&state)?)?;
        assert_eq!(decoded.browser_token, "browser-token");
        Ok(())
    }
}
