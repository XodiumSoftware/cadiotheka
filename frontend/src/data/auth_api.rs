//! Network access to the sign-in endpoints.
//!
//! Two flows live here. Starting an OAuth provider sign-in is a two-step dance:
//! the backend answers `/login/{provider}` with the provider's authorize URL,
//! and the browser is then sent there. Passkey sign-in fetches a challenge,
//! runs the `WebAuthn` assertion, and posts it back. Building and awaiting the
//! requests lives here; the caller decides how to schedule them, so this module
//! holds no GPUI types.

use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Request, RequestCredentials, RequestInit, RequestMode, Response};

use shared::routes::{
    AUTH_LINKED_PROVIDER, AUTH_LINKED_PROVIDERS, AUTH_LOGOUT, AUTH_ME, AUTH_PASSKEY_LOGIN_BEGIN,
    AUTH_PASSKEY_LOGIN_FINISH, AUTH_SESSION, LOGIN_GITHUB, LOGIN_GOOGLE,
};

/// Origin serving the auth API.
///
/// Debug builds go through Trunk's proxy, so the origin stays empty and the
/// request is relative; release builds talk to the API directly.
const fn api_origin() -> &'static str {
    if cfg!(debug_assertions) {
        ""
    } else {
        "https://api.cadiotheka.com"
    }
}

/// Storage key for the one-shot marker recording the method being attempted.
///
/// Set just before the browser leaves for the provider, so the callback can
/// promote it to the last-used method once a session is established.
const PENDING_LOGIN_METHOD: &str = "cadiotheka.pending_login_method";

/// An OAuth provider a visitor can sign in with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Provider {
    /// GitHub.
    GitHub,
    /// Google.
    Google,
}

impl Provider {
    /// The backend's login route for this provider.
    const fn login_route(self) -> &'static str {
        match self {
            Self::GitHub => LOGIN_GITHUB,
            Self::Google => LOGIN_GOOGLE,
        }
    }

    /// The backend's wire id for this provider, also stored as the pending
    /// sign-in method.
    pub(crate) const fn wire(self) -> &'static str {
        match self {
            Self::GitHub => "github",
            Self::Google => "google",
        }
    }
}

/// Fetches the provider's authorize URL and sends the browser to it.
///
/// # Errors
///
/// Returns a human-readable message when the request fails, the backend
/// rejects it, the body cannot be parsed, or the navigation is refused.
pub(crate) async fn start_oauth(provider: Provider) -> Result<(), String> {
    let redirect_to = current_origin();
    let url = format!(
        "{}{}?redirect_to={}",
        api_origin(),
        provider.login_route(),
        encode(&redirect_to),
    );

    let authorize = fetch_authorize_url(&url).await?;

    save_pending_method(provider.wire());
    navigate(&authorize);
    Ok(())
}

/// Requests `url` and reads the `{ "url": ... }` body from it.
async fn fetch_authorize_url(url: &str) -> Result<String, String> {
    let options = RequestInit::new();
    options.set_method("GET");
    options.set_mode(RequestMode::Cors);
    options.set_credentials(RequestCredentials::Include);

    let request = Request::new_with_str_and_init(url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;

    let promise = web_sys::window()
        .ok_or_else(|| "no window available".to_owned())?
        .fetch_with_request(&request);

    let response: Response = JsFuture::from(promise)
        .await
        .map_err(|error| describe(&error))?
        .dyn_into()
        .map_err(|_| "the response was not a Response".to_owned())?;

    if !response.ok() {
        return Err(format!("the server returned status {}", response.status()));
    }

    let body = JsFuture::from(
        response
            .text()
            .map_err(|_| "could not read the response body".to_owned())?,
    )
    .await
    .map_err(|error| describe(&error))?;
    let text = body.as_string().unwrap_or_default();

    authorize_url_from_str(&text).ok_or_else(|| "the response had no authorize url".to_owned())
}

/// Pulls the `url` field out of the backend's JSON answer.
fn authorize_url_from_str(body: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct AuthorizeUrl {
        url: String,
    }

    serde_json::from_str::<AuthorizeUrl>(body)
        .ok()
        .map(|parsed| parsed.url)
}

/// The current page's absolute origin, used as the OAuth return target.
fn current_origin() -> String {
    let Some(window) = web_sys::window() else {
        return "/".to_owned();
    };
    window
        .location()
        .origin()
        .map_or_else(|_| "/".to_owned(), |origin| format!("{origin}/"))
}

/// Records the method being attempted, so the callback can promote it later.
///
/// A failed write is a convenience lost, not a reason to block sign-in, so it
/// is ignored rather than surfaced.
fn save_pending_method(method: &str) {
    if let Some(storage) =
        web_sys::window().and_then(|window| window.session_storage().ok().flatten())
    {
        let _ = storage.set_item(PENDING_LOGIN_METHOD, method);
    }
}

/// Sends the top-level browsing context to `url`.
fn navigate(url: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.location().set_href(url);
    }
}

