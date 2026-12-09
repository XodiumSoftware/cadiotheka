//! Project wire types shared by the frontend and backend.
//!
//! The backend serializes these structs straight into the D1-backed JSON API,
//! and the frontend deserializes the same definitions, so the contract cannot
//! drift between the two crates.
//!
//! Tag columns deliberately carry wire ids (`Vec<String>`) rather than
//! [`crate::tags::Tag`] values. The tag set evolves independently of stored
//! rows, and a project that references a retired tag must still load; callers
//! resolve ids to [`crate::tags::Tag`] through [`crate::tags::Tag::from_id`]
//! at the point where they need a label or color.

use serde::{Deserialize, Serialize};

/// A single IFC file version attached to a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectVersion {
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
    /// Semantic version string for this release (e.g. `1.0.0`).
    #[serde(default)]
    pub version: String,
    /// Number of times this version has been downloaded.
    #[serde(default)]
    pub downloads: i64,
}

/// A Cadiotheka project as exchanged over the API.
///
/// Carries every server-owned field, so the same type is used to serialize a
/// D1 row and to read it back in the browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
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
    #[serde(with = "crate::json_column")]
    pub collaborator_ids: Vec<String>,
    /// Wire ids of the tags categorizing this content.
    #[serde(with = "crate::json_column")]
    pub tags: Vec<String>,
    /// Download count.
    pub downloads: u64,
    /// Account ids of users who have favorited the project.
    #[serde(with = "crate::json_column")]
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
    /// Populated by the detail endpoint; the listing omits it, so it defaults
    /// to empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub versions: Vec<ProjectVersion>,
}

impl Project {
    /// Whether the project is still a draft, hidden from the public listing.
    #[must_use]
    pub const fn is_draft(&self) -> bool {
        self.mode().is_draft()
    }

    /// The project's publication state.
    #[must_use]
    pub const fn mode(&self) -> ProjectMode {
        ProjectMode::from_draft(self.draft)
    }
}

/// Publication state of a project.
///
/// The stored `draft` column keeps its historical flag (`0` published, `1`
/// draft), so the conversions are explicit rather than relying on the enum's
/// declaration order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectMode {
    /// Hidden from the public listing until published.
    Draft,
    /// Visible in the public listing.
    Published,
}

impl ProjectMode {
    /// Reads the stored `draft` flag, where `0` means published.
    #[must_use]
    pub const fn from_draft(draft: i64) -> Self {
        if draft == 0 {
            Self::Published
        } else {
            Self::Draft
        }
    }

    /// The stored `draft` flag for this mode, where `0` means published.
    #[must_use]
    pub const fn draft_flag(self) -> i64 {
        match self {
            Self::Draft => 1,
            Self::Published => 0,
        }
    }

    /// Whether the project is still a draft.
    #[must_use]
    pub const fn is_draft(self) -> bool {
        matches!(self, Self::Draft)
    }

    /// The label shown for this mode in the UI.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Draft => "Draft",
            Self::Published => "Published",
        }
    }
}

/// Client-editable fields of a project, used for both create and update.
///
/// Server-owned fields (`id`, attribution, `downloads`, `favorites`,
/// `timestamp`, `versions`) are assigned by the backend and ignored when a
/// request body carries them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectPayload {
    /// Project title.
    pub title: String,
    /// Account ids of credited collaborators.
    #[serde(default, with = "crate::json_column")]
    pub collaborator_ids: Vec<String>,
    /// Wire ids of the tags categorizing this content.
    #[serde(default, with = "crate::json_column")]
    pub tags: Vec<String>,
}

/// Partial payload used to patch individual project fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectPatch {
    /// New title, when changing it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// New tag ids, when replacing them.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "opt_json_column"
    )]
    pub tags: Option<Vec<String>>,
    /// New collaborator ids, when replacing them.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "opt_json_column"
    )]
    pub collaborator_ids: Option<Vec<String>>,
    /// New draft flag, when changing publication status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<i64>,
}

