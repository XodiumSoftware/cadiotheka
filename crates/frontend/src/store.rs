//! App state, split into one entity per concern.
//!
//! Each concern owns its own entity so GPUI can notify observers per concern.
//! A single store would collapse them onto one notification edge, and every
//! keystroke in the search box would repaint the project grid.
//!
//! Slices deliberately do not reference each other. Anything that needs two of
//! them takes both as arguments at the call site.

/// Accounts resolved by id.
pub(crate) mod accounts;
/// The signed-in account.
pub(crate) mod current_user;
/// OAuth providers linked to the signed-in account.
pub(crate) mod linked_providers;
/// The open modal, if any.
pub(crate) mod modals;
/// The signed-in account's passkeys.
pub(crate) mod passkeys;
/// The loaded project list.
pub(crate) mod projects;
/// The search query.
pub(crate) mod search;
/// The tag filters applied to the project grid.
pub(crate) mod tag_filter;
/// The user-created tag catalog.
pub(crate) mod tags;
/// The transient toast.
pub(crate) mod toasts;
/// The open project's IFC versions.
pub(crate) mod versions;

use gpui::{App, AppContext, Entity};

pub(crate) use self::accounts::Accounts;
pub(crate) use self::current_user::CurrentUser;
pub(crate) use self::linked_providers::LinkedProviders;
pub(crate) use self::modals::Modals;
pub(crate) use self::passkeys::Passkeys;
pub(crate) use self::projects::Projects;
pub(crate) use self::search::Search;
pub(crate) use self::tag_filter::TagFilter;
pub(crate) use self::tags::Tags;
pub(crate) use self::toasts::Toasts;
pub(crate) use self::versions::Versions;

/// The entities that make up the app state.
///
/// Held by the root view, which observes each slice separately.
pub(crate) struct Store {
    /// The loaded project list.
    pub(crate) projects: Entity<Projects>,
    /// The signed-in account.
    pub(crate) current_user: Entity<CurrentUser>,
    /// Accounts resolved by id, for author names and the profile modal.
    pub(crate) accounts: Entity<Accounts>,
    /// OAuth providers linked to the signed-in account.
    pub(crate) linked_providers: Entity<LinkedProviders>,
    /// The signed-in account's passkeys.
    pub(crate) passkeys: Entity<Passkeys>,
    /// The search query.
    pub(crate) search: Entity<Search>,
    /// The tag filters applied to the project grid.
    pub(crate) tag_filter: Entity<TagFilter>,
    /// The user-created tag catalog.
    pub(crate) tags: Entity<Tags>,
    /// The open modal, if any.
    pub(crate) modals: Entity<Modals>,
    /// The transient toast.
    pub(crate) toasts: Entity<Toasts>,
    /// The open project's IFC versions.
    pub(crate) versions: Entity<Versions>,
}

impl Store {
    /// Creates every slice, empty, in the given app.
    pub(crate) fn new(cx: &mut App) -> Self {
        Self {
            projects: cx.new(|_| Projects::default()),
            current_user: cx.new(|_| CurrentUser::default()),
            accounts: cx.new(|_| Accounts::default()),
            linked_providers: cx.new(|_| LinkedProviders::default()),
            passkeys: cx.new(|_| Passkeys::default()),
            search: cx.new(|_| Search::default()),
            tag_filter: cx.new(|_| TagFilter::default()),
            tags: cx.new(|_| Tags::default()),
            modals: cx.new(|_| Modals::default()),
            toasts: cx.new(|_| Toasts::default()),
            versions: cx.new(|_| Versions::default()),
        }
    }
}
