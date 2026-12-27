//! Network access to the account endpoints.
//!
//! Only the public projection is fetched here: [`PublicAccount`] is the shape
//! the backend serves for anyone, so it carries no email or viewer preferences.
//! Requests are built and awaited here; scheduling belongs to the caller.

use shared::{accounts::Role, routes::ACCOUNTS};

use crate::data::http::{body_of, encode, request};
use crate::data::origin::api_origin;

/// Page size requested for the author picker's account listing.
///
/// Matches the backend's maximum, so one request covers the whole directory.
const LISTING_LIMIT: u32 = 500;

/// The public projection of an account, as served to any visitor.
///
/// Mirrors the backend's public account payload. The account record itself lives
/// in [`crate::data::account`] because `/auth/me` adds private fields.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub(crate) struct PublicAccount {
    /// Unique account identifier.
    pub(crate) id: String,
    /// Public username.
    pub(crate) username: String,
    /// Human-readable display name.
    pub(crate) display_name: String,
    /// Short public bio.
    #[serde(default)]
    pub(crate) bio: String,
    /// Optional avatar URL.
    #[serde(default)]
    pub(crate) avatar_url: Option<String>,
    /// Account role, shown as a badge beside the display name.
    pub(crate) role: Role,
    /// RFC 3339 timestamp of when the account joined.
    pub(crate) created_at: String,
}

/// Loads several accounts by id in one request.
///
/// The backend ignores unknown ids, so the reply may be shorter than `ids`.
///
/// # Errors
///
/// Returns a human-readable message when the request fails or the body cannot
/// be parsed.
pub(crate) async fn fetch_accounts(ids: &[String]) -> Result<Vec<PublicAccount>, String> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let joined = ids
        .iter()
        .map(|id| encode(id))
        .collect::<Vec<_>>()
        .join(",");
    let url = format!("{}{ACCOUNTS}?ids={joined}", api_origin());
    let response = request("GET", &url, false).await?;
    let text = body_of(response).await?;

    serde_json::from_str(&text).map_err(|error| format!("malformed response: {error}"))
}

/// Loads the public account listing, up to the backend's maximum page size.
///
/// Used by the author picker, which needs accounts the page has not referenced
/// yet.
///
/// # Errors
///
/// Returns a human-readable message when the request fails or the body cannot
/// be parsed.
pub(crate) async fn fetch_all_accounts() -> Result<Vec<PublicAccount>, String> {
    let url = format!("{}{ACCOUNTS}?limit={LISTING_LIMIT}", api_origin());
    let response = request("GET", &url, false).await?;
    let text = body_of(response).await?;

    serde_json::from_str(&text).map_err(|error| format!("malformed response: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_the_public_projection() -> Result<(), serde_json::Error> {
        let account: PublicAccount = serde_json::from_str(
            r#"{
                "id": "acc-1",
                "username": "zenflow",
                "display_name": "ZenFlow",
                "role": "creator",
                "bio": "Maker.",
                "avatar_url": null,
                "created_at": "2026-01-01T00:00:00Z",
                "verified": 1
            }"#,
        )?;
        assert_eq!(account.username, "zenflow");
        assert_eq!(account.avatar_url, None);
        Ok(())
    }

    #[test]
    fn missing_optional_fields_default() -> Result<(), serde_json::Error> {
        let account: PublicAccount = serde_json::from_str(
            r#"{"id":"acc-1","username":"a","display_name":"A","role":"creator","created_at":"2026-01-01T00:00:00Z"}"#,
        )?;
        assert_eq!(account.bio, "");
        assert_eq!(account.avatar_url, None);
        Ok(())
    }

    #[test]
    fn id_is_percent_encoded() {
        assert_eq!(encode("a b/c"), "a%20b%2Fc");
        assert_eq!(encode("aZ09-_.~"), "aZ09-_.~");
    }
}
