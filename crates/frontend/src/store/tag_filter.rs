//! Slice of app state for the tag filters applied to the project grid.
//!
//! Tags selected here narrow the listing together with the search query. The
//! backend treats repeated `tag` parameters as an AND: every selected tag must
//! be present, so this slice only needs to remember which ids are active.

/// The active tag filter ids, in the order they were first selected.
#[derive(Debug, Default)]
pub(crate) struct TagFilter {
    /// Selected tag wire ids, deduplicated.
    ids: Vec<String>,
}

impl TagFilter {
    /// The active tag ids, in selection order.
    #[must_use]
    pub(crate) fn ids(&self) -> &[String] {
        &self.ids
    }

    /// Whether no tag is selected.
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// Whether `id` is currently selected.
    #[must_use]
    pub(crate) fn contains(&self, id: &str) -> bool {
        self.ids.iter().any(|active| active == id)
    }

    /// Adds `id` when absent or removes it when present.
    pub(crate) fn toggle(&mut self, id: &str) {
        if let Some(position) = self.ids.iter().position(|active| active == id) {
            self.ids.remove(position);
        } else {
            self.ids.push(id.to_owned());
        }
    }

    /// Adds `id` when it is not already selected.
    pub(crate) fn insert(&mut self, id: &str) {
        if !self.contains(id) {
            self.ids.push(id.to_owned());
        }
    }

    /// Removes every selection.
    pub(crate) fn clear(&mut self) {
        self.ids.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_empty() {
        let filter = TagFilter::default();
        assert!(filter.is_empty());
        assert_eq!(filter.ids(), Vec::<String>::new());
    }

    #[test]
    fn toggling_adds_then_removes() {
        let mut filter = TagFilter::default();
        filter.toggle("vehicle");
        assert!(filter.contains("vehicle"));
        assert!(!filter.is_empty());

        filter.toggle("vehicle");
        assert!(!filter.contains("vehicle"));
        assert!(filter.is_empty());
    }

    #[test]
    fn inserts_are_deduplicated_and_ordered() {
        let mut filter = TagFilter::default();
        filter.insert("vehicle");
        filter.insert("art");
        filter.insert("vehicle");
        assert_eq!(filter.ids(), ["vehicle", "art"]);
    }

    #[test]
    fn clearing_removes_every_selection() {
        let mut filter = TagFilter::default();
        filter.insert("vehicle");
        filter.insert("art");

        filter.clear();
        assert!(filter.is_empty());
    }
}
