//! Project wire types.
//!
//! These mirror [`shared::projects`] field for field, including the JSON-string
//! encoding used for the list columns. They are duplicated rather than imported
//! because depending on `shared` would pull the `worker` crate into the wasm
//! build. The round-trip tests pin the duplicate to the backend's format.

use serde::{Deserialize, Serialize};

/// A single IFC file version attached to a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ProjectVersion {
    /// Unique version identifier.
    pub id: String,
    /// Identifier of the project this version belongs to.
    pub project_id: String,
    /// Original filename of the uploaded IFC model.
    pub filename: String,
    /// R2 object key for the stored IFC file.
    pub ifc_key: String,
    /// RFC 3339 timestamp when the version was uploaded.
    pub created_at: String,
    /// Size of the IFC file in bytes.
    #[serde(default)]
    pub file_size: i64,
    /// Semantic version string for this release, such as `1.0.0`.
    #[serde(default)]
    pub version: String,
    /// Number of times this version has been downloaded.
    #[serde(default)]
    pub downloads: i64,
}

/// A Cadiotheka project as exchanged over the API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Project {
    /// Unique project identifier.
    pub id: String,
    /// Project title.
    pub title: String,
    /// Author display name, denormalized onto the row for listing.
    pub author: String,
    /// Author account identifier.
    pub author_id: String,
    /// Author username, used for `@author:` filtering and links.
    pub author_username: String,
    /// Account ids of credited collaborators.
    #[serde(with = "json_column")]
    pub collaborator_ids: Vec<String>,
    /// Wire ids of the tags categorizing this content.
    #[serde(with = "json_column")]
    pub tags: Vec<String>,
    /// Download count.
    pub downloads: u64,
    /// Account ids of users who have favorited the project.
    #[serde(with = "json_column")]
    pub favorites: Vec<String>,
    /// Whether the project is still a draft, hidden from the public listing.
    ///
    /// Stored as an integer because D1 hands integers back as numbers.
    #[serde(default)]
    pub draft: i64,
    /// RFC 3339 timestamp of the project's last publication or update.
    pub timestamp: String,
    /// IFC file versions attached to the project.
    ///
    /// Populated by the detail endpoint; the listing omits it, so it defaults to
    /// empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub versions: Vec<ProjectVersion>,
}

impl Project {
    /// Returns `true` when `account_id` is credited as a collaborator.
    #[allow(dead_code)]
    #[must_use]
    pub(crate) fn has_collaborator(&self, account_id: &str) -> bool {
        self.collaborator_ids.iter().any(|id| id == account_id)
    }

    /// Returns the newest version, which is the one served by default.
    #[allow(dead_code)]
    #[must_use]
    pub(crate) fn latest_version(&self) -> Option<&ProjectVersion> {
        self.versions.first()
    }

    /// Returns [`timestamp`](Self::timestamp) as a date, falling back to the
    /// Unix epoch when the row carries a malformed value.
    #[must_use]
    pub(crate) fn timestamp_parsed(&self) -> time::OffsetDateTime {
        crate::format::parse_rfc3339(&self.timestamp)
    }
}

/// Client-editable fields sent when creating a project.
///
/// Mirrors [`shared::projects::ProjectPayload`]: server-owned fields are
/// assigned by the backend and never sent from here.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ProjectPayload {
    /// Project title.
    pub title: String,
    /// Wire ids of the tags categorizing this content.
    #[serde(with = "json_column")]
    pub tags: Vec<String>,
}

/// Serde adapters for columns that hold JSON text.
///
/// D1 stores these lists as TEXT containing a JSON array, while the API hands
/// them to the browser as a JSON-encoded string rather than a nested array.
/// Serializing and deserializing both have to go through that representation,
/// so the adapters are applied with `#[serde(with = ...)]`.
mod json_column {
    use serde::{Deserialize, Deserializer, Serializer};

    /// Writes a string list as a JSON array encoded into a single string.
    ///
    /// # Errors
    ///
    /// Returns the serializer's error when the list cannot be encoded.
    pub(super) fn serialize<T, S>(value: &[T], serializer: S) -> Result<S::Ok, S::Error>
    where
        T: serde::Serialize,
        S: Serializer,
    {
        serializer.serialize_str(&serde_json::to_string(value).map_err(serde::ser::Error::custom)?)
    }

