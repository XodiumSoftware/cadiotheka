//! Project wire types.
//!
//! The types come straight from [`shared::projects`]; the frontend and backend
//! compile the same definitions, so the wire format cannot drift.

pub(crate) use shared::projects::{Project, ProjectMode, ProjectVersion};

/// The label a version shows for its number, prefixed with `v` when the
/// stored string lacks one.
#[must_use]
pub(crate) fn version_label(version: &ProjectVersion) -> String {
    if version.version.is_empty() {
        "—".to_owned()
    } else if version.version.starts_with('v') {
        version.version.clone()
    } else {
        format!("v{}", version.version)
    }
}

/// Returns [`timestamp`](Project::timestamp) as a date, falling back to the
/// Unix epoch when the row carries a malformed value.
#[must_use]
pub(crate) fn timestamp_parsed(project: &Project) -> time::OffsetDateTime {
    crate::utils::parse_rfc3339(&project.timestamp)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row as the backend serializes it, checking the shared definition still
    /// decodes the listing shape the frontend fetches.
    #[test]
    fn decodes_a_listing_row_from_the_backend() -> Result<(), serde_json::Error> {
        let json = r#"{
            "id": "3f0c4a52-0f6e-4c7e-9d38-6f3f1f6f3a11",
            "title": "Parametric Screw",
            "author": "ZenFlow",
            "author_id": "8a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d",
            "author_username": "zenflow",
            "collaborator_ids": "[]",
            "tags": "[\"parametric\",\"3d_model\"]",
            "downloads": 1200,
            "favorites": "[]",
            "timestamp": "2024-01-15T12:00:00Z"
        }"#;
        let project: Project = serde_json::from_str(json)?;
        assert_eq!(project.title, "Parametric Screw");
        assert_eq!(project.tags, vec!["parametric", "3d_model"]);
        assert_eq!(project.versions, Vec::<ProjectVersion>::new());
        Ok(())
    }

    /// Builds a version carrying only the fields [`version_label`] reads.
    fn version(number: &str) -> ProjectVersion {
        ProjectVersion {
            id: "v1".to_owned(),
            project_id: "p1".to_owned(),
            filename: "a.ifc".to_owned(),
            ifc_key: String::new(),
            created_at: String::new(),
            file_size: 0,
            version: number.to_owned(),
            downloads: 0,
        }
    }

    #[test]
    fn version_label_prefixes_the_stored_number() {
        assert_eq!(version_label(&version("1.2.0")), "v1.2.0");
        assert_eq!(version_label(&version("v1.2.0")), "v1.2.0");
        assert_eq!(version_label(&version("")), "—");
    }

    #[test]
    fn timestamp_parsed_reads_the_wire_timestamp() -> Result<(), serde_json::Error> {
        let json = r#"{
            "id": "p1", "title": "T", "author": "A", "author_id": "a",
            "author_username": "a", "collaborator_ids": "[]", "tags": "[]",
            "downloads": 0, "favorites": "[]", "timestamp": "2024-01-15T12:00:00Z"
        }"#;
        let project: Project = serde_json::from_str(json)?;
        assert_eq!(timestamp_parsed(&project).year(), 2024);
        Ok(())
    }
}
