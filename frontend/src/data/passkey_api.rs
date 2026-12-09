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

/// JSON payload the backend sends at the start of registration.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RegisterBegin {
    /// Base64url challenge.
    challenge: String,
    /// Relying party the credential is scoped to.
    rp: RpEntity,
    /// Account the credential belongs to.
    user: UserEntity,
    /// Algorithms the authenticator may use.
    pub_key_cred_params: Vec<PubKeyCredParam>,
    /// Milliseconds before the prompt times out.
    timeout: u32,
    /// Attestation conveyance preference.
    attestation: String,
    /// Authenticator requirements.
    authenticator_selection: AuthenticatorSelection,
    /// Credentials already registered, which must not be recreated.
    exclude_credentials: Vec<CredentialDescriptor>,
}

/// The relying party a credential is scoped to.
#[derive(Debug, serde::Deserialize)]
struct RpEntity {
    /// Relying-party id, such as the site's domain.
    id: String,
    /// Human-readable relying-party name.
    name: String,
}

/// The account a credential belongs to.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserEntity {
    /// Base64url user handle.
    id: String,
    /// Username shown by the authenticator.
    name: String,
    /// Display name shown by the authenticator.
    display_name: String,
}

/// One accepted credential algorithm.
#[derive(Debug, serde::Deserialize)]
struct PubKeyCredParam {
    /// Credential type, usually `public-key`.
    #[serde(rename = "type")]
    kind: String,
    /// COSE algorithm identifier.
    alg: i64,
}

/// Authenticator requirements for the ceremony.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthenticatorSelection {
    /// Resident-key requirement.
    resident_key: String,
    /// User-verification requirement.
    user_verification: String,
}

/// One credential descriptor, used by `excludeCredentials`.
#[derive(Debug, serde::Deserialize)]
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

/// A friendly name for the current device, used to label a new passkey.
///
/// `WebAuthn` does not expose the authenticator's own name, so this falls back
/// to the platform named in the user agent, and to a generic label when the
/// browser hides it.
pub(crate) fn device_label() -> String {
    let Some(window) = web_sys::window() else {
        return "This device".to_owned();
    };
    let agent = window.navigator().user_agent().unwrap_or_default();
    device_label_from(&agent).to_owned()
}

/// Maps a user-agent string to a device label.
fn device_label_from(agent: &str) -> &'static str {
    let contains = |needle: &str| agent.contains(needle);
    if contains("iPhone") {
        "iPhone"
    } else if contains("iPad") {
        "iPad"
    } else if contains("Android") {
        "Android device"
    } else if contains("CrOS") {
        "Chromebook"
    } else if contains("Windows") {
        "Windows PC"
    } else if contains("Macintosh") || contains("Mac OS X") {
        "Mac"
    } else if contains("Linux") {
        "Linux PC"
    } else {
        "This device"
    }
}

/// Asks the backend to start a registration ceremony.
///
/// The returned options are fetched ahead of the click that opens the
/// authenticator prompt. Firefox only honours the transient user activation
/// from that click for a short while (and not across a network round-trip), so
/// the `await` here must not sit between the click and `credentials.create`.
pub(crate) async fn begin_registration() -> Result<RegisterBegin, String> {
    let begin_url = format!("{}{AUTH_PASSKEY_REGISTER_BEGIN}", api_origin());
    let begin = request_with_body("POST", &begin_url, "{}").await?;
    let options_text = body_of(begin).await?;
    serde_json::from_str(&options_text)
        .map_err(|error| format!("invalid creation options: {error}"))
}

/// Runs the `WebAuthn` creation ceremony with pre-fetched options.
///
/// The backend sends the `publicKey` options, the browser prompts for an
/// authenticator, and the resulting attestation is posted back for
/// verification. Must be awaited directly from the user's click so the browser
/// still sees the activation that opened the prompt.
///
/// # Errors
///
/// Returns a human-readable message when WebAuthn is unavailable, the user
/// cancels, the backend rejects the attestation, or any request fails.
pub(crate) async fn finish_registration(begin: &RegisterBegin, name: &str) -> Result<(), String> {
    let window = web_sys::window().ok_or_else(|| "no window available".to_owned())?;
    let container = window.navigator().credentials();

    let creation = registration_options(begin)?;
    let promise = container
        .create_with_options(&creation.unchecked_into())
        .map_err(|error| format!("failed to start passkey registration: {error:?}"))?;
    let credential = JsFuture::from(promise)
        .await
        .map_err(|error| describe_ceremony_error(&error))?;

    let body = attestation_body(&credential, name)?;
    let finish_url = format!("{}{AUTH_PASSKEY_REGISTER_FINISH}", api_origin());
    let finish = request_with_body("POST", &finish_url, &body).await?;
    body_of(finish).await.map(|_| ())
}

