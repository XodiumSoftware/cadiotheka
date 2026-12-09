//! Slice of app state for accounts resolved by id.
//!
//! Projects carry collaborator ids but no names, and the profile modal needs a
//! full account, so both ask this cache. Entries load once and stay: a display
//! name changes rarely, and the modal only ever reads.

use std::collections::{HashMap, HashSet};

use crate::data::account_api::PublicAccount;

/// Accounts fetched so far, keyed by id.
#[derive(Debug, Default)]
pub(crate) struct Accounts {
    /// Every account resolved so far.
    loaded: HashMap<String, PublicAccount>,
    /// Ids with a request in flight, so a redraw does not re-ask.
    pending: HashSet<String>,
    /// Whether the full listing has already been requested for the picker.
    listing_requested: bool,
}

impl Accounts {
    /// The account for `id`, once it has loaded.
    #[must_use]
    pub(crate) fn get(&self, id: &str) -> Option<&PublicAccount> {
        self.loaded.get(id)
    }

    /// Every account resolved so far, in no particular order.
    pub(crate) fn all(&self) -> impl Iterator<Item = &PublicAccount> {
        self.loaded.values()
    }

    /// Ids worth requesting: the ones neither loaded nor already in flight.
    #[must_use]
    pub(crate) fn missing<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        ids.into_iter()
            .filter(|id| !self.loaded.contains_key(*id) && !self.pending.contains(*id))
            .map(str::to_owned)
            .collect()
    }

    /// Marks `ids` as requested.
    pub(crate) fn begin_loading(&mut self, ids: &[String]) {
        self.pending.extend(ids.iter().cloned());
    }

    /// Stores a resolved account, whether or not it was requested.
    pub(crate) fn insert(&mut self, account: PublicAccount) {
        self.pending.remove(&account.id);
        self.loaded.insert(account.id.clone(), account);
    }

    /// Stores several resolved accounts at once.
    pub(crate) fn insert_all(&mut self, accounts: impl IntoIterator<Item = PublicAccount>) {
        for account in accounts {
            self.insert(account);
        }
    }

    /// Gives up on `id`, so a later redraw may ask again.
    pub(crate) fn abandon(&mut self, id: &str) {
        self.pending.remove(id);
    }

    /// Whether the full account listing has been requested.
    #[must_use]
    pub(crate) fn is_listing_requested(&self) -> bool {
        self.listing_requested
    }

    /// Marks the full listing as requested.
    pub(crate) fn begin_listing(&mut self) {
        self.listing_requested = true;
    }

    /// Allows another attempt after the listing request failed.
    pub(crate) fn abandon_listing(&mut self) {
        self.listing_requested = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(id: &str) -> PublicAccount {
        PublicAccount {
            id: id.to_owned(),
            username: id.to_owned(),
            display_name: id.to_owned(),
            bio: String::new(),
            avatar_url: None,
            role: crate::data::account::Role::Creator,
            created_at: "2026-01-01T00:00:00Z".to_owned(),
        }
    }

    #[test]
    fn starts_empty() {
        let accounts = Accounts::default();
        assert!(accounts.get("acc-1").is_none());
        assert_eq!(accounts.missing(["acc-1"]), vec!["acc-1".to_owned()]);
    }

    #[test]
    fn loaded_ids_are_not_requested_again() {
        let mut accounts = Accounts::default();
        accounts.insert(account("acc-1"));
        assert_eq!(accounts.missing(["acc-1"]).len(), 0);
        assert_eq!(accounts.get("acc-1").map(|a| a.id.as_str()), Some("acc-1"));
    }

    #[test]
    fn pending_ids_are_not_requested_again() {
        let mut accounts = Accounts::default();
        accounts.begin_loading(&["acc-1".to_owned()]);
        assert_eq!(accounts.missing(["acc-1"]).len(), 0);
    }

    #[test]
    fn inserting_clears_the_pending_mark() {
        let mut accounts = Accounts::default();
        accounts.begin_loading(&["acc-1".to_owned()]);
        accounts.insert(account("acc-1"));
        assert_eq!(accounts.missing(["acc-1"]).len(), 0);
    }

    #[test]
    fn abandoning_a_request_allows_a_retry() {
        let mut accounts = Accounts::default();
        accounts.begin_loading(&["acc-1".to_owned()]);
        accounts.abandon("acc-1");
        assert_eq!(accounts.missing(["acc-1"]), vec!["acc-1".to_owned()]);
    }

    #[test]
    fn the_listing_request_is_a_one_shot_flag() {
        let mut accounts = Accounts::default();
        assert!(!accounts.is_listing_requested());
        accounts.begin_listing();
        assert!(accounts.is_listing_requested());
        accounts.abandon_listing();
        assert!(!accounts.is_listing_requested());
    }
}
