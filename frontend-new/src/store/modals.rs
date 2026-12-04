//! Slice of app state for the modals.
//!
//! The Leptos app kept four independent `open` flags. They are collapsed into
//! one enum here so "at most one modal is open" is a property of the type
//! rather than something each call site has to remember.

use crate::data::account::Account;

/// Which modal, if any, is on screen.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) enum Modal {
    /// No modal is showing.
    #[default]
    None,
    /// Sign in with an identity provider.
    Login,
    /// Another account's profile.
    Profile {
        /// Account being shown, or `None` while it loads.
        account: Option<Account>,
    },
    /// Create a new project.
    AddProject,
    /// A project's details, opened from its card.
    Project {
        /// Id of the project being shown.
        project_id: String,
    },
}

/// The currently open modal.
#[derive(Debug, Default)]
pub(crate) struct Modals {
    /// Active modal, [`Modal::None`] when everything is closed.
    active: Modal,
}

impl Modals {
    /// The active modal.
    #[must_use]
    pub(crate) fn active(&self) -> &Modal {
        &self.active
    }

    /// Whether any modal is open.
    #[must_use]
    pub(crate) fn is_open(&self) -> bool {
        !matches!(self.active, Modal::None)
    }

    /// Opens `modal`, closing whatever was open.
    pub(crate) fn open(&mut self, modal: Modal) {
        self.active = modal;
    }

    /// Closes the active modal.
    pub(crate) fn close(&mut self) {
        self.active = Modal::None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_closed() {
        let modals = Modals::default();
        assert!(!modals.is_open());
        assert_eq!(modals.active(), &Modal::None);
    }

    #[test]
    fn opening_one_replaces_the_last() {
        let mut modals = Modals::default();
        modals.open(Modal::Login);
        assert_eq!(modals.active(), &Modal::Login);

        modals.open(Modal::AddProject);
        assert_eq!(
            modals.active(),
            &Modal::AddProject,
            "only one modal can be open at a time"
        );
    }

    #[test]
    fn closing_returns_to_none() {
        let mut modals = Modals::default();
        modals.open(Modal::Project {
            project_id: "p1".to_owned(),
        });
        assert!(modals.is_open());

        modals.close();
        assert!(!modals.is_open());
    }
}
