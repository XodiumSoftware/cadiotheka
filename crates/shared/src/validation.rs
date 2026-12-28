//! Shared validation rules used by the frontend and backend.
//!
//! The backend is authoritative, but the frontend runs the same checks for
//! early feedback, so the limits, the rejection messages, and the counting
//! rule live here to keep both sides in agreement.
//!
//! User-facing text length limits are measured in **characters** (Unicode scalar
//! values), not bytes: the limits are meant to bound what a user types, and a
//! byte-based check would reject an otherwise valid title early on any non-ASCII
//! text. The machine-written viewer-preferences blob has a separate byte limit.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::tags::{MAX_TAG_NAME_LENGTH, MAX_TAGS_PER_PROJECT, is_valid_tag_id};

/// Maximum allowed length for a project title, in characters.
pub const MAX_TITLE_LENGTH: usize = 100;
/// Maximum allowed length for a passkey's user-assigned display name.
pub const MAX_PASSKEY_NAME_LENGTH: usize = 64;
/// Maximum length for a user-written bio, in characters.
///
/// Matches GitHub's profile bio limit, which users compare against.
pub const MAX_BIO_LENGTH: usize = 160;
/// Maximum number of credited collaborators a project may list.
pub const MAX_COLLABORATORS: usize = 50;
/// Maximum allowed size for an uploaded project IFC model, in bytes.
pub const MAX_IFC_SIZE_BYTES: usize = 25 * 1024 * 1024; // 25 MiB
/// Extension every IFC model filename must keep, lowercase.
pub const IFC_EXTENSION: &str = ".ifc";
/// Maximum allowed length for a version's filename, including its extension.
pub const MAX_IFC_FILENAME_LENGTH: usize = 100;
/// Maximum allowed length for a version's number, in characters.
pub const MAX_VERSION_LENGTH: usize = 32;
/// Maximum size for the stored `viewer_preferences` JSON blob, in bytes.
///
/// This is machine-written JSON rather than user-facing text, so it is bounded
/// by encoded size instead of character count.
pub const MAX_VIEWER_PREFERENCES_BYTES: usize = 4_096;

/// Returns the number of characters in `text`.
///
/// This is the unit for the user-facing text limits in this module, so
/// client-side counters, `<input maxlength>` attributes, and server-side
/// checks all agree.
#[must_use]
pub fn char_count(text: &str) -> usize {
    text.chars().count()
}

/// Returns `true` when `text` exceeds `limit` characters.
#[must_use]
pub fn exceeds(text: &str, limit: usize) -> bool {
    char_count(text) > limit
}

/// Splits an IFC model filename into the part the user may edit and its
/// extension.
///
/// The extension is everything from the last dot of the final path segment, so
/// a name that merely starts with a dot (`..ifc`) is treated as a stem with no
/// extension rather than as a hidden file whose whole name is an extension.
#[must_use]
pub fn split_ifc_filename(filename: &str) -> (&str, &str) {
    let segment_start = filename.rfind('/').map_or(0, |index| index + 1);
    match filename[segment_start..].rfind('.') {
        Some(dot) if dot > 0 => {
            let dot = segment_start + dot;
            filename.split_at(dot)
        }
        _ => (filename, ""),
    }
}

/// Returns the filename to store for an IFC version whose editable stem is
/// `stem`.
///
/// The extension is always the canonical [`IFC_EXTENSION`] in lowercase, so a
/// rename cannot turn the model into a file the viewer will not load. A stem
/// that leaves nothing but separators, dots and spaces falls back to
/// `fallback`, which keeps a row from losing its name entirely.
#[must_use]
pub fn ifc_filename(stem: &str, fallback: &str) -> String {
    let stem = stem.trim();
    let usable = !stem.is_empty()
        && !stem
            .chars()
            .all(|character| matches!(character, '.' | '/' | '\\' | ' '));
    let stem = if usable { stem } else { fallback.trim() };
    format!("{stem}{IFC_EXTENSION}")
}

/// Returns the rejection message for an IFC version filename, or `None` when it
/// is acceptable.
///
/// A stored filename is also the download name, so this rejects anything a
/// browser could read as a path or a hidden file instead of a plain model name.
#[must_use]
pub fn ifc_filename_error(filename: &str) -> Option<String> {
    if !filename.to_lowercase().ends_with(IFC_EXTENSION) {
        return Some(format!("IFC filename must end in {IFC_EXTENSION}"));
    }
    if exceeds(filename, MAX_IFC_FILENAME_LENGTH) {
        return Some(format!(
            "IFC filename must be {MAX_IFC_FILENAME_LENGTH} characters or fewer"
        ));
    }
    if filename.starts_with('.') {
        return Some("IFC filename cannot start with a dot".to_owned());
    }
    if filename
        .chars()
        .any(|character| character.is_control() || matches!(character, '/' | '\\' | ':'))
    {
        return Some("IFC filename cannot contain slashes or colons".to_owned());
    }
    if split_ifc_filename(filename).0.is_empty() {
        return Some("IFC filename needs a name".to_owned());
    }
    None
}