/// Percent-encodes a query value, leaving unreserved characters alone.
fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            _ => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                out.push('%');
                out.push(char::from(HEX[usize::from(byte >> 4)]));
                out.push(char::from(HEX[usize::from(byte & 0x0F)]));
            }
        }
    }
    out
}

/// Renders a JS error value as text, falling back to its debug form.
fn describe(value: &JsValue) -> String {
    value
        .as_string()
        .or_else(|| {
            value
                .dyn_ref::<js_sys::Error>()
                .map(|error| String::from(error.message()))
        })
        .unwrap_or_else(|| format!("{value:?}"))
}

/// Base64url (no-pad) engine, the encoding the `WebAuthn` API expects.
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// Decodes a base64url string into a `Uint8Array` for the `WebAuthn` API.
fn b64_to_array(encoded: &str) -> Result<js_sys::Uint8Array, String> {
    use base64::Engine as _;
    let bytes = B64
        .decode(encoded)
        .map_err(|error| format!("invalid base64url: {error}"))?;
    let len = u32::try_from(bytes.len()).map_err(|_| "input too large".to_owned())?;
    let array = js_sys::Uint8Array::new_with_length(len);
    array.copy_from(&bytes);
    Ok(array)
}

/// Encodes an `ArrayBuffer`/`Uint8Array` into base64url for the backend.
fn array_to_b64(value: &JsValue) -> Result<String, String> {
    use base64::Engine as _;
    let uint8 = if let Ok(buffer) = value.clone().dyn_into::<js_sys::ArrayBuffer>() {
        js_sys::Uint8Array::new(&buffer)
    } else if let Ok(view) = value.clone().dyn_into::<js_sys::Uint8Array>() {
        view
    } else {
        return Err("expected ArrayBuffer or Uint8Array".to_owned());
    };
    let mut bytes = vec![0u8; uint8.length() as usize];
    uint8.copy_to(&mut bytes);
    Ok(B64.encode(bytes))
}

/// Sets a JS property on `target`, folding the error into a string.
fn set(target: &js_sys::Object, key: &str, value: &JsValue) -> Result<(), String> {
    js_sys::Reflect::set(target, &JsValue::from_str(key), value)
        .map(|_| ())
        .map_err(|error| format!("{error:?}"))
}

/// The browser's credentials container, when `WebAuthn` is available.
fn credentials_container() -> Option<web_sys::CredentialsContainer> {
    let window = web_sys::window()?;
    let navigator: web_sys::Navigator = window.navigator();
    Some(navigator.credentials())
}

/// Options the backend sends to begin a usernameless passkey login.
#[derive(serde::Deserialize)]
struct LoginBeginResponse {
    /// Opaque state echoed back on finish.
    state: String,
    /// The public-key request options.
    options: LoginOptions,
}

/// The `publicKey` request options for a login assertion.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoginOptions {
    /// Base64url challenge.
    challenge: String,
    /// Relying-party id.
    rp_id: String,
    /// Milliseconds before the prompt times out.
    timeout: u32,
    /// User-verification requirement, such as `preferred`.
    user_verification: String,
    /// Credentials the authenticator may use; empty for usernameless.
    allow_credentials: Vec<CredentialDescriptor>,
}

/// One credential descriptor for `allowCredentials`.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct CredentialDescriptor {
    /// Credential type, usually `public-key`.
    #[serde(rename = "type")]
    kind: String,
    /// Base64url credential id.
    id: String,
    /// Authenticator transports, when advertised.
    #[serde(default)]
    transports: Vec<String>,
}

