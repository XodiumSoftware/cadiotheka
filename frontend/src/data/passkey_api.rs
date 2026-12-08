//! Network access to the passkey endpoints.
//!
//! Both calls act on the signed-in account, so the session cookie is sent and
//! the backend answers `401` for a visitor without one. Requests are built and
//! awaited here; scheduling belongs to the caller.

use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Request, RequestCredentials, RequestInit, RequestMode, Response};

use shared::routes::{AUTH_PASSKEY_REGISTER_BEGIN, AUTH_PASSKEY_REGISTER_FINISH, AUTH_PASSKEYS};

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

/// One registered passkey, as listed for its owner.
///
/// The backend serializes this shape with `rename_all = "camelCase"`, so the
/// wire field names carry no underscores.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PasskeyInfo {
    /// Identifier used to delete the passkey.
    pub(crate) id: String,
    /// User-assigned name of the credential.
    pub(crate) name: String,
    /// RFC 3339 timestamp of registration.
    pub(crate) created_at: String,
    /// RFC 3339 timestamp of the last assertion, when ever used.
    pub(crate) last_used_at: Option<String>,
}

/// The list reply, shaped `{ "passkeys": [...] }`.
#[derive(Debug, serde::Deserialize)]
struct PasskeyList {
    passkeys: Vec<PasskeyInfo>,
}

/// Lists the signed-in account's passkeys.
///
/// # Errors
///
/// Returns a human-readable message when the visitor is not signed in, the
/// request fails, or the body cannot be parsed.
pub(crate) async fn fetch_passkeys() -> Result<Vec<PasskeyInfo>, String> {
    let url = format!("{}{AUTH_PASSKEYS}", api_origin());
    let response = request("GET", &url).await?;
    let text = body_of(response).await?;
    let parsed: PasskeyList =
        serde_json::from_str(&text).map_err(|error| format!("malformed response: {error}"))?;
    Ok(parsed.passkeys)
}

/// Deletes one of the signed-in account's passkeys.
///
/// # Errors
///
/// Returns a human-readable message when the visitor is not signed in, the
/// passkey is not theirs, or the request fails.
pub(crate) async fn delete_passkey(id: &str) -> Result<(), String> {
    let url = format!("{}{AUTH_PASSKEYS}/{}", api_origin(), encode(id));
    let response = request("DELETE", &url).await?;
    body_of(response).await.map(|_| ())
}

/// Registers a new passkey for the signed-in account.
///
/// Runs the WebAuthn creation ceremony: the backend sends the `publicKey`
/// options, the browser prompts for a platform authenticator, and the resulting
/// attestation is posted back for verification.
///
/// # Errors
///
/// Returns a human-readable message when WebAuthn is unavailable, the user
/// cancels, the backend rejects the attestation, or any request fails.
pub(crate) async fn register_passkey(name: &str) -> Result<(), String> {
    let window = web_sys::window().ok_or_else(|| "no window available".to_owned())?;
    let container = window.navigator().credentials();

    let begin_url = format!("{}{AUTH_PASSKEY_REGISTER_BEGIN}", api_origin());
    let begin = request_with_body("POST", &begin_url, "{}").await?;
    let options_text = body_of(begin).await?;
    let options: JsValue = js_sys::JSON::parse(&options_text)
        .map_err(|error| format!("invalid creation options: {error:?}"))?;

    let public_key =
        js_sys::Reflect::get(&options, &JsValue::from_str("publicKey")).unwrap_or(options);
    let creation = js_sys::Object::new();
    set(&creation, "publicKey", &public_key)?;

    let promise = container
        .create_with_options(&creation.unchecked_into())
        .map_err(|error| format!("failed to start passkey registration: {error:?}"))?;
    let credential = JsFuture::from(promise)
        .await
        .map_err(|error| match error.as_string() {
            Some(message) if message.contains("NotAllowedError") => {
                "Passkey registration cancelled".to_owned()
            }
            _ => format!("passkey registration failed: {error:?}"),
        })?;

    let body = attestation_body(&credential, name)?;
    let finish_url = format!("{}{AUTH_PASSKEY_REGISTER_FINISH}", api_origin());
    let finish = request_with_body("POST", &finish_url, &body).await?;
    body_of(finish).await.map(|_| ())
}

/// Serializes the attestation the backend verifies.
fn attestation_body(credential: &JsValue, name: &str) -> Result<String, String> {
    let id = js_sys::Reflect::get(credential, &JsValue::from_str("id"))
        .ok()
        .and_then(|value| value.as_string())
        .ok_or_else(|| "the credential carried no id".to_owned())?;
    let raw_id = js_sys::Reflect::get(credential, &JsValue::from_str("rawId"))
        .map_err(|error| format!("failed to read rawId: {error:?}"))?;
    let response = js_sys::Reflect::get(credential, &JsValue::from_str("response"))
        .map_err(|error| format!("failed to read the credential response: {error:?}"))?;

    let attestation_object = field_b64(&response, "attestationObject")?;
    let client_data = field_b64(&response, "clientDataJSON")?;

    Ok(serde_json::json!({
        "id": id,
        "rawId": array_to_b64(&raw_id)?,
        "type": "public-key",
        "name": name,
        "response": {
            "attestationObject": attestation_object,
            "clientDataJSON": client_data,
        },
    })
    .to_string())
}