/// Returns the rejection message for a version number, or `None` when it is
/// acceptable.
///
/// A number is free-form text such as `1.0.0` or `2.1`, shown prefixed with `v`.
/// It must be non-empty and printable, without control characters that would
/// break the row it renders in.
#[must_use]
pub fn version_label_error(version: &str) -> Option<String> {
    if version.trim().is_empty() {
        return Some("Version needs a number".to_owned());
    }
    if exceeds(version, MAX_VERSION_LENGTH) {
        return Some(format!(
            "Version must be {MAX_VERSION_LENGTH} characters or fewer"
        ));
    }
    if version.chars().any(char::is_control) {
        return Some("Version cannot contain control characters".to_owned());
    }
    None
}

/// Message returned when a project title exceeds [`MAX_TITLE_LENGTH`].
#[must_use]
pub fn title_too_long_message() -> String {
    format!("Title must be {MAX_TITLE_LENGTH} characters or fewer")
}

/// Message returned when a project lists more than [`MAX_COLLABORATORS`].
#[must_use]
pub fn too_many_collaborators_message() -> String {
    format!("A project can have at most {MAX_COLLABORATORS} collaborators")
}

/// Message returned when a project carries more than [`MAX_TAGS_PER_PROJECT`].
#[must_use]
pub fn too_many_tags_message() -> String {
    format!("A project can have at most {MAX_TAGS_PER_PROJECT} tags")
}

/// Message returned when a project carries a tag id that is not canonical.
#[must_use]
pub fn invalid_tag_message() -> &'static str {
    "One or more selected tags are not valid"
}

/// Message returned when a project carries a tag id the server does not know.
#[must_use]
pub fn unknown_tag_message() -> &'static str {
    "One or more selected tags are no longer available"
}

/// Message returned when a new tag's label cannot become a tag id.
#[must_use]
pub fn tag_name_message() -> String {
    format!(
        "Tag names need at least one letter or number and at most {MAX_TAG_NAME_LENGTH} characters"
    )
}

/// Message returned when a bio exceeds [`MAX_BIO_LENGTH`].
#[must_use]
pub fn bio_too_long_message() -> String {
    format!("Bio must be {MAX_BIO_LENGTH} characters or fewer")
}

/// Message returned when viewer preferences exceed
/// [`MAX_VIEWER_PREFERENCES_BYTES`].
#[must_use]
pub fn viewer_preferences_too_large_message() -> String {
    format!("Viewer preferences must be {MAX_VIEWER_PREFERENCES_BYTES} bytes or fewer")
}

/// The client-editable fields of a project, as far as validation is concerned.
///
/// Both the create and patch endpoints validate through this shape, so a field
/// added to one payload cannot silently skip the shared rules.
#[derive(Debug, Clone, Copy)]
pub struct ProjectFields<'a> {
    /// Project title.
    pub title: Option<&'a str>,
    /// Account ids of credited collaborators.
    pub collaborator_ids: Option<&'a [String]>,
    /// Wire ids of the tags categorizing the project.
    pub tags: Option<&'a [String]>,
}

impl<'a> ProjectFields<'a> {
    /// Returns the fields present in a create payload.
    #[must_use]
    pub const fn new(title: &'a str, collaborator_ids: &'a [String], tags: &'a [String]) -> Self {
        Self {
            title: Some(title),
            collaborator_ids: Some(collaborator_ids),
            tags: Some(tags),
        }
    }
}

