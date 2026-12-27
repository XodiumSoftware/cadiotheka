//! Shared account types used by the frontend and backend.

use serde::{Deserialize, Serialize};

/// The set of roles an account can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Regular content creator.
    Creator,
    /// Platform administrator.
    Admin,
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Creator => write!(f, "creator"),
            Self::Admin => write!(f, "admin"),
        }
    }
}

/// Controls which parts of a project an account may modify.
///
/// The backend enforces this; the frontend uses it to decide which editing
/// affordances to render, so the two cannot disagree about who is allowed to
/// do what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectPermission {
    /// Nobody is granted the requested change.
    None,
    /// The account may edit the project's content fields.
    Content,
    /// The account may edit content *and* the collaborator list.
    Ownership,
}

impl ProjectPermission {
    /// Resolves the permission an account has on a project.
    ///
    /// Collaborators can edit a project's content, but only the author (or an
    /// admin) may change who the collaborators are. Granting that to
    /// collaborators would let any of them add accomplices or remove the
    /// others, so the collaborator list stays behind an ownership check.
    #[must_use]
    pub fn project(
        role: Role,
        account_id: &str,
        author_id: &str,
        collaborators: &[String],
    ) -> Self {
        if role == Role::Admin || account_id == author_id {
            return Self::Ownership;
        }
        if collaborators.iter().any(|id| id == account_id) {
            return Self::Content;
        }
        Self::None
    }

    /// Returns `true` when content fields may be edited.
    #[must_use]
    pub const fn can_edit_content(self) -> bool {
        matches!(self, Self::Content | Self::Ownership)
    }

    /// Returns `true` when the collaborator list may be edited.
    #[must_use]
    pub const fn can_edit_collaborators(self) -> bool {
        matches!(self, Self::Ownership)
    }
}

/// The shared wire shape of an account as it crosses the API boundary.
///
/// This is the canonical contract both crates agree on: it matches the JSON
/// the backend serializes and the frontend decodes, with a string timestamp and
/// an optional provider. The backend's own [`Account`] and the frontend's
/// richer record both project onto this shape, so a single round-trip test
/// guards the contract instead of a hand-rolled mirror on each side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountWire {
    /// Unique account identifier.
    pub id: String,
    /// Public username used in URLs and attribution.
    pub username: String,
    /// Human-readable display name.
    pub display_name: String,
    /// Contact email, present only on the authenticated account.
    #[serde(default)]
    pub email: String,
    /// Account role.
    pub role: Role,
    /// Short public bio.
    #[serde(default)]
    pub bio: String,
    /// Optional avatar URL.
    pub avatar_url: Option<String>,
    /// Ids of projects owned by this account.
    #[serde(default)]
    pub project_ids: Vec<String>,
    /// RFC 3339 timestamp when the account was created.
    pub created_at: String,
    /// Whether the account is verified, stored as a `SQLite` integer.
    #[serde(default)]
    pub verified: i32,
    /// JSON blob of account-scoped viewer preferences.
    #[serde(default)]
    pub viewer_preferences: String,
    /// OAuth provider that created the account, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// Provider-scoped identifier for the account, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
}

/// Normalizes a raw provider login into a valid username.
///
/// Keeps alphanumeric characters, hyphens, and underscores; replaces all
/// other characters with underscores. Falls back to `user` when the result
/// would be all underscores.
#[must_use]
pub fn sanitize_username(login: &str) -> String {
    let mut out = String::with_capacity(login.len().min(32));
    for ch in login.chars().take(32) {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.chars().all(|c| c == '_') {
        out.clear();
        out.push_str("user");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_serializes_to_snake_case() -> Result<(), serde_json::Error> {
        assert_eq!(serde_json::to_string(&Role::Creator)?, "\"creator\"");
        assert_eq!(serde_json::to_string(&Role::Admin)?, "\"admin\"");
        Ok(())
    }

    #[test]
    fn role_displays_as_wire_id() {
        assert_eq!(Role::Creator.to_string(), "creator");
        assert_eq!(Role::Admin.to_string(), "admin");
    }

    #[test]
    fn sanitize_username_keeps_allowed_characters() {
        assert_eq!(sanitize_username("hello-world_123"), "hello-world_123");
    }

    #[test]
    fn sanitize_username_replaces_invalid_characters() {
        assert_eq!(sanitize_username("hello world@foo"), "hello_world_foo");
    }

    #[test]
    fn sanitize_username_falls_back_for_empty() {
        assert_eq!(sanitize_username(""), "user");
        assert_eq!(sanitize_username("!!!"), "user");
    }

    #[test]
    fn author_and_admin_may_edit_collaborators() {
        let collaborators = vec!["acc-2".to_owned()];
        assert_eq!(
            ProjectPermission::project(Role::Creator, "acc-1", "acc-1", &collaborators),
            ProjectPermission::Ownership
        );
        assert_eq!(
            ProjectPermission::project(Role::Admin, "acc-9", "acc-1", &collaborators),
            ProjectPermission::Ownership
        );
    }

    #[test]
    fn collaborators_may_edit_content_but_not_collaborators() {
        let collaborators = vec!["acc-2".to_owned()];
        let permission =
            ProjectPermission::project(Role::Creator, "acc-2", "acc-1", &collaborators);
        assert!(permission.can_edit_content());
        assert!(!permission.can_edit_collaborators());
    }

    #[test]
    fn unrelated_accounts_are_denied() {
        let collaborators = vec!["acc-2".to_owned()];
        let permission =
            ProjectPermission::project(Role::Creator, "acc-3", "acc-1", &collaborators);
        assert_eq!(permission, ProjectPermission::None);
        assert!(!permission.can_edit_content());
        assert!(!permission.can_edit_collaborators());
    }

    #[test]
    fn account_wire_round_trips() -> Result<(), serde_json::Error> {
        let account = AccountWire {
            id: "acc-1".to_owned(),
            username: "creator".to_owned(),
            display_name: "Creator".to_owned(),
            email: "creator@example.com".to_owned(),
            role: Role::Creator,
            bio: "Bio".to_owned(),
            avatar_url: Some("https://example.com/avatar.png".to_owned()),
            project_ids: vec!["proj-1".to_owned()],
            created_at: "2025-01-01T00:00:00Z".to_owned(),
            verified: 1,
            viewer_preferences: "{}".to_owned(),
            provider: Some("github".to_owned()),
            provider_id: Some("gh-123".to_owned()),
        };
        let json = serde_json::to_string(&account)?;
        let back: AccountWire = serde_json::from_str(&json)?;
        assert_eq!(back, account);
        Ok(())
    }

    #[test]
    fn account_wire_decodes_a_public_row_with_defaults() -> Result<(), serde_json::Error> {
        let row = r#"{
            "id": "acc-1",
            "username": "zenflow",
            "display_name": "ZenFlow",
            "role": "creator",
            "avatar_url": null,
            "created_at": "2024-01-15T12:00:00Z",
            "verified": 1
        }"#;
        let account: AccountWire = serde_json::from_str(row)?;
        assert_eq!(account.username, "zenflow");
        assert_eq!(account.role, Role::Creator);
        assert_eq!(account.email, "", "email is omitted for public payloads");
        assert_eq!(account.viewer_preferences, "");
        assert_eq!(account.provider, None);
        assert!(
            account.project_ids.is_empty(),
            "project_ids is omitted for public payloads"
        );
        Ok(())
    }
}
