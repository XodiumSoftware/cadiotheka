//! Slice of app state for the search query.

/// The search box contents.
#[derive(Debug, Default)]
pub(crate) struct Search {
    /// Raw query text as typed, including any `#tag` or `@directive` syntax.
    query: String,
}

impl Search {
    /// The raw query text.
    #[must_use]
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// Whether the query is empty.
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.query.is_empty()
    }

    /// Replaces the query text.
    pub(crate) fn set(&mut self, query: impl Into<String>) {
        self.query = query.into();
    }

    /// Clears the query.
    #[allow(dead_code)]
    pub(crate) fn clear(&mut self) {
        self.query.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_empty() {
        let search = Search::default();
        assert!(search.is_empty());
        assert_eq!(search.query(), "");
    }

    #[test]
    fn set_and_clear_round_trip() {
        let mut search = Search::default();
        search.set("screw #parametric");
        assert!(!search.is_empty());
        assert_eq!(search.query(), "screw #parametric");

        search.clear();
        assert!(search.is_empty());
    }
}