/// Validates project fields, returning one message per invalid field.
///
/// Only fields that are present are checked, which lets the patch endpoint
/// validate just the values a request actually changes. An empty `errors` map
/// means every provided field is acceptable.
///
/// Field names in the result match the JSON keys the frontend submits, so a
/// client can map each message onto the input that produced it.
#[must_use]
pub fn validate_project_fields(fields: ProjectFields<'_>) -> ValidationErrorResponse {
    let mut errors = HashMap::new();
    if fields
        .title
        .is_some_and(|title| exceeds(title, MAX_TITLE_LENGTH))
    {
        errors.insert("title".to_owned(), title_too_long_message());
    }
    if let Some(collaborator_ids) = fields.collaborator_ids
        && collaborator_ids.len() > MAX_COLLABORATORS
    {
        errors.insert(
            "collaborator_ids".to_owned(),
            too_many_collaborators_message(),
        );
    }
    if let Some(tags) = fields.tags {
        if tags.len() > MAX_TAGS_PER_PROJECT {
            errors.insert("tags".to_owned(), too_many_tags_message());
        } else if tags.iter().any(|id| !is_valid_tag_id(id)) {
            errors.insert("tags".to_owned(), invalid_tag_message().to_owned());
        }
    }
    ValidationErrorResponse::new(errors)
}

/// Body returned by the backend when field validation fails.
///
/// Mirrors the `{ "errors": { field: message } }` shape the frontend parses,
/// so both sides can share one definition of the contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationErrorResponse {
    /// One message per invalid field, keyed by field name.
    pub errors: HashMap<String, String>,
}

impl ValidationErrorResponse {
    /// Wraps a map of field errors.
    #[must_use]
    pub const fn new(errors: HashMap<String, String>) -> Self {
        Self { errors }
    }

