//! Network access to the tag endpoints.
//!
//! The catalog is public and fetched once per session. Creating a tag carries
//! the session cookie; the backend answers with the stored tag, reusing an
//! existing tag when the normalized id already exists.

use web_sys::Response;

use shared::{routes::TAGS, tags::Tag, validation::ValidationErrorResponse};

use crate::data::http::{body_of, failed_response, request, request_json, response_text};
use crate::data::origin::api_origin;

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
    let response = request_json("POST", &url, &body, true).await?;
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
        .unwrap_or_else(|| failed_response(status, text))
}

/// Reads a tag response, surfacing a validation message on rejection.
async fn decode_tag(response: Response) -> Result<Tag, String> {
    let status = response.status();
    let ok = response.ok();
    let text = response_text(response).await?;

    if ok {
        parse_tag(&text)
    } else {
        Err(error_message(status, &text))
    }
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
