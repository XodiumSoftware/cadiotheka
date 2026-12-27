//! Slice of app state for the user-created tag catalog.
//!
//! The catalog loads once per session and is shared by the project cards, the
//! project modal, and the tag picker. Creating a tag inserts the returned row,
//! so every open view sees it without a refetch.

use std::collections::HashMap;

use crate::data::tag::Tag;

/// Tags fetched from the backend, keyed by wire id.
#[derive(Debug, Default)]
pub(crate) struct Tags {
    /// Every tag in the order the backend returned it.
    items: Vec<Tag>,
    /// Position of each id in `items`.
    index: HashMap<String, usize>,
    /// Whether a fetch is in flight.
    loading: bool,
    /// Whether a fetch has completed successfully.
    loaded: bool,
}

impl Tags {
    /// Every loaded tag.
    #[must_use]
    pub(crate) fn all(&self) -> &[Tag] {
        &self.items
    }

    /// Whether a fetch is in flight.
    #[must_use]
    pub(crate) fn is_loading(&self) -> bool {
        self.loading
    }

    /// Whether the catalog has loaded successfully at least once.
    #[must_use]
    pub(crate) fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// Starts a fetch, clearing the previous failure.
    pub(crate) fn begin_loading(&mut self) {
        self.loading = true;
    }

    /// Replaces the catalog after a successful fetch.
    pub(crate) fn set(&mut self, tags: Vec<Tag>) {
        self.items = tags;
        self.loading = false;
        self.loaded = true;
        self.reindex();
    }

    /// Records a fetch failure, allowing a later retry.
    pub(crate) fn finish(&mut self) {
        self.loading = false;
        self.loaded = false;
    }

    /// Adds a tag returned by the creation endpoint, replacing a duplicate id.
    pub(crate) fn insert(&mut self, tag: Tag) {
        if let Some(index) = self.index.get(&tag.id).copied() {
            self.items[index] = tag;
            return;
        }
        self.items.push(tag);
        self.items.sort_by_key(|tag| tag.label.to_lowercase());
        self.reindex();
    }

    /// Rebuilds the id index after the item list is replaced.
    fn reindex(&mut self) {
        self.index.clear();
        for (index, tag) in self.items.iter().enumerate() {
            self.index.insert(tag.id.clone(), index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(id: &str, label: &str) -> Tag {
        Tag::new(id, label, 0x001d_4ed8)
    }

    #[test]
    fn starts_empty_and_idle() {
        let tags = Tags::default();
        assert_eq!(tags.all(), []);
        assert!(!tags.is_loading());
        assert!(!tags.is_loaded());
    }

    #[test]
    fn setting_a_catalog_replaces_the_items() {
        let mut tags = Tags::default();
        tags.begin_loading();
        tags.set(vec![tag("vehicle", "Vehicle"), tag("art", "Art")]);

        assert!(tags.is_loaded());
        assert!(!tags.is_loading());
        assert_eq!(tags.all()[1].label, "Art");
    }

    #[test]
    fn inserting_a_new_tag_keeps_the_catalog_sorted() {
        let mut tags = Tags::default();
        tags.set(vec![tag("vehicle", "Vehicle")]);

        tags.insert(tag("art", "Art"));

        assert_eq!(tags.all().len(), 2);
        assert_eq!(tags.all()[0].id, "art");
        assert_eq!(tags.all()[1].id, "vehicle");
    }

    #[test]
    fn inserting_a_known_id_replaces_it() {
        let mut tags = Tags::default();
        tags.set(vec![tag("vehicle", "Vehicle")]);

        tags.insert(Tag::new("vehicle", "Cars", 0x00c2_410c));

        assert_eq!(tags.all().len(), 1);
        assert_eq!(tags.all()[0].label, "Cars");
    }

    #[test]
    fn a_failed_fetch_can_be_retried() {
        let mut tags = Tags::default();
        tags.begin_loading();
        tags.finish();

        assert!(!tags.is_loading());
        assert!(!tags.is_loaded());
    }
}