    /// Returns `true` when no field failed validation.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_report_the_actual_limits() {
        assert_eq!(
            title_too_long_message(),
            "Title must be 100 characters or fewer"
        );
        assert_eq!(
            bio_too_long_message(),
            "Bio must be 160 characters or fewer"
        );
        assert_eq!(
            viewer_preferences_too_large_message(),
            "Viewer preferences must be 4096 bytes or fewer"
        );
    }

    /// The bio limit counts characters, so a non-ASCII bio of the same visual
    /// length is not rejected for its byte size.
    #[test]
    fn non_ascii_bios_are_measured_in_characters() {
        let bio = "é".repeat(MAX_BIO_LENGTH);
        assert!(bio.len() > MAX_BIO_LENGTH, "the byte length is larger");
        assert!(!exceeds(&bio, MAX_BIO_LENGTH));
        assert!(exceeds(&"é".repeat(MAX_BIO_LENGTH + 1), MAX_BIO_LENGTH));
    }

    #[test]
    fn char_count_counts_scalar_values_not_bytes() {
        assert_eq!(char_count("abc"), 3);
        assert_eq!(char_count("é"), 1);
        assert_eq!("é".len(), 2, "the byte length is larger");
        assert_eq!(char_count("模型"), 2);
        assert_eq!(char_count("👷‍♀️"), 4);
    }

    #[test]
    fn non_ascii_titles_within_the_limit_are_accepted() {
        let title = "ü".repeat(MAX_TITLE_LENGTH);
        assert!(!exceeds(&title, MAX_TITLE_LENGTH));
        assert!(title.len() > MAX_TITLE_LENGTH, "the byte length is larger");
    }

    #[test]
    fn a_title_over_the_character_limit_is_rejected() {
        let title = "ü".repeat(MAX_TITLE_LENGTH + 1);
        let errors = validate_project_fields(ProjectFields::new(&title, &[], &[]));
        assert_eq!(errors.errors.get("title"), Some(&title_too_long_message()));
    }

    #[test]
    fn valid_fields_produce_no_errors() {
        let errors = validate_project_fields(ProjectFields::new("Bike", &[], &[]));
        assert!(errors.is_empty());
    }

    #[test]
    fn absent_fields_are_not_validated() {
        let errors = validate_project_fields(ProjectFields {
            title: None,
            collaborator_ids: None,
            tags: None,
        });
        assert!(errors.is_empty());
    }

    #[test]
    fn too_many_collaborators_are_rejected() {
        let collaborators = vec!["acc".to_owned(); MAX_COLLABORATORS + 1];
        let errors = validate_project_fields(ProjectFields::new("Bike", &collaborators, &[]));
        assert_eq!(
            errors.errors.get("collaborator_ids"),
            Some(&too_many_collaborators_message())
        );
    }

    #[test]
    fn the_collaborator_limit_itself_is_accepted() {
        let collaborators = vec!["acc".to_owned(); MAX_COLLABORATORS];
        let errors = validate_project_fields(ProjectFields::new("Bike", &collaborators, &[]));
        assert!(errors.is_empty());
    }

    #[test]
    fn invalid_tag_ids_are_rejected() {
        for id in ["Retired Tag", "retired-tag", "_retired", ""] {
            let tags = vec![id.to_owned()];
            let errors = validate_project_fields(ProjectFields::new("Bike", &[], &tags));
            assert_eq!(
                errors.errors.get("tags"),
                Some(&invalid_tag_message().to_owned()),
                "{id}"
            );
        }
    }

    #[test]
    fn canonical_tag_ids_are_accepted() {
        let tags = vec!["vehicle".to_owned(), "3d_model".to_owned()];
        let errors = validate_project_fields(ProjectFields::new("Bike", &[], &tags));
        assert!(errors.is_empty());
    }

    #[test]
    fn too_many_tags_are_rejected() {
        let tags = vec!["vehicle".to_owned(); MAX_TAGS_PER_PROJECT + 1];
        let errors = validate_project_fields(ProjectFields::new("Bike", &[], &tags));
        assert_eq!(errors.errors.get("tags"), Some(&too_many_tags_message()));
    }

    #[test]
    fn the_tag_limit_itself_is_accepted() {
        let tags = vec!["vehicle".to_owned(); MAX_TAGS_PER_PROJECT];
        let errors = validate_project_fields(ProjectFields::new("Bike", &[], &tags));
        assert!(errors.is_empty());
    }

    #[test]
    fn error_response_roundtrips_through_json() -> Result<(), serde_json::Error> {
        let mut errors = HashMap::new();
        errors.insert("title".to_owned(), title_too_long_message());
        let response = ValidationErrorResponse::new(errors);
        let json = serde_json::to_string(&response)?;
        assert!(json.starts_with(r#"{"errors":{"title":"#));
        let decoded: ValidationErrorResponse = serde_json::from_str(&json)?;
        assert_eq!(decoded, response);
        Ok(())
    }

    #[test]
    fn an_ifc_filename_splits_into_stem_and_extension() {
        assert_eq!(split_ifc_filename("tower.ifc"), ("tower", ".ifc"));
        assert_eq!(split_ifc_filename("Tower.IFC"), ("Tower", ".IFC"));
        assert_eq!(split_ifc_filename("v1.2.3.ifc"), ("v1.2.3", ".ifc"));
    }

    #[test]
    fn a_leading_dot_is_part_of_the_stem_not_the_extension() {
        assert_eq!(split_ifc_filename(".ifc"), (".ifc", ""));
        assert_eq!(split_ifc_filename(".hidden.ifc"), (".hidden", ".ifc"));
    }

    #[test]
    fn a_filename_without_a_dot_has_no_extension() {
        assert_eq!(split_ifc_filename("tower"), ("tower", ""));
    }

    #[test]
    fn renaming_canonicalizes_the_extension_and_trims_the_stem() {
        assert_eq!(ifc_filename("  tower ", "old"), "tower.ifc");
        assert_eq!(ifc_filename("tower.IFC", "old"), "tower.IFC.ifc");
    }

    #[test]
    fn an_empty_stem_keeps_the_previous_name() {
        assert_eq!(ifc_filename("", "old.ifc"), "old.ifc.ifc");
        assert_eq!(ifc_filename("   ", "old"), "old.ifc");
        assert_eq!(ifc_filename("..", "old"), "old.ifc");
    }

    #[test]
    fn a_plain_ifc_filename_is_accepted() {
        assert_eq!(ifc_filename_error("tower.ifc"), None);
        assert_eq!(ifc_filename_error("Tower Model.IFC"), None);
    }

    #[test]
    fn a_filename_without_the_extension_is_rejected() {
        assert!(ifc_filename_error("tower.glb").is_some());
        assert!(ifc_filename_error("tower").is_some());
        assert!(ifc_filename_error(".ifc").is_some());
    }

    #[test]
    fn path_characters_are_rejected() {
        assert!(ifc_filename_error("../tower.ifc").is_some());
        assert!(ifc_filename_error("a\\b.ifc").is_some());
        assert!(ifc_filename_error("C:tower.ifc").is_some());
    }

    #[test]
    fn an_over_long_filename_is_rejected() {
        let long = format!("{}.ifc", "a".repeat(MAX_IFC_FILENAME_LENGTH));
        assert!(ifc_filename_error(&long).is_some());
    }

    #[test]
    fn a_plain_version_number_is_accepted() {
        assert_eq!(version_label_error("1.0.0"), None);
        assert_eq!(version_label_error("v2.1"), None);
    }

    #[test]
    fn an_empty_or_control_character_version_is_rejected() {
        assert!(version_label_error("   ").is_some());
        assert!(version_label_error("1.0\u{0}").is_some());
    }

    #[test]
    fn an_over_long_version_is_rejected() {
        let long = "1".repeat(MAX_VERSION_LENGTH + 1);
        assert!(version_label_error(&long).is_some());
    }
}
