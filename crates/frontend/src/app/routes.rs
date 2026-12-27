//! URL routes and the modal state they mirror.
//!
//! Routes are hash fragments (see [`crate::route`]); this module maps them to
//! the modal store that actually drives the UI. Opening a modal from the UI
//! records a history entry, while a `popstate` applies the route it names
//! without writing history, so Back and Forward replay modal transitions.

use gpui::Context;

use crate::{
    data::project::Project,
    route::{self, Route},
    store::modals::Modal,
};

use super::{App, project_account_ids};

impl App {
    /// Applies the modal state `route` names, without touching browser history.
    ///
    /// Called once with the route the page loaded with and again on every
    /// `popstate`. Routes that already match the open modal are ignored, so
    /// replaying an entry does not refetch the modal's content.
    pub(crate) fn apply_route(&mut self, route: Route, cx: &mut Context<Self>) {
        match route {
            Route::Home => self.close_active_modal(cx),
            Route::Login => {
                if !matches!(self.store.modals.read(cx).active(), Modal::Login) {
                    self.show_login(false, cx);
                }
            }
            Route::Project(project_id) => {
                let already_open = match self.store.modals.read(cx).active() {
                    Modal::Project { project_id: open } => open == &project_id,
                    _ => false,
                };
                if !already_open {
                    self.show_project(project_id, false, cx);
                }
            }
            Route::Account(account_id) => {
                let already_open =
                    matches!(self.store.modals.read(cx).active(), Modal::Profile { .. })
                        && self.profile_account.as_deref() == Some(account_id.as_str());
                if !already_open {
                    self.show_profile(&account_id, false, cx);
                }
            }
        }
    }

    /// Opens a project's modal, optionally recording a history entry.
    ///
    /// Swapping between projects saves the previous project's camera and
    /// resets the editor state that belonged to it; the versions slice reloads
    /// for the new project through the modal observer. A project the grid does
    /// not carry — a deep link opened before the listing or to another page —
    /// is fetched by id so the modal still has content.
    pub(super) fn show_project(
        &mut self,
        project_id: String,
        record: bool,
        cx: &mut Context<Self>,
    ) {
        self.detach_project_viewer(cx, false);
        self.reset_project_modal_state();
        self.focus = None;
        let from_grid = self
            .store
            .projects
            .read(cx)
            .all()
            .iter()
            .find(|project| project.id == project_id)
            .cloned();
        let known = from_grid.or_else(|| {
            self.viewed
                .clone()
                .filter(|project| project.id == project_id)
        });
        let wanted = known.as_ref().map_or_else(Vec::new, project_account_ids);
        self.viewed = known;
        self.store.modals.update(cx, |modals, cx| {
            modals.open(Modal::Project {
                project_id: project_id.clone(),
            });
            cx.notify();
        });
        self.ensure_accounts(&wanted, cx);
        if self.viewed.is_none() {
            Self::fetch_project_for_view(project_id.clone(), cx);
        }
        if record {
            route::push(&Route::Project(project_id));
        }
    }

    /// Opens the sign-in modal, optionally recording a history entry.
    pub(super) fn show_login(&mut self, record: bool, cx: &mut Context<Self>) {
        self.detach_project_viewer(cx, false);
        self.focus = None;
        self.store.modals.update(cx, |modals, cx| {
            modals.open(Modal::Login);
            cx.notify();
        });
        if record {
            route::push(&Route::Login);
        }
    }

    /// Loads a project the grid does not carry, so a deep link opened before
    /// or outside the listing still has content.
    fn fetch_project_for_view(project_id: String, cx: &mut Context<Self>) {
        let handle = cx.entity();
        cx.spawn(async move |_, cx| {
            let outcome = crate::data::project_api::fetch_project(&project_id).await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| {
                    this.finish_fetched_project(&project_id, outcome, cx);
                });
            });
        })
        .detach();
    }

    /// Keeps the off-grid copy of a project in step with a refreshed row.
    ///
    /// The modal prefers the grid's row while the project is listed there; this
    /// keeps the fetched copy current for projects it had to load itself.
    pub(super) fn sync_viewed(&mut self, project: &Project) {
        if self
            .viewed
            .as_ref()
            .is_some_and(|viewed| viewed.id == project.id)
        {
            self.viewed = Some(project.clone());
        }
    }

    /// Applies a by-id fetch to the open project, or reports a dead link.
    ///
    /// A reply for a project that has since been closed or replaced is dropped.
    /// A project the visitor may not see rewrites the address bar to the grid
    /// and closes the empty modal, so a stale link does not strand the page.
    fn finish_fetched_project(
        &mut self,
        project_id: &str,
        outcome: Result<Project, String>,
        cx: &mut Context<Self>,
    ) {
        let still_open = matches!(
            self.store.modals.read(cx).active(),
            Modal::Project { project_id: open } if open == project_id
        );
        if !still_open {
            return;
        }
        match outcome {
            Ok(project) => {
                let wanted = project_account_ids(&project);
                self.viewed = Some(project);
                self.ensure_accounts(&wanted, cx);
                cx.notify();
            }
            Err(error) => {
                web_sys::console::error_1(&format!("project lookup failed: {error}").into());
                self.show_toast("Could not open this project", cx);
                route::replace(&Route::Home);
                self.close_active_modal(cx);
            }
        }
    }

    /// Opens an account's profile modal, optionally recording a history entry.
    ///
    /// The signed-in account carries its loaded record, so the owner's
    /// editable profile paints immediately; other accounts open in their
    /// loading state until the accounts slice resolves them.
    pub(super) fn show_profile(&mut self, account_id: &str, record: bool, cx: &mut Context<Self>) {
        let is_self = self
            .store
            .current_user
            .read(cx)
            .account()
            .is_some_and(|account| account.id == account_id);
        let account = if is_self {
            self.store
                .current_user
                .read(cx)
                .account()
                .cloned()
                .map(Box::new)
        } else {
            None
        };
        self.detach_project_viewer(cx, false);
        self.focus = None;
        self.viewed = None;
        self.profile_account = Some(account_id.to_owned());
        self.store.modals.update(cx, |modals, cx| {
            modals.open(Modal::Profile { account });
            cx.notify();
        });
        self.ensure_accounts(&[account_id.to_owned()], cx);
        if is_self {
            self.load_linked_providers(cx);
            self.load_passkeys(cx);
        }
        if record {
            route::push(&Route::Account(account_id.to_owned()));
        }
    }

    /// Closes the open modal, if any, without writing browser history.
    pub(super) fn close_active_modal(&mut self, cx: &mut Context<Self>) {
        let active = self.store.modals.read(cx).active().clone();
        self.detach_project_viewer(cx, true);
        if !matches!(active, Modal::None) {
            self.exiting_modal = Some(active);
        }
        self.store.modals.update(cx, |modals, cx| {
            modals.close();
            cx.notify();
        });
    }

    /// Clears the editing state that only means something inside a project
    /// modal, so it cannot leak into another project or another view.
    pub(super) fn reset_project_modal_state(&mut self) {
        self.title_edit = None;
        self.title_edit_project = None;
        self.version_edit = None;
        self.version_edit_project = None;
        self.version_rename = None;
        self.version_delete_pending = None;
        self.selected_version = None;
        self.project_delete = None;
        self.authors = super::AuthorsMode::View;
        self.authors_query.clear();
        self.tag_picker_open = false;
        self.tag_query.clear();
    }
}