/// Turns a rejected `credentials.create` promise into a readable message.
///
/// The rejection is a `DOMException`, which carries the error name on its own
/// property rather than as a string, so the name has to be read before falling
/// back to the debug rendering.
fn describe_ceremony_error(error: &JsValue) -> String {
    let (name, message) = match error.clone().dyn_into::<web_sys::DomException>() {
        Ok(exception) => (exception.name(), exception.message()),
        Err(value) => (value.as_string().unwrap_or_default(), String::new()),
    };
    ceremony_error_message(&name, &message)
}

/// Maps a `DOMException` name (and fallback message) to a user-facing string.
///
/// Kept free of `wasm-bindgen` types so it stays testable on the host.
fn ceremony_error_message(name: &str, message: &str) -> String {
    match name {
        "NotAllowedError" => {
            "Passkey registration was cancelled or timed out. If no prompt appeared, \
             this browser could not reach an authenticator; try a security key."
                .to_owned()
        }
        "InvalidStateError" => "This device already holds a passkey for your account.".to_owned(),
        "NotSupportedError" | "SecurityError" => {
            "This browser cannot register a passkey here.".to_owned()
        }
        _ if message.is_empty() => format!("passkey registration failed: {name}"),
        _ => format!("passkey registration failed: {message}"),
    }
}

/// Builds the `CredentialCreationOptions` object for `credentials.create`.
///
/// The backend sends the binary fields base64url-encoded, so the challenge,
/// user handle, and excluded credential ids are decoded here; the browser
/// rejects strings where it expects a buffer.
fn registration_options(begin: &RegisterBegin) -> Result<js_sys::Object, String> {
    let rp = js_sys::Object::new();
    set(&rp, "id", &JsValue::from_str(&begin.rp.id))?;
    set(&rp, "name", &JsValue::from_str(&begin.rp.name))?;

    let user = js_sys::Object::new();
    set(&user, "id", &b64_to_array(&begin.user.id)?.into())?;
    set(&user, "name", &JsValue::from_str(&begin.user.name))?;
    set(
        &user,
        "displayName",
        &JsValue::from_str(&begin.user.display_name),
    )?;

    let params = js_sys::Array::new();
    for param in &begin.pub_key_cred_params {
        let entry = js_sys::Object::new();
        set(&entry, "type", &JsValue::from_str(&param.kind))?;
        let alg = i32::try_from(param.alg).map_err(|_| "algorithm out of range".to_owned())?;
        set(&entry, "alg", &JsValue::from(alg))?;
        params.push(&entry);
    }

    let selection = js_sys::Object::new();
    set(
        &selection,
        "residentKey",
        &JsValue::from_str(&begin.authenticator_selection.resident_key),
    )?;
    set(
        &selection,
        "userVerification",
        &JsValue::from_str(&begin.authenticator_selection.user_verification),
    )?;

    let exclude = js_sys::Array::new();
    for descriptor in &begin.exclude_credentials {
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
        exclude.push(&entry);
    }

    let public_key = js_sys::Object::new();
    set(&public_key, "rp", &rp.into())?;
    set(&public_key, "user", &user.into())?;
    set(
        &public_key,
        "challenge",
        &b64_to_array(&begin.challenge)?.into(),
    )?;
    set(&public_key, "pubKeyCredParams", &params.into())?;
    set(
        &public_key,
        "timeout",
        &JsValue::from_f64(f64::from(begin.timeout)),
    )?;
    set(
        &public_key,
        "attestation",
        &JsValue::from_str(&begin.attestation),
    )?;
    set(&public_key, "authenticatorSelection", &selection.into())?;
    set(&public_key, "excludeCredentials", &exclude.into())?;

    let creation = js_sys::Object::new();
    set(&creation, "publicKey", &public_key.into())?;
    Ok(creation)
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
    let transports = transports(&response);

    Ok(serde_json::json!({
        "id": id,
        "rawId": array_to_b64(&raw_id)?,
        "type": "public-key",
        "name": name,
        "response": {
            "attestationObject": attestation_object,
            "clientDataJSON": client_data,
            "transports": transports,
        },
    })
    .to_string())
}