/// Reads one `ArrayBuffer` field of a credential response as base64url.
fn field_b64(response: &JsValue, field: &str) -> Result<String, String> {
    let value = js_sys::Reflect::get(response, &JsValue::from_str(field))
        .map_err(|error| format!("failed to read {field}: {error:?}"))?;
    array_to_b64(&value)
}

/// Sets a property on a plain JS object.
fn set(target: &js_sys::Object, key: &str, value: &JsValue) -> Result<(), String> {
    js_sys::Reflect::set(target, &JsValue::from_str(key), value)
        .map(|_| ())
        .map_err(|error| format!("{error:?}"))
}

/// Encodes an `ArrayBuffer` or typed array as base64url without padding.
fn array_to_b64(value: &JsValue) -> Result<String, String> {
    use base64::Engine as _;
    let bytes = if let Ok(buffer) = value.clone().dyn_into::<js_sys::ArrayBuffer>() {
        js_sys::Uint8Array::new(&buffer).to_vec()
    } else if let Ok(view) = value.clone().dyn_into::<js_sys::Uint8Array>() {
        view.to_vec()
    } else {
        return Err("expected an ArrayBuffer".to_owned());
    };
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

/// Sends a POST with a JSON body and resolves once the response arrives.
async fn request_with_body(method: &str, url: &str, body: &str) -> Result<Response, String> {
    let options = RequestInit::new();
    options.set_method(method);
    options.set_mode(RequestMode::Cors);
    options.set_credentials(RequestCredentials::Include);
    options.set_body(&JsValue::from_str(body));

    let request = Request::new_with_str_and_init(url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
    request
        .headers()
        .set("Content-Type", "application/json")
        .map_err(|_| "could not set the request headers".to_owned())?;
    let promise = web_sys::window()
        .ok_or_else(|| "no window available".to_owned())?
        .fetch_with_request(&request);

    JsFuture::from(promise)
        .await
        .map_err(|error| describe(&error))?
        .dyn_into()
        .map_err(|_| "the response was not a Response".to_owned())
}

/// Sends a request with credentials and resolves once the response arrives.
async fn request(method: &str, url: &str) -> Result<Response, String> {
    let options = RequestInit::new();
    options.set_method(method);
    options.set_mode(RequestMode::Cors);
    options.set_credentials(RequestCredentials::Include);

    let request = Request::new_with_str_and_init(url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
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
    let promise = response
        .text()
        .map_err(|_| "could not read the response body".to_owned())?;
    let body = JsFuture::from(promise)
        .await
        .map_err(|error| describe(&error))?;
    let text = body.as_string().unwrap_or_default();

    if ok {
        Ok(text)
    } else {
        Err(format!("HTTP {status}: {text}"))
    }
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

/// Percent-encodes a path segment, leaving unreserved characters alone.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_the_backend_camel_case_listing() -> Result<(), serde_json::Error> {
        let parsed: PasskeyList = serde_json::from_str(
            r#"{"passkeys":[{"id":"pk-1","credentialId":"c1","name":"This device","createdAt":"2026-10-13T08:51:10.760Z","lastUsedAt":"2026-12-08T07:17:30.894Z","transports":[]}]}"#,
        )?;
        assert_eq!(parsed.passkeys.len(), 1);
        assert_eq!(parsed.passkeys[0].name, "This device");
        assert_eq!(parsed.passkeys[0].created_at, "2026-10-13T08:51:10.760Z");
        assert_eq!(
            parsed.passkeys[0].last_used_at.as_deref(),
            Some("2026-12-08T07:17:30.894Z")
        );
        Ok(())
    }

    #[test]
    fn decodes_a_listing() -> Result<(), serde_json::Error> {
        let parsed: PasskeyList = serde_json::from_str(
            r#"{"passkeys":[{"id":"pk-1","credentialId":"c1","name":"Laptop","createdAt":"2026-10-13T08:51:00Z","lastUsedAt":"2026-12-08T07:17:00Z","transports":[]}]}"#,
        )?;
        assert_eq!(parsed.passkeys.len(), 1);
        assert_eq!(parsed.passkeys[0].name, "Laptop");
        Ok(())
    }

    #[test]
    fn an_unused_passkey_has_no_last_used_time() -> Result<(), serde_json::Error> {
        let parsed: PasskeyList = serde_json::from_str(
            r#"{"passkeys":[{"id":"pk-1","name":"Laptop","createdAt":"2026-10-13T08:51:00Z","lastUsedAt":null}]}"#,
        )?;
        assert_eq!(parsed.passkeys[0].last_used_at, None);
        Ok(())
    }

    #[test]
    fn id_is_percent_encoded() {
        assert_eq!(encode("a b/c"), "a%20b%2Fc");
    }
}