    /// Reads a string holding a JSON array back into a list.
    ///
    /// # Errors
    ///
    /// Returns a deserialization error when the value is not a string or the
    /// string is not a valid JSON array of strings.
    pub(super) fn deserialize<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = serde_json::Value::deserialize(deserializer)?;
        match value {
            serde_json::Value::String(text) => {
                serde_json::from_str(&text).map_err(serde::de::Error::custom)
            }
            other => serde_json::from_value(other).map_err(serde::de::Error::custom),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row exactly as the backend serializes it, including the JSON-string
    /// encoding of the list columns.
    const ROW: &str = r#"{
        "id": "3f0c4a52-0f6e-4c7e-9d38-6f3f1f6f3a11",
        "title": "Parametric Screw",
        "author": "ZenFlow",
        "author_id": "8a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d",
        "author_username": "zenflow",
        "collaborator_ids": "[\"8a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d\"]",
        "tags": "[\"parametric\",\"3d_model\"]",
        "downloads": 1200,
        "favorites": "[\"user-a\",\"user-b\"]",
        "timestamp": "2024-01-15T12:00:00Z"
    }"#;

    #[test]
    fn decodes_a_listing_row_from_the_backend() -> Result<(), serde_json::Error> {
        let project: Project = serde_json::from_str(ROW)?;
        assert_eq!(project.title, "Parametric Screw");
        assert_eq!(project.author_username, "zenflow");
        assert_eq!(project.tags, vec!["parametric", "3d_model"]);
        assert_eq!(project.favorites, vec!["user-a", "user-b"]);
        assert_eq!(project.downloads, 1200);
        assert_eq!(project.versions, Vec::<ProjectVersion>::new());
        Ok(())
    }

    #[test]
    fn serialization_matches_the_shared_wire_format() -> Result<(), serde_json::Error> {
        let project: Project = serde_json::from_str(ROW)?;
        let value: serde_json::Value = serde_json::from_str(&serde_json::to_string(&project)?)?;

        assert_eq!(value["tags"], r#"["parametric","3d_model"]"#);
        assert_eq!(value["favorites"], r#"["user-a","user-b"]"#);
        assert!(value["collaborator_ids"].is_string());
        assert!(
            value.get("versions").is_none(),
            "empty versions are omitted"
        );
        Ok(())
    }

    #[test]
    fn round_trips_through_serialization() -> Result<(), serde_json::Error> {
        let project: Project = serde_json::from_str(ROW)?;
        let back: Project = serde_json::from_str(&serde_json::to_string(&project)?)?;
        assert_eq!(back, project);
        Ok(())
    }

    #[test]
    fn version_defaults_apply_to_detail_rows() -> Result<(), serde_json::Error> {
        let version: ProjectVersion = serde_json::from_str(
            r#"{
                "id": "v1",
                "project_id": "p1",
                "filename": "screw.ifc",
                "ifc_key": "ifcs/p1/screw.ifc",
                "created_at": "2024-02-01T09:30:00Z"
            }"#,
        )?;
        assert_eq!(version.file_size, 0);
        assert_eq!(version.version, "");
        assert_eq!(version.downloads, 0);
        Ok(())
    }

    #[test]
    fn rejects_a_list_column_that_is_not_json() {
        let broken = ROW.replace(r#""[\"parametric\",\"3d_model\"]""#, r#""{not json}""#);
        assert!(serde_json::from_str::<Project>(&broken).is_err());
    }

    #[test]
    fn exposes_the_latest_version_and_collaborators() -> Result<(), serde_json::Error> {
        let json = r#"{
            "id": "p1", "title": "T", "author": "A", "author_id": "aid",
            "author_username": "a", "collaborator_ids": "[\"acct-1\"]",
            "tags": "[]", "downloads": 0,
            "favorites": "[]", "timestamp": "2024-01-15T12:00:00Z",
            "versions": [
                {"id":"v2","project_id":"p1","filename":"b.ifc",
                 "ifc_key":"k2","created_at":"2024-02-01T00:00:00Z"},
                {"id":"v1","project_id":"p1","filename":"a.ifc",
                 "ifc_key":"k1","created_at":"2024-01-01T00:00:00Z"}
            ]
        }"#;
        let project: Project = serde_json::from_str(json)?;
        assert_eq!(project.latest_version().map(|v| v.id.as_str()), Some("v2"));
        assert!(project.has_collaborator("acct-1"));
        assert!(!project.has_collaborator("acct-2"));
        Ok(())
    }
}
