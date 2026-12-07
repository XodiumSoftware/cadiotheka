//! Network access to the OAuth sign-in endpoints.
//!
//! Starting a provider sign-in is a two-step dance: the backend answers
//! `/login/{provider}` with the provider's authorize URL, and the browser is
//! then sent there. Building and awaiting the request lives here; the caller
//! decides how to schedule it, so this module holds no GPUI types.

use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Request, RequestInit, RequestMode, Response};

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
    /// The route segment the backend uses for this provider.
    const fn route(self) -> &'static str {
        match self {
            Self::GitHub => "github",
            Self::Google => "google",
        }
    }

    /// The storage value that records this provider as the pending method.
    const fn method(self) -> &'static str {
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
        "{}/login/{}?redirect_to={}",
        api_origin(),
        provider.route(),
        encode(&redirect_to),
    );

    let authorize = fetch_authorize_url(&url).await?;

    save_pending_method(provider.method());
    navigate(&authorize);
    Ok(())
}

/// Requests `url` and reads the `{ "url": ... }` body from it.
async fn fetch_authorize_url(url: &str) -> Result<String, String> {
    let options = RequestInit::new();
    options.set_method("GET");
    options.set_mode(RequestMode::Cors);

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
        assert_eq!(Provider::GitHub.route(), "github");
        assert_eq!(Provider::GitHub.method(), "github");
        assert_eq!(Provider::Google.route(), "google");
        assert_eq!(Provider::Google.method(), "google");
    }

    #[test]
    fn redirect_values_are_percent_encoded() {
        assert_eq!(
            encode("http://localhost:8081/"),
            "http%3A%2F%2Flocalhost%3A8081%2F"
        );
        assert_eq!(encode("/"), "%2F");
    }
}
