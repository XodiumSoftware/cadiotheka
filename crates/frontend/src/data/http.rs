//! Shared browser request helpers for the data modules.
//!
//! The modules own their URLs and payload shapes; this file owns the mechanics
//! of building a CORS request, awaiting it, and formatting failures.

use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{FormData, Request, RequestCredentials, RequestInit, RequestMode, Response};

/// Percent-encodes a path segment or query value, leaving unreserved characters
/// alone.
#[must_use]
pub(crate) fn encode(value: &str) -> String {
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
#[must_use]
pub(crate) fn describe(value: &JsValue) -> String {
    value
        .as_string()
        .or_else(|| {
            value
                .dyn_ref::<js_sys::Error>()
                .map(|error| String::from(error.message()))
        })
        .unwrap_or_else(|| format!("{value:?}"))
}

/// Awaits a built request and returns the response.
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

/// Sends a request and resolves once the response arrives.
///
/// `with_credentials` sends cookies for endpoints that act on the session.
pub(crate) async fn request(
    method: &str,
    url: &str,
    with_credentials: bool,
) -> Result<Response, String> {
    let options = RequestInit::new();
    options.set_method(method);
    options.set_mode(RequestMode::Cors);
    if with_credentials {
        options.set_credentials(RequestCredentials::Include);
    }

    let request = Request::new_with_str_and_init(url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
    send(request).await
}

/// Sends a request with a JSON body and resolves once the response arrives.
pub(crate) async fn request_json(
    method: &str,
    url: &str,
    body: &str,
    with_credentials: bool,
) -> Result<Response, String> {
    let options = RequestInit::new();
    options.set_method(method);
    options.set_mode(RequestMode::Cors);
    options.set_body(&JsValue::from_str(body));
    if with_credentials {
        options.set_credentials(RequestCredentials::Include);
    }

    let request = Request::new_with_str_and_init(url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
    request
        .headers()
        .set("Content-Type", "application/json")
        .map_err(|_| "could not set the request headers".to_owned())?;
    send(request).await
}

/// Sends a request with multipart form data.
pub(crate) async fn request_with_form(
    method: &str,
    url: &str,
    form: &FormData,
    with_credentials: bool,
) -> Result<Response, String> {
    let options = RequestInit::new();
    options.set_method(method);
    options.set_mode(RequestMode::Cors);
    options.set_body(form.as_ref());
    if with_credentials {
        options.set_credentials(RequestCredentials::Include);
    }

    let request = Request::new_with_str_and_init(url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
    send(request).await
}

/// Reads a response body, turning a non-success status into an error.
pub(crate) async fn body_of(response: Response) -> Result<String, String> {
    let status = response.status();
    let ok = response.ok();
    let text = response_text(response).await?;

    if ok {
        Ok(text)
    } else {
        Err(failed_response(status, &text))
    }
}

/// Reads a response body without checking its status.
pub(crate) async fn response_text(response: Response) -> Result<String, String> {
    let promise = response
        .text()
        .map_err(|_| "could not read the response body".to_owned())?;
    let body = JsFuture::from(promise)
        .await
        .map_err(|error| describe(&error))?;
    Ok(body.as_string().unwrap_or_default())
}

/// Formats a failed response, preferring the backend's user-facing message.
#[must_use]
pub(crate) fn failed_response(status: u16, text: &str) -> String {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| {
            value
                .get("error")
                .and_then(|error| error.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| format!("HTTP {status}: {text}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_percent_encoded() {
        assert_eq!(encode("a b/c"), "a%20b%2Fc");
        assert_eq!(encode("aZ09-_.~"), "aZ09-_.~");
        assert_eq!(encode("100% off & more"), "100%25%20off%20%26%20more");
    }

    #[test]
    fn failed_responses_use_the_backend_error_message() {
        assert_eq!(
            failed_response(
                422,
                r#"{"error":"IFC model must contain a single object, not a building or assembly"}"#
            ),
            "IFC model must contain a single object, not a building or assembly"
        );
    }

    #[test]
    fn failed_responses_without_json_keep_the_status() {
        assert_eq!(failed_response(500, "boom"), "HTTP 500: boom");
    }
}
