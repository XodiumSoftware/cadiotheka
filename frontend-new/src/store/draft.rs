//! Draft state for the create-project form.
//!
//! The Leptos form kept its title, description, tags, and errors in component
//! signals. Here the field values live in `InputState` entities owned by the
//! root view, and this slice holds only what those entities do not cover: the
//! field errors, whether a submit is in flight, the last transport error, and
//! the chosen tags.

/// Longest title accepted by the form, mirroring [`shared::validation`].
pub(crate) const MAX_TITLE_LENGTH: usize = 100;

/// Longest description accepted by the form, mirroring [`shared::validation`].
pub(crate) const MAX_DESCRIPTION_LENGTH: usize = 5_000;

/// A selectable tag: its stable wire id and the label shown on the chip.
#[derive(Debug, Clone)]
pub(crate) struct SelectedTag {
    /// Stable wire id stored on the project row.
    pub(crate) id: String,
    /// User-facing label.
    pub(crate) label: String,
}

/// Per-field messages shown under the form's controls.
#[derive(Debug, Default, Clone)]
pub(crate) struct FormErrors {
    /// Message for the title field.
    pub(crate) title: Option<String>,
    /// Message for the description field.
    pub(crate) description: Option<String>,
    /// Message for the tag picker.
    pub(crate) tags: Option<String>,
}

impl FormErrors {
    /// Whether every field is currently valid.
    pub(crate) fn is_empty(&self) -> bool {
        self.title.is_none() && self.description.is_none() && self.tags.is_none()
    }

    /// Drops every message, as when the form is reopened.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }
}

/// Everything the form tracks outside its input entities.
#[derive(Debug, Default)]
pub(crate) struct ProjectDraft {
    /// Wire ids of the selected tags, in click order.
    pub(crate) selected_tags: Vec<String>,
    /// Field messages, from the client or the backend.
    pub(crate) errors: FormErrors,
    /// Whether a create request is on the wire.
    pub(crate) submitting: bool,
    /// Last transport or unexpected-error message, shown above the buttons.
    pub(crate) submit_error: Option<String>,
}

impl ProjectDraft {
    /// Clears every field so a reopened modal starts blank.
    pub(crate) fn reset(&mut self) {
        self.selected_tags.clear();
        self.errors.clear();
        self.submitting = false;
        self.submit_error = None;
    }

    /// Adds `id` to the selection, or removes it when already chosen.
    pub(crate) fn toggle_tag(&mut self, id: String) {
        if let Some(position) = self.selected_tags.iter().position(|tag| *tag == id) {
            self.selected_tags.remove(position);
        } else {
            self.selected_tags.push(id);
        }
        self.errors.tags = None;
    }

    /// Checks the required fields, filling `errors` and reporting validity.
    ///
    /// Both fields are mandatory, matching the Leptos form; tags stay optional.
    pub(crate) fn validate(&mut self, title: &str, description: &str) -> bool {
        let mut errors = FormErrors::default();
        let title = title.trim();
        if title.is_empty() {
            errors.title = Some("A project title is required.".to_owned());
        } else if title.chars().count() > MAX_TITLE_LENGTH {
            errors.title = Some(format!(
                "Title must be {MAX_TITLE_LENGTH} characters or fewer"
            ));
        }

        let description = description.trim();
        if description.is_empty() {
            errors.description = Some("A project description is required.".to_owned());
        } else if description.chars().count() > MAX_DESCRIPTION_LENGTH {
            errors.description = Some(format!(
                "Description must be {MAX_DESCRIPTION_LENGTH} characters or fewer"
            ));
        }

        let valid = errors.is_empty();
        self.errors = errors;
        valid
    }

    /// Whether the form currently has no blocking message.
    pub(crate) fn is_submittable(&self) -> bool {
        self.errors.is_empty() && self.submit_error.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_empty_and_valid() {
        let draft = ProjectDraft::default();
        assert_eq!(draft.selected_tags.len(), 0);
        assert!(draft.errors.is_empty());
        assert!(!draft.submitting);
        assert!(draft.submit_error.is_none());
    }

    #[test]
    fn toggling_a_tag_adds_then_removes_it() {
        let mut draft = ProjectDraft::default();
        draft.toggle_tag("parametric".to_owned());
        assert_eq!(draft.selected_tags, vec!["parametric".to_owned()]);

        draft.toggle_tag("parametric".to_owned());
        assert_eq!(draft.selected_tags.len(), 0);
    }

    #[test]
    fn blank_fields_fail_validation() {
        let mut draft = ProjectDraft::default();
        assert!(!draft.validate("   ", ""));
        assert!(draft.errors.title.is_some());
        assert!(draft.errors.description.is_some());
    }

    #[test]
    fn filled_fields_pass_validation() {
        let mut draft = ProjectDraft::default();
        assert!(draft.validate("Screw", "A parametric screw."));
        assert!(draft.errors.is_empty());
    }

    #[test]
    fn overlong_title_is_reported() {
        let mut draft = ProjectDraft::default();
        let title = "a".repeat(MAX_TITLE_LENGTH + 1);
        assert!(!draft.validate(&title, "Fine description."));
        assert!(draft.errors.title.is_some());
        assert!(draft.errors.description.is_none());
    }

    #[test]
    fn reset_clears_every_slot() {
        let mut draft = ProjectDraft::default();
        draft.toggle_tag("art".to_owned());
        draft.submitting = true;
        draft.submit_error = Some("boom".to_owned());
        draft.validate("", "");

        draft.reset();
        assert_eq!(draft.selected_tags.len(), 0);
        assert!(draft.errors.is_empty());
        assert!(!draft.submitting);
        assert!(draft.submit_error.is_none());
    }
}
