//! Slice of app state for the signed-in account's linked OAuth providers.
//!
//! The profile modal's LINK tiles read from here, and linking or unlinking one
//! refreshes the list, so it lives beside the passkeys rather than in the modal.

/// The OAuth providers linked to the signed-in account.
#[derive(Debug, Default)]
pub(crate) struct LinkedProviders {
    /// Wire ids of the linked providers, oldest first.
    providers: Vec<String>,
    /// Whether a fetch is in flight.
    loading: bool,
}

impl LinkedProviders {
    /// The linked providers, as wire ids.
    #[must_use]
    pub(crate) fn all(&self) -> &[String] {
        &self.providers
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
    pub(crate) fn finish_loading(&mut self, providers: Vec<String>) {
        self.providers = providers;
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

    #[test]
    fn starts_empty() {
        let linked = LinkedProviders::default();
        assert_eq!(linked.all(), Vec::<String>::new());
        assert!(!linked.is_loading());
    }

    #[test]
    fn loading_stores_the_list_and_ends() {
        let mut linked = LinkedProviders::default();
        linked.begin_loading();
        assert!(linked.is_loading());
        linked.finish_loading(vec!["github".to_owned(), "google".to_owned()]);
        assert!(!linked.is_loading());
        assert_eq!(linked.all(), &["github".to_owned(), "google".to_owned()]);
    }

    #[test]
    fn abandoning_keeps_the_previous_list() {
        let mut linked = LinkedProviders::default();
        linked.finish_loading(vec!["github".to_owned()]);
        linked.begin_loading();
        linked.abandon();
        assert!(!linked.is_loading());
        assert_eq!(linked.all(), &["github".to_owned()]);
    }
}