/// Signs in with a passkey, reloading the page on success to pick up the new
/// session cookie.
///
/// Fetches the challenge, runs `navigator.credentials.get`, then posts the
/// assertion back. The backend's `allowCredentials` is empty, so the
/// authenticator offers every passkey for the site and the account is resolved
/// from whichever the user picks.
///
/// # Errors
///
/// Returns a user-friendly message when the browser lacks `WebAuthn`, the
/// ceremony is cancelled, or the backend rejects the assertion.
pub(crate) async fn login_with_passkey() -> Result<(), String> {
    let container = credentials_container()
        .ok_or_else(|| "WebAuthn is not available in this context".to_owned())?;

    let begin = post_login_begin().await?;
    let options = build_get_options(&begin.options)?;
    let credential = invoke_get(&container, &options).await?;
    let body = assertion_body(&begin.state, &credential)?;

    let finish_url = format!("{}{AUTH_PASSKEY_LOGIN_FINISH}", api_origin());
    post_login_finish(&finish_url, &body).await?;

    if let Some(window) = web_sys::window() {
        crate::route::replace(&crate::route::Route::Home);
        let _ = window.location().reload();
    }
    Ok(())
}

/// POSTs to begin a passkey login and decodes the options.
async fn post_login_begin() -> Result<LoginBeginResponse, String> {
    let url = format!("{}{AUTH_PASSKEY_LOGIN_BEGIN}", api_origin());
    let options = RequestInit::new();
    options.set_method("POST");
    options.set_mode(RequestMode::Cors);
    options.set_credentials(RequestCredentials::Include);

    let request = Request::new_with_str_and_init(&url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
    let response = send(request).await?;

    if !response.ok() {
        return Err("couldn't start passkey sign-in".to_owned());
    }
    let text = response_text(response).await?;
    serde_json::from_str(&text).map_err(|error| format!("invalid login options: {error}"))
}

/// Builds the `publicKey` options object for `credentials.get`.
fn build_get_options(options: &LoginOptions) -> Result<js_sys::Object, String> {
    let public_key = js_sys::Object::new();
    set(
        &public_key,
        "challenge",
        &b64_to_array(&options.challenge)?.into(),
    )?;
    set(&public_key, "rpId", &JsValue::from_str(&options.rp_id))?;
    set(
        &public_key,
        "timeout",
        &JsValue::from_f64(f64::from(options.timeout)),
    )?;
    set(
        &public_key,
        "userVerification",
        &JsValue::from_str(&options.user_verification),
    )?;
    set(
        &public_key,
        "allowCredentials",
        &build_descriptors(&options.allow_credentials)?.into(),
    )?;

    let wrapper = js_sys::Object::new();
    set(&wrapper, "publicKey", &public_key.into())?;
    Ok(wrapper)
}

/// Builds the array of `PublicKeyCredentialDescriptor`s.
fn build_descriptors(descriptors: &[CredentialDescriptor]) -> Result<js_sys::Array, String> {
    let array = js_sys::Array::new();
    for descriptor in descriptors {
        let entry = js_sys::Object::new();
        set(&entry, "type", &JsValue::from_str(&descriptor.kind))?;
        set(&entry, "id", &b64_to_array(&descriptor.id)?.into())?;
        if !descriptor.transports.is_empty() {
            let transports: js_sys::Array = descriptor
                .transports
                .iter()
                .map(|transport| JsValue::from_str(transport))
                .collect();
            set(&entry, "transports", &transports.into())?;
        }
        array.push(&entry);
    }
    Ok(array)
}

/// Awaits `navigator.credentials.get`, mapping a cancel into a clean message.
async fn invoke_get(
    container: &web_sys::CredentialsContainer,
    options: &js_sys::Object,
) -> Result<web_sys::PublicKeyCredential, String> {
    let promise = container
        .get_with_options(&options.clone().unchecked_into())
        .map_err(|error| format!("failed to invoke credential assertion: {error:?}"))?;
    let credential = JsFuture::from(promise)
        .await
        .map_err(|error| match error.as_string() {
            Some(message) if message.contains("NotAllowedError") => "Sign-in cancelled".to_owned(),
            _ => format!("passkey sign-in failed: {error:?}"),
        })?;
    credential
        .dyn_into()
        .map_err(|_| "unexpected credential type".to_owned())
}

/// Serializes the assertion the backend verifies.
fn assertion_body(
    state: &str,
    credential: &web_sys::PublicKeyCredential,
) -> Result<String, String> {
    let raw_id = array_to_b64(&credential.raw_id())?;
    let response = js_sys::Reflect::get(credential, &JsValue::from_str("response"))
        .map_err(|error| format!("failed to read credential response: {error:?}"))?;

    let authenticator_data = field_b64(&response, "authenticatorData")?;
    let client_data = field_b64(&response, "clientDataJSON")?;
    let signature = field_b64(&response, "signature")?;
    let user_handle = js_sys::Reflect::get(&response, &JsValue::from_str("userHandle"))
        .ok()
        .filter(|value| !value.is_null() && !value.is_undefined())
        .map(|value| array_to_b64(&value))
        .transpose()?;

    let mut body = serde_json::json!({
        "state": state,
        "id": credential.id(),
        "rawId": raw_id,
        "type": "public-key",
        "response": {
            "authenticatorData": authenticator_data,
            "clientDataJSON": client_data,
            "signature": signature,
        },
    });
    if let Some(handle) = user_handle {
        body["response"]["userHandle"] = serde_json::json!(handle);
    }
    Ok(body.to_string())
}

/// Reads one `ArrayBuffer` field of an assertion response as base64url.
fn field_b64(response: &JsValue, field: &str) -> Result<String, String> {
    let value = js_sys::Reflect::get(response, &JsValue::from_str(field))
        .map_err(|error| format!("failed to read {field}: {error:?}"))?;
    array_to_b64(&value)
}

/// POSTs the assertion to finish the login.
async fn post_login_finish(url: &str, body: &str) -> Result<(), String> {
    let options = RequestInit::new();
    options.set_method("POST");
    options.set_mode(RequestMode::Cors);
    options.set_credentials(RequestCredentials::Include);
    options.set_body(&JsValue::from_str(body));

    let request = Request::new_with_str_and_init(url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
    let response = send(request).await?;

    if !response.ok() {
        return Err(format!("sign-in rejected: {}", response.status()));
    }
    Ok(())
}

/// The `{"authenticated": ...}` shape `/auth/session` answers with.
#[derive(serde::Deserialize)]
struct SessionResponse {
    /// Whether the request carried a valid session.
    authenticated: bool,
}

/// Reports whether the browser carries a valid session.
///
/// The session cookie is `HttpOnly`, so the page cannot check it directly.
/// `/auth/me` answers `401` to anonymous visitors, so this cheap probe runs
/// first and skips that request when there is nothing to load.
///
/// # Errors
///
/// Returns a human-readable message when the request fails or the body cannot
/// be parsed.
pub(crate) async fn has_session() -> Result<bool, String> {
    let url = format!("{}{AUTH_SESSION}", api_origin());
    let options = RequestInit::new();
    options.set_method("GET");
    options.set_mode(RequestMode::Cors);
    options.set_credentials(RequestCredentials::Include);

    let request = Request::new_with_str_and_init(&url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
    let response = send(request).await?;

    if !response.ok() {
        return Err(format!("the server returned status {}", response.status()));
    }

    let text = response_text(response).await?;
    serde_json::from_str::<SessionResponse>(&text)
        .map(|parsed| parsed.authenticated)
        .map_err(|error| format!("malformed response: {error}"))
}

/// The `{"account": ...}` shape the `/auth/me` endpoint answers with.
#[derive(serde::Deserialize)]
struct MeResponse {
    /// The authenticated account.
    account: crate::data::account::Account,
}

/// Loads the signed-in account, if the browser carries a valid session.
///
/// The backend answers `401` for an anonymous visitor, which maps to `Ok(None)`
/// so callers can treat "no session" and "signed out" the same way. The cookies
/// are sent along, since the session lives in an `HttpOnly` cookie the script
/// cannot read.
///
/// # Errors
///
/// Returns a human-readable message when the request fails for a reason other
/// than an absent session, or the body cannot be parsed.
pub(crate) async fn fetch_current_user() -> Result<Option<crate::data::account::Account>, String> {
    let url = format!("{}{AUTH_ME}", api_origin());
    let options = RequestInit::new();
    options.set_method("GET");
    options.set_mode(RequestMode::Cors);
    options.set_credentials(RequestCredentials::Include);

    let request = Request::new_with_str_and_init(&url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
    let response = send(request).await?;

    if response.status() == 401 {
        return Ok(None);
    }
    if !response.ok() {
        return Err(format!("the server returned status {}", response.status()));
    }

    let text = response_text(response).await?;

    serde_json::from_str::<MeResponse>(&text)
        .map(|parsed| Some(parsed.account))
        .map_err(|error| format!("malformed response: {error}"))
}

/// Saves the signed-in account's bio.
///
/// The backend validates the length against
/// [`MAX_BIO_LENGTH`](shared::validation::MAX_BIO_LENGTH) and answers with an
/// empty body.
///
/// # Errors
///
/// Returns a human-readable message when the request cannot be built, fails,
/// or the server rejects the update.
pub(crate) async fn update_bio(bio: &str) -> Result<(), String> {
    let url = format!("{}{AUTH_ME}", api_origin());
    let options = RequestInit::new();
    options.set_method("PUT");
    options.set_mode(RequestMode::Cors);
    options.set_credentials(RequestCredentials::Include);
    options.set_body(&JsValue::from_str(
        &serde_json::json!({ "bio": bio }).to_string(),
    ));

    let request = Request::new_with_str_and_init(&url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
    request
        .headers()
        .set("Content-Type", "application/json")
        .map_err(|_| "could not set the request headers".to_owned())?;
    let response = send(request).await?;

    if response.ok() {
        Ok(())
    } else {
        Err(format!("the server returned status {}", response.status()))
    }
}

/// Saves the signed-in account's viewer preferences blob.
///
/// The backend validates the blob against its 4096-character limit and answers
/// with an empty body.
///
/// # Errors
///
/// Returns a human-readable message when the request cannot be built, fails,
/// or the server rejects the update.
pub(crate) async fn update_viewer_preferences(preferences: &str) -> Result<(), String> {
    let url = format!("{}{AUTH_ME}", api_origin());
    let options = RequestInit::new();
    options.set_method("PUT");
    options.set_mode(RequestMode::Cors);
    options.set_credentials(RequestCredentials::Include);
    options.set_body(&JsValue::from_str(
        &serde_json::json!({ "viewer_preferences": preferences }).to_string(),
    ));

    let request = Request::new_with_str_and_init(&url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
    request
        .headers()
        .set("Content-Type", "application/json")
        .map_err(|_| "could not set the request headers".to_owned())?;
    let response = send(request).await?;

    if response.ok() {
        Ok(())
    } else {
        Err(format!("the server returned status {}", response.status()))
    }
}

/// The `{"providers": [...]}` shape `/auth/linked-providers` answers with.
#[derive(serde::Deserialize)]
struct LinkedProvidersResponse {
    /// Wire ids of the linked providers.
    providers: Vec<String>,
}

/// Loads the OAuth providers linked to the signed-in account.
///
/// # Errors
///
/// Returns a human-readable message when the request fails or the body cannot
/// be parsed.
pub(crate) async fn fetch_linked_providers() -> Result<Vec<String>, String> {
    let url = format!("{}{AUTH_LINKED_PROVIDERS}", api_origin());
    let options = RequestInit::new();
    options.set_method("GET");
    options.set_mode(RequestMode::Cors);
    options.set_credentials(RequestCredentials::Include);

    let request = Request::new_with_str_and_init(&url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
    let response = send(request).await?;

    if !response.ok() {
        return Err(format!("the server returned status {}", response.status()));
    }

    let text = response_text(response).await?;
    serde_json::from_str::<LinkedProvidersResponse>(&text)
        .map(|parsed| parsed.providers)
        .map_err(|error| format!("malformed response: {error}"))
}

/// Unlinks `provider` from the signed-in account.
///
/// # Errors
///
/// Returns a human-readable message when the request fails or the server
/// rejects the update.
pub(crate) async fn unlink_provider(provider: Provider) -> Result<(), String> {
    let url = format!(
        "{}{}",
        api_origin(),
        AUTH_LINKED_PROVIDER.replace(":provider", provider.wire())
    );
    let options = RequestInit::new();
    options.set_method("DELETE");
    options.set_mode(RequestMode::Cors);
    options.set_credentials(RequestCredentials::Include);

    let request = Request::new_with_str_and_init(&url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
    let response = send(request).await?;

    if response.ok() {
        Ok(())
    } else {
        Err(format!("the server returned status {}", response.status()))
    }
}

/// Clears the session on the backend and sends the browser back to `redirect_to`.
///
/// The request is a form POST rather than a navigation: logout mutates the
/// session, so it must not be triggerable by an image or a link. The backend
/// answers with a redirect that clears the session cookie, and the browser
/// follows it as a normal navigation.
pub(crate) fn logout(redirect_to: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let Ok(element) = document.create_element("form") else {
        return;
    };
    let Ok(form) = element.dyn_into::<web_sys::HtmlFormElement>() else {
        return;
    };

    form.set_method("post");
    form.set_action(&logout_url(redirect_to));
    let _ = form.set_attribute("style", "display: none");
    if let Some(body) = document.body() {
        let _ = body.append_child(&form);
    }
    form.submit().unwrap_or_else(|error| {
        web_sys::console::error_1(&format!("logout form submission failed: {error:?}").into());
    });
}

/// Builds the logout form's action URL.
fn logout_url(redirect_to: &str) -> String {
    format!(
        "{}{}?redirect_to={}",
        api_origin(),
        AUTH_LOGOUT,
        encode(redirect_to),
    )
}

/// Sends a request and awaits its response.
async fn send(request: Request) -> Result<Response, String> {
    let promise = web_sys::window()
        .ok_or_else(|| "no window available".to_owned())?
        .fetch_with_request(&request);
    JsFuture::from(promise)
        .await
        .map_err(|error| describe(&error))?
        .dyn_into()
        .map_err(|_| "the response was not a Response".to_owned())
}

/// Reads a response body as text.
async fn response_text(response: Response) -> Result<String, String> {
    let promise = response
        .text()
        .map_err(|_| "could not read the response body".to_owned())?;
    let body = JsFuture::from(promise)
        .await
        .map_err(|error| describe(&error))?;
    Ok(body.as_string().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_authorize_url() {
        let body = r#"{"url":"https://github.com/login/oauth/authorize?x=1"}"#;
        assert_eq!(
            authorize_url_from_str(body).as_deref(),
            Some("https://github.com/login/oauth/authorize?x=1")
        );
    }

    #[test]
    fn missing_url_is_none() {
        assert_eq!(authorize_url_from_str(r#"{"other":"x"}"#), None);
        assert_eq!(authorize_url_from_str("not json"), None);
    }

    #[test]
    fn provider_routes_and_methods() {
        assert_eq!(Provider::GitHub.login_route(), LOGIN_GITHUB);
        assert_eq!(Provider::GitHub.wire(), "github");
        assert_eq!(Provider::Google.login_route(), LOGIN_GOOGLE);
        assert_eq!(Provider::Google.wire(), "google");
    }

    #[test]
    fn redirect_values_are_percent_encoded() {
        assert_eq!(
            encode("http://localhost:8081/"),
            "http%3A%2F%2Flocalhost%3A8081%2F"
        );
        assert_eq!(encode("/"), "%2F");
    }

    #[test]
    fn logout_url_targets_the_logout_route() {
        assert_eq!(
            logout_url("https://cadiotheka.com/"),
            format!(
                "{}{}?redirect_to=https%3A%2F%2Fcadiotheka.com%2F",
                api_origin(),
                AUTH_LOGOUT
            )
        );
    }

    #[test]
    fn logout_url_encodes_every_redirect_component() {
        assert_eq!(
            logout_url("/projects?q=100% off"),
            format!(
                "{}{}?redirect_to=%2Fprojects%3Fq%3D100%25%20off",
                api_origin(),
                AUTH_LOGOUT
            )
        );
    }
}
