//! Network access to the tag endpoints.
//!
//! The catalog is public and fetched once per session. Creating a tag carries
//! the session cookie; the backend answers with the stored tag, reusing an
//! existing tag when the normalized id already exists.

use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Request, RequestCredentials, RequestInit, RequestMode, Response};

use shared::{routes::TAGS, tags::Tag, validation::ValidationErrorResponse};

/// Origin serving the API.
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

/// Loads the tag catalog, ordered by label.
///
/// # Errors
///
/// Returns a human-readable message when the request fails or the body cannot
/// be parsed.
pub(crate) async fn fetch_tags() -> Result<Vec<Tag>, String> {
    let url = format!("{}{TAGS}", api_origin());
    let response = request("GET", &url, false).await?;
    let text = body_of(response).await?;
    parse_tags(&text)
}

/// Creates a tag, or fetches the existing tag with the same normalized name.
///
/// # Errors
///
/// Returns the backend's validation message when the name is rejected, or a
/// human-readable message when the request fails or the body cannot be parsed.
pub(crate) async fn create_tag(label: &str) -> Result<Tag, String> {
    let url = format!("{}{TAGS}", api_origin());
    let body = serde_json::json!({ "label": label }).to_string();
    let response = request_with_body("POST", &url, &body, true).await?;
    decode_tag(response).await
}

/// Parses a catalog response.
fn parse_tags(text: &str) -> Result<Vec<Tag>, String> {
    serde_json::from_str(text).map_err(|error| format!("malformed response: {error}"))
}

/// Parses a single tag response.
fn parse_tag(text: &str) -> Result<Tag, String> {
    serde_json::from_str(text).map_err(|error| format!("malformed response: {error}"))
}

/// Extracts the first field error from a rejected request.
fn error_message(status: u16, text: &str) -> String {
    serde_json::from_str::<ValidationErrorResponse>(text)
        .ok()
        .and_then(|response| response.errors.into_values().next())
        .unwrap_or_else(|| format!("HTTP {status}: {text}"))
}

/// Reads a tag response, surfacing a validation message on rejection.
async fn decode_tag(response: Response) -> Result<Tag, String> {
    let status = response.status();
    let ok = response.ok();
    let text = read_body(response).await?;

    if ok {
        parse_tag(&text)
    } else {
        Err(error_message(status, &text))
    }
}

/// Sends a request with a JSON body and resolves once the response arrives.
async fn request_with_body(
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

/// Sends a request and resolves once the response arrives.
async fn request(method: &str, url: &str, with_credentials: bool) -> Result<Response, String> {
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

/// Reads a response body, turning a non-success status into an error.
async fn body_of(response: Response) -> Result<String, String> {
    let status = response.status();
    let ok = response.ok();
    let text = read_body(response).await?;

    if ok {
        Ok(text)
    } else {
        Err(format!("HTTP {status}: {text}"))
    }
}

/// Reads a response body without checking its status.
async fn read_body(response: Response) -> Result<String, String> {
    let promise = response
        .text()
        .map_err(|_| "could not read the response body".to_owned())?;
    let body = JsFuture::from(promise)
        .await
        .map_err(|error| describe(&error))?;
    Ok(body.as_string().unwrap_or_default())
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
    fn decodes_the_tag_catalog() -> Result<(), String> {
        let tags = parse_tags(r#"[{"id":"3d_printing","label":"3D Printing","color":1920728}]"#)?;
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].id, "3d_printing");
        assert_eq!(tags[0].label, "3D Printing");
        assert_eq!(tags[0].color, 1_920_728);
        Ok(())
    }

    #[test]
    fn validation_errors_keep_the_backend_message() {
        let message = error_message(400, r#"{"errors":{"label":"Tag names are invalid"}}"#);
        assert_eq!(message, "Tag names are invalid");
    }

    #[test]
    fn non_json_errors_fall_back_to_the_status() {
        assert!(error_message(500, "boom").starts_with("HTTP 500: boom"));
    }
}