/// Serde adapter for an optional string list stored as JSON text.
///
/// The patch endpoint receives these columns as JSON arrays rather than the
/// JSON-in-TEXT form the stored rows use, so this adapter handles the plain
/// array representation.
mod opt_json_column {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    /// Serde's `with` protocol hands the adapter a reference, so the signature
    /// cannot take `Option<&Vec<String>>`.
    #[allow(clippy::ref_option)]
    pub(super) fn serialize<S: Serializer>(
        value: &Option<Vec<String>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match value.as_deref() {
            Some(value) => value.serialize(serializer),
            None => serializer.serialize_none(),
        }
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Vec<String>>, D::Error> {
        Option::<Vec<String>>::deserialize(deserializer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_project() -> Project {
        Project {
            id: "71e3dcb4-f52a-4ebc-bd1e-7052a8d5e5d2".to_owned(),
            title: "Mountain Bike".to_owned(),
            author: "TrailBlazer".to_owned(),
            author_id: "8af81bd9-b70a-4d64-89e9-83bbc4e0297d".to_owned(),
            author_username: "trailblazer".to_owned(),
            collaborator_ids: vec!["acc-2".to_owned()],
            tags: vec!["3d_model".to_owned(), "vehicle".to_owned()],
            downloads: 1200,
            favorites: vec!["acc-3".to_owned()],
            draft: 0,
            timestamp: "2026-07-07T14:30:00Z".to_owned(),
            versions: Vec::new(),
        }
    }

    #[test]
    fn project_roundtrips_through_json() -> Result<(), serde_json::Error> {
        let project = sample_project();
        let json = serde_json::to_string(&project)?;
        let decoded: Project = serde_json::from_str(&json)?;
        assert_eq!(decoded, project);
        Ok(())
    }

    /// D1 hands back list columns as TEXT holding a JSON array, so the wire
    /// format keeps that shape rather than emitting a nested array.
    #[test]
    fn list_columns_serialize_as_json_text() -> Result<(), serde_json::Error> {
        let json = serde_json::to_value(sample_project())?;
        for field in ["tags", "favorites", "collaborator_ids"] {
            let value = json.get(field).and_then(|v| v.as_str()).unwrap_or_default();
            assert!(value.starts_with('[') && value.ends_with(']'), "{field}");
        }
        Ok(())
    }

    #[test]
    fn omitted_versions_are_not_serialized() -> Result<(), serde_json::Error> {
        let json = serde_json::to_value(sample_project())?;
        assert!(json.get("versions").is_none());
        Ok(())
    }

    #[test]
    fn versions_default_to_empty_when_omitted() -> Result<(), serde_json::Error> {
        let json = r#"{"id":"p1","title":"T","author":"A","author_id":"a1","author_username":"a","collaborator_ids":"[]","tags":"[]","downloads":0,"favorites":"[]","timestamp":"2026-07-07T14:30:00Z"}"#;
        let project: Project = serde_json::from_str(json)?;
        assert_eq!(project.versions, Vec::<ProjectVersion>::new());
        Ok(())
    }

    #[test]
    fn payload_roundtrips_through_json() -> Result<(), serde_json::Error> {
        let payload = ProjectPayload {
            title: "Bike".to_owned(),
            collaborator_ids: vec!["acc-2".to_owned()],
            tags: vec!["vehicle".to_owned()],
        };
        let decoded: ProjectPayload = serde_json::from_str(&serde_json::to_string(&payload)?)?;
        assert_eq!(decoded, payload);
        Ok(())
    }

    /// The frontend sends patch bodies with real JSON arrays, not JSON-in-TEXT.
    #[test]
    fn patch_accepts_plain_json_arrays() -> Result<(), serde_json::Error> {
        let patch: ProjectPatch =
            serde_json::from_str(r#"{"tags":["vehicle"],"collaborator_ids":["acc-2"]}"#)?;
        assert_eq!(patch.tags, Some(vec!["vehicle".to_owned()]));
        assert_eq!(patch.collaborator_ids, Some(vec!["acc-2".to_owned()]));
        assert!(patch.title.is_none());
        Ok(())
    }

    #[test]
    fn patch_omits_absent_fields() -> Result<(), serde_json::Error> {
        let patch = ProjectPatch {
            title: Some("New".to_owned()),
            ..ProjectPatch::default()
        };
        let json = serde_json::to_string(&patch)?;
        assert_eq!(json, r#"{"title":"New"}"#);
        Ok(())
    }

    #[test]
    fn mode_maps_to_the_stored_draft_flag() {
        assert_eq!(ProjectMode::from_draft(0), ProjectMode::Published);
        assert_eq!(ProjectMode::from_draft(1), ProjectMode::Draft);
        assert_eq!(ProjectMode::Draft.draft_flag(), 1);
        assert_eq!(ProjectMode::Published.draft_flag(), 0);
        assert!(ProjectMode::Draft.is_draft());
        assert!(!ProjectMode::Published.is_draft());

        let project = sample_project();
        assert_eq!(project.mode(), ProjectMode::Published);
        assert!(!project.is_draft());
    }

    #[test]
    fn mode_labels_read_as_draft_and_published() {
        assert_eq!(ProjectMode::Draft.display_name(), "Draft");
        assert_eq!(ProjectMode::Published.display_name(), "Published");
    }
}
