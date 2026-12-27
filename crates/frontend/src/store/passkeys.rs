//! Slice of app state for the signed-in account's passkeys.
//!
//! The profile modal shows them beside the linked providers, and removing one
//! has to repaint that list, so the rows live here rather than in the modal.

use crate::data::passkey_api::PasskeyInfo;

/// The passkeys the signed-in account has registered.
#[derive(Debug, Default)]
pub(crate) struct Passkeys {
    /// Every passkey, oldest first, as the backend lists them.
    rows: Vec<PasskeyInfo>,
    /// Whether a fetch is in flight.
    loading: bool,
}

impl Passkeys {
    /// The registered passkeys.
    #[must_use]
    pub(crate) fn all(&self) -> &[PasskeyInfo] {
        &self.rows
    }

    /// Whether a fetch is in flight.
    #[must_use]
    pub(crate) fn is_loading(&self) -> bool {
        self.loading
    }

    /// Marks a fetch as started.
    pub(crate) fn begin_loading(&mut self) {
        self.loading = true;
    }

    /// Stores a fresh list, ending any load.
    pub(crate) fn finish_loading(&mut self, rows: Vec<PasskeyInfo>) {
        self.rows = rows;
        self.loading = false;
    }

    /// Fails a load, keeping whatever was already listed.
    pub(crate) fn abandon(&mut self) {
        self.loading = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passkey(id: &str) -> PasskeyInfo {
        PasskeyInfo {
            id: id.to_owned(),
            name: "Device".to_owned(),
            created_at: "2026-10-13T08:51:00Z".to_owned(),
            last_used_at: None,
        }
    }

    #[test]
    fn starts_empty() {
        let passkeys = Passkeys::default();
        assert_eq!(passkeys.all().len(), 0);
        assert!(!passkeys.is_loading());
    }

    #[test]
    fn loading_stores_the_list_and_ends() {
        let mut passkeys = Passkeys::default();
        passkeys.begin_loading();
        assert!(passkeys.is_loading());
        passkeys.finish_loading(vec![passkey("pk-1")]);
        assert!(!passkeys.is_loading());
        assert_eq!(passkeys.all(), &[passkey("pk-1")]);
    }

    #[test]
    fn abandoning_keeps_the_previous_list() {
        let mut passkeys = Passkeys::default();
        passkeys.finish_loading(vec![passkey("pk-1")]);
        passkeys.begin_loading();
        passkeys.abandon();
        assert!(!passkeys.is_loading());
        assert_eq!(passkeys.all().len(), 1);
    }
}