/// Decodes a base64url (no padding) string into the byte array `WebAuthn`
/// expects for binary option fields.
fn b64_to_array(encoded: &str) -> Result<js_sys::Uint8Array, String> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(encoded)
        .map_err(|error| format!("invalid base64url: {error}"))?;
    let length = u32::try_from(bytes.len()).map_err(|_| "input too large".to_owned())?;
    let array = js_sys::Uint8Array::new_with_length(length);
    array.copy_from(&bytes);
    Ok(array)
}

/// Reads the credential response's transports, when the browser exposes them.
fn transports(response: &JsValue) -> Vec<String> {
    let Ok(value) = js_sys::Reflect::get(response, &JsValue::from_str("getTransports")) else {
        return Vec::new();
    };
    let Ok(method) = value.dyn_into::<js_sys::Function>() else {
        return Vec::new();
    };
    let Ok(value) = method.call0(response) else {
        return Vec::new();
    };
    let Ok(list) = value.dyn_into::<js_sys::Array>() else {
        return Vec::new();
    };
    list.iter().filter_map(|value| value.as_string()).collect()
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

    #[test]
    fn device_labels_follow_the_user_agent() {
        assert_eq!(
            device_label_from("Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X)"),
            "iPhone"
        );
        assert_eq!(
            device_label_from("Mozilla/5.0 (iPad; CPU OS 17_0 like Mac OS X)"),
            "iPad"
        );
        assert_eq!(
            device_label_from("Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36"),
            "Android device"
        );
        assert_eq!(
            device_label_from("Mozilla/5.0 (X11; CrOS x86_64 14541.0.0) AppleWebKit/537.36"),
            "Chromebook"
        );
        assert_eq!(
            device_label_from("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36"),
            "Windows PC"
        );
        assert_eq!(
            device_label_from("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)"),
            "Mac"
        );
        assert_eq!(
            device_label_from("Mozilla/5.0 (X11; Linux x86_64)"),
            "Linux PC"
        );
        assert_eq!(device_label_from(""), "This device");
    }

    #[test]
    fn decodes_registration_options() -> Result<(), serde_json::Error> {
        let begin: RegisterBegin = serde_json::from_str(
            r#"{"rp":{"id":"localhost","name":"Cadiotheka"},"user":{"id":"dXNlcg","name":"illyrius666","displayName":"Illyrius"},"challenge":"Y2hhbGxlbmdl","pubKeyCredParams":[{"type":"public-key","alg":-7}],"timeout":60000,"attestation":"none","authenticatorSelection":{"residentKey":"required","userVerification":"preferred"},"excludeCredentials":[{"type":"public-key","id":"Y3JlZA","transports":["internal"]}]}"#,
        )?;
        assert_eq!(begin.challenge, "Y2hhbGxlbmdl");
        assert_eq!(begin.rp.id, "localhost");
        assert_eq!(begin.user.display_name, "Illyrius");
        assert_eq!(begin.pub_key_cred_params[0].alg, -7);
        assert_eq!(begin.authenticator_selection.resident_key, "required");
        assert_eq!(begin.exclude_credentials[0].transports, vec!["internal"]);
        Ok(())
    }

    #[test]
    fn a_not_allowed_ceremony_reads_as_cancelled() {
        assert!(ceremony_error_message("NotAllowedError", "opaque").contains("cancelled"));
    }

    #[test]
    fn an_unknown_ceremony_error_mentions_its_name() {
        assert_eq!(
            ceremony_error_message("UnknownError", ""),
            "passkey registration failed: UnknownError"
        );
    }

    #[test]
    fn an_unknown_ceremony_error_prefers_its_message() {
        assert_eq!(
            ceremony_error_message("UnknownError", "boom"),
            "passkey registration failed: boom"
        );
    }
}
