//! Slice of app state for the signed-in account.

use crate::data::account::Account;

/// The account currently signed in, if any.
#[derive(Debug, Default)]
pub(crate) struct CurrentUser {
    /// The authenticated account, or `None` for an anonymous visitor.
    account: Option<Account>,
    /// Whether the initial session check is in flight.
    loading: bool,
}

impl CurrentUser {
    /// The authenticated account, if any.
    #[must_use]
    pub(crate) fn account(&self) -> Option<&Account> {
        self.account.as_ref()
    }

    /// Whether the session check is still in flight.
    #[allow(dead_code)]
    #[must_use]
    pub(crate) fn is_loading(&self) -> bool {
        self.loading
    }

    /// Whether anyone is signed in.
    #[allow(dead_code)]
    #[must_use]
    pub(crate) fn is_signed_in(&self) -> bool {
        self.account.is_some()
    }

    /// Records the outcome of the session check.
    pub(crate) fn finish_loading(&mut self, account: Option<Account>) {
        self.account = account;
        self.loading = false;
    }

    /// Replaces the account, such as after signing in or out.
    #[allow(dead_code)]
    pub(crate) fn set(&mut self, account: Option<Account>) {
        self.account = account;
    }

    /// Replaces the signed-in account's bio, such as after an inline edit.
    pub(crate) fn set_bio(&mut self, bio: String) {
        if let Some(account) = &mut self.account {
            account.bio = bio;
        }
    }

    /// Replaces the signed-in account's viewer preferences blob.
    pub(crate) fn set_viewer_preferences(&mut self, preferences: String) {
        if let Some(account) = &mut self.account {
            account.viewer_preferences = preferences;
        }
    }

    /// Marks the session check as started.
    pub(crate) fn begin_loading(&mut self) {
        self.loading = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::account::Role;

    fn account() -> Account {
        Account {
            id: "acct-1".to_owned(),
            username: "zenflow".to_owned(),
            display_name: "ZenFlow".to_owned(),
            email: String::new(),
            role: Role::Creator,
            bio: String::new(),
            avatar_url: None,
            project_ids: Vec::new(),
            created_at: time::OffsetDateTime::UNIX_EPOCH,
            verified: 1,
            provider: String::new(),
            provider_id: String::new(),
            viewer_preferences: "{}".to_owned(),
        }
    }

    #[test]
    fn starts_anonymous() {
        let user = CurrentUser::default();
        assert!(!user.is_signed_in());
        assert!(!user.is_loading());
        assert!(user.account().is_none());
    }

    #[test]
    fn finishing_with_an_account_signs_in() {
        let mut user = CurrentUser::default();
        user.begin_loading();
        assert!(user.is_loading());

        user.finish_loading(Some(account()));
        assert!(!user.is_loading());
        assert!(user.is_signed_in());
        assert_eq!(user.account().map(|a| a.username.as_str()), Some("zenflow"));
    }

    #[test]
    fn finishing_without_one_stays_anonymous() {
        let mut user = CurrentUser::default();
        user.begin_loading();
        user.finish_loading(None);
        assert!(!user.is_signed_in());
    }

    #[test]
    fn set_replaces_the_account() {
        let mut user = CurrentUser::default();
        user.set(Some(account()));
        assert!(user.is_signed_in());

        user.set(None);
        assert!(!user.is_signed_in());
    }

    #[test]
    fn set_bio_replaces_the_signed_in_bio() {
        let mut user = CurrentUser::default();
        user.set(Some(account()));
        user.set_bio("Structural engineer".to_owned());
        assert_eq!(
            user.account().map(|account| account.bio.as_str()),
            Some("Structural engineer")
        );
    }

    #[test]
    fn set_bio_without_an_account_is_a_no_op() {
        let mut user = CurrentUser::default();
        user.set_bio("ignored".to_owned());
        assert!(user.account().is_none());
    }

    #[test]
    fn set_viewer_preferences_replaces_the_blob() {
        let mut user = CurrentUser::default();
        user.set(Some(account()));
        user.set_viewer_preferences(r#"{"cameras":{}}"#.to_owned());
        assert_eq!(
            user.account()
                .map(|account| account.viewer_preferences.as_str()),
            Some(r#"{"cameras":{}}"#)
        );
    }
}
