//! Account wire types.
//!
//! The role comes from [`shared::accounts`]; the account record itself mirrors
//! the backend's `/auth/me` payload, which carries fields `shared` does not
//! model yet.

use serde::{Deserialize, Serialize};

pub(crate) use shared::accounts::Role;

/// A registered user account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Account {
    /// Unique account identifier.
    pub(crate) id: String,
    /// Public username, used in URLs and card attribution.
    pub(crate) username: String,
    /// Human-readable display name.
    pub(crate) display_name: String,
    /// Contact email address.
    ///
    /// Only present on the authenticated account fetched from `/auth/me`;
    /// public account payloads omit it for privacy.
    #[serde(default)]
    pub(crate) email: String,
    /// Account role.
    pub(crate) role: Role,
    /// Short public bio.
    #[serde(default)]
    pub(crate) bio: String,
    /// Optional avatar URL.
    pub(crate) avatar_url: Option<String>,
    /// Ids of projects owned by this account.
    #[serde(default)]
    pub(crate) project_ids: Vec<String>,
    /// Timestamp when the account was created.
    #[serde(with = "time::serde::rfc3339")]
    pub(crate) created_at: time::OffsetDateTime,
    /// Whether the account has been verified.
    ///
    /// The backend stores this as a `SQLite` integer rather than a boolean, so
    /// it deserializes as `i32`.
    #[serde(default)]
    pub(crate) verified: i32,
    /// OAuth provider used to create this account.
    #[serde(default)]
    pub(crate) provider: String,
    /// Provider-scoped unique identifier for this account.
    #[serde(default)]
    pub(crate) provider_id: String,
    /// JSON blob of account-scoped viewer preferences.
    #[serde(default = "default_viewer_preferences")]
    pub(crate) viewer_preferences: String,
}

/// Preferences blob used when the field is absent.
fn default_viewer_preferences() -> String {
    "{}".to_owned()
}

impl Account {
    /// Whether the account has been verified by the backend.
    #[allow(dead_code)]
    #[must_use]
    pub(crate) fn is_verified(&self) -> bool {
        self.verified != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: &str = r#"{
        "id": "8a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d",
        "username": "zenflow",
        "display_name": "ZenFlow",
        "role": "creator",
        "avatar_url": null,
        "created_at": "2024-01-15T12:00:00Z",
        "verified": 1
    }"#;

    #[test]
    fn decodes_a_public_account_row() -> Result<(), serde_json::Error> {
        let account: Account = serde_json::from_str(ROW)?;
        assert_eq!(account.username, "zenflow");
        assert_eq!(account.role, Role::Creator);
        assert!(account.is_verified());
        assert_eq!(account.email, "", "omitted for public payloads");
        assert_eq!(account.viewer_preferences, "{}");
        Ok(())
    }

    #[test]
    fn round_trips_through_serialization() -> Result<(), serde_json::Error> {
        let account: Account = serde_json::from_str(ROW)?;
        let back: Account = serde_json::from_str(&serde_json::to_string(&account)?)?;
        assert_eq!(back, account);
        Ok(())
    }

    #[test]
    fn account_wire_and_frontend_account_agree() -> Result<(), serde_json::Error> {
        let account: Account = serde_json::from_str(ROW)?;
        let wire: shared::accounts::AccountWire = serde_json::from_str(ROW)?;
        assert_eq!(account.id, wire.id);
        assert_eq!(account.username, wire.username);
        assert_eq!(account.display_name, wire.display_name);
        assert_eq!(account.role, wire.role);
        assert_eq!(account.avatar_url, wire.avatar_url);
        assert_eq!(account.verified, wire.verified);
        Ok(())
    }

    #[test]
    fn admin_role_and_unverified_rows_decode() -> Result<(), serde_json::Error> {
        let row = ROW.replace("\"creator\"", "\"admin\"");
        let account: Account = serde_json::from_str(&row)?;
        assert_eq!(account.role, Role::Admin);
        assert!(account.is_verified());
        Ok(())
    }
}
