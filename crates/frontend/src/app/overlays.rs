//! Page-level overlays: the search suggestion popover, hover tooltips, and the
//! modal host.
//!
//! These paint above the page bands rather than inside them, so they live at
//! the document root and are positioned from measured bounds.

use std::time::Duration;

use gpui::{
    Anchor, Bounds, Context, Entity, InteractiveElement, IntoElement, ParentElement, Pixels,
    Styled, Window, anchored, deferred, div, point, px,
};
use gpui_base::motion::{Easing, Presence, Transition, transition};

use crate::components::layout::header::SearchSuggestion;
use crate::components::ui::modals::login::login;
use crate::components::ui::modals::profile::profile;
use crate::components::ui::modals::project::{AuthorsEditor, DeleteEditor, TagEditor, project};
use crate::components::ui::modals::project_versions::{VersionsState, selected_version};
use crate::components::ui::tooltip::{ActiveTooltip, Position, Tooltip};
use crate::motion;
use crate::store::modals::Modal;

use super::{App, MODAL_FADE_DURATION};

/// Delay before the tooltip starts to appear once hovered.
const TOOLTIP_SHOW_DELAY: Duration = Duration::from_millis(300);

/// How long the tooltip takes to fade in or out.
const TOOLTIP_FADE_DURATION: Duration = Duration::from_millis(120);

/// Gap kept between a tooltip and the trigger it belongs to.
const TOOLTIP_GAP: f32 = 6.0;

impl App {
    /// Subscribes the root view to the state slices whose changes repaint it.
    ///
    /// Also loads the open project's versions and tags, clears editing state
    /// that a new modal cannot show, and dispatches reported shortcuts.
    pub(crate) fn observe_tooltip(&self, cx: &mut Context<Self>) {
        cx.observe(&self.tooltip, |_, _, cx| cx.notify()).detach();
        cx.observe(&self.store.projects, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&self.store.tags, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&self.store.versions, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&self.store.modals, |this, _, cx| {
            let active = this.store.modals.read(cx).active().clone();
            if let Modal::Project { project_id } = &active {
                this.load_versions(project_id, cx);
                this.load_tags(cx);
            }
            if !matches!(active, Modal::Profile { .. }) {
                this.bio_edit = None;
                this.passkey_name_edit = None;
                this.passkey_options = None;
            }
            if !matches!(active, Modal::Project { .. }) {
                this.reset_project_modal_state();
            }
            if !matches!(active, Modal::Login) {
                this.pending_login = None;
            }
            cx.notify();
        })
        .detach();
        cx.observe(&self.store.toasts, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&self.store.current_user, |this, _, cx| {
            if this.store.current_user.read(cx).account().is_none() {
                this.account_menu_open = false;
            }
            cx.notify();
        })
        .detach();
        cx.observe(&self.store.search, |this, _, cx| {
            this.listing.page = 0;
            this.target = px(0.0);
            this.load_projects(cx);
        })
        .detach();
        cx.observe(&self.store.tag_filter, |this, _, cx| {
            this.listing.page = 0;
            this.target = px(0.0);
            this.load_projects(cx);
        })
        .detach();
        cx.observe_keystrokes(|this, event, window, cx| {
            if event.keystroke.key == "escape" && this.bio_edit.is_some() {
                this.cancel_bio_edit(cx);
                cx.stop_propagation();
                return;
            }
            if event.keystroke.key == "escape" && this.project_delete.is_some() {
                this.cancel_project_delete(cx);
                cx.stop_propagation();
                return;
            }
            if event.keystroke.key == "escape" && this.tag_picker_open {
                this.close_tag_picker(cx);
                cx.stop_propagation();
                return;
            }
            if event.keystroke.key == "escape" && this.authors.is_picking() {
                this.close_authors_picker(cx);
                cx.stop_propagation();
                return;
            }
            if event.keystroke.key == "escape" && this.authors.is_editing() {
                this.end_authors_edit(cx);
                cx.stop_propagation();
                return;
            }
            if event.keystroke.key == "escape" && this.title_edit.is_some() {
                this.cancel_title_edit(cx);
                cx.stop_propagation();
                return;
            }
            if event.keystroke.key == "escape" && this.version_edit.is_some() {
                this.cancel_version_upload(cx);
                cx.stop_propagation();
                return;
            }
            if event.keystroke.key == "escape" && this.version_rename.is_some() {
                this.cancel_version_rename(cx);
                cx.stop_propagation();
                return;
            }
            if event.keystroke.key == "escape" && this.version_label_edit.is_some() {
                this.cancel_version_label_edit(cx);
                cx.stop_propagation();
                return;
            }
            if event.keystroke.key == "escape" && this.version_delete_pending.is_some() {
                this.version_delete_pending = None;
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if event.keystroke.key == "escape" && this.passkey_name_edit.is_some() {
                this.cancel_passkey_name(cx);
                cx.stop_propagation();
                return;
            }
            if event.keystroke.key == "escape" && this.store.modals.read(cx).is_open() {
                this.close_modal(cx);
                cx.stop_propagation();
                return;
            }
            if event.keystroke.key == "escape" && this.account_menu_open {
                this.account_menu_open = false;
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if this.is_search_open() && event.keystroke.key == "escape" {
                this.close_search(cx);
                cx.stop_propagation();
                return;
            }
            if event.keystroke.key == "tab" {
                let modifiers = &event.keystroke.modifiers;
                if !modifiers.control && !modifiers.alt && !modifiers.platform {
                    if this.is_modal_open(cx) {
                        this.cycle_modal_focus(modifiers.shift, window, cx);
                    } else if modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    cx.stop_propagation();
                    return;
                }
            }
            if this.handle_grid_keys(&event.keystroke, cx) {
                cx.stop_propagation();
                return;
            }
            if crate::components::shortcuts::dispatch(event, window, &mut *cx) {
                cx.stop_propagation();
            }
        })
        .detach();
    }
}

/// Paints the search suggestion popover above the page.
///
/// The menu is drawn at the page level rather than inside the header so it
/// paints over the hero region that follows the header in the layout. It is
/// anchored just below the search field's last-measured bounds.
pub(super) fn search_suggestions_overlay(
    suggestions: &[SearchSuggestion],
    image_cache: &Entity<gpui::RetainAllImageCache>,
    search_bounds: &std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
) -> gpui::AnyElement {
    let Some(bounds) = search_bounds.get() else {
        return div().into_any_element();
    };
    if suggestions.is_empty() {
        return div().into_any_element();
    }
    crate::components::layout::header::suggestion_menu(
        suggestions,
        image_cache,
        bounds.origin.x,
        bounds.origin.y + bounds.size.height + px(4.0),
        bounds.size.width,
    )
    .into_any_element()
}

/// Paints the tooltip requested by the currently hovered trigger, fading it in
/// and out.
///
/// The tooltip is deferred so it paints over the page, and anchored to the
/// trigger's bounds so its measured size puts it on the requested edge. When
/// that edge has no room left in the window, the anchor flips to the opposite
/// side instead of letting the label leave the viewport.
pub(super) fn tooltip_overlay(
    tooltip: &Entity<ActiveTooltip>,
    window: &mut Window,
    cx: &mut Context<App>,
) -> impl IntoElement {
    let active = tooltip.read(cx).clone();

    let opacity = match &active.label {
        Some(_) if active.hovered => transition(
            "tooltip-opacity",
            1.0,
            Transition::new(motion::duration(TOOLTIP_FADE_DURATION))
                .delay(motion::delay(TOOLTIP_SHOW_DELAY))
                .easing(Easing::EaseOut),
            window,
            cx,
        ),
        Some(_) => transition(
            "tooltip-opacity",
            0.0,
            Transition::new(motion::duration(TOOLTIP_FADE_DURATION)).easing(Easing::EaseIn),
            window,
            cx,
        ),
        None => 0.0,
    };

    let positioned = active
        .label
        .zip(active.bounds)
        .filter(|_| opacity > 0.0)
        .map(|(label, bounds)| {
            let (anchor, corner, offset) = match active.position {
                Position::Top => (
                    Anchor::BottomCenter,
                    Anchor::TopCenter,
                    point(px(0.0), px(-TOOLTIP_GAP)),
                ),
                Position::Bottom => (
                    Anchor::TopCenter,
                    Anchor::BottomCenter,
                    point(px(0.0), px(TOOLTIP_GAP)),
                ),
                Position::Left => (
                    Anchor::RightCenter,
                    Anchor::LeftCenter,
                    point(px(-TOOLTIP_GAP), px(0.0)),
                ),
                Position::Right => (
                    Anchor::LeftCenter,
                    Anchor::RightCenter,
                    point(px(TOOLTIP_GAP), px(0.0)),
                ),
            };

            deferred(
                anchored()
                    .anchor(anchor)
                    .attach(bounds, corner)
                    .offset(offset)
                    .child(
                        Tooltip::new("active-tooltip")
                            .label(label)
                            .build()
                            .opacity(opacity),
                    ),
            )
        });

    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .children(positioned)
}

/// Paints the active modal over the page, or nothing when all are closed.
///
/// The host is the one place that maps a [`Modal`] variant to a concrete view,
/// so the concrete modals stay unaware of the store. Each modal's `on_close`
/// routes back through [`App::close_modal`]. A [`Presence`] fades the scrim and
/// box in on open and keeps the last modal rendered while it fades out after
/// closing.
pub(super) fn modal_host(
    app: &App,
    window: &mut Window,
    cx: &mut Context<App>,
) -> impl IntoElement {
    let store = &app.store;
    let active = store.modals.read(cx).active().clone();
    let open = !matches!(active, Modal::None);
    let presence = Presence::new("modal-presence", open)
        .transition(Transition::new(motion::duration(MODAL_FADE_DURATION)).easing(Easing::EaseOut))
        .sample(window, cx);
    let shown = if open {
        active
    } else if presence.should_render() {
        app.exiting_modal.clone().unwrap_or(Modal::None)
    } else {
        Modal::None
    };
    let exiting = !open;
    let on_close = || -> crate::components::ui::modal::CloseHandler {
        Box::new(|_, window, cx| {
            let Some(Some(root)) = window.root::<App>() else {
                return;
            };
            root.update(cx, App::close_modal);
        })
    };

    let modal = match shown {
        Modal::Project { project_id } => {
            let tags = store.tags.read(cx).all().to_vec();
            let found = store
                .projects
                .read(cx)
                .all()
                .iter()
                .find(|project| project.id == project_id)
                .cloned()
                .or_else(|| {
                    app.viewed
                        .as_ref()
                        .filter(|project| project.id == project_id)
                        .cloned()
                });
            match found {
                Some(found) => {
                    let viewer = store.current_user.read(cx).account().map(|a| a.id.clone());
                    let editable =
                        found.is_draft() && viewer.as_deref() == Some(found.author_id.as_str());
                    let (owner_avatar, collaborators, candidates) = {
                        let resolved = app.store.accounts.read(cx);
                        let owner_avatar = resolved
                            .get(&found.author_id)
                            .and_then(|account| account.avatar_url.clone());
                        let collaborators: Vec<(String, String, Option<String>)> = found
                            .collaborator_ids
                            .iter()
                            .map(|id| match resolved.get(id) {
                                Some(account) => (
                                    id.clone(),
                                    account.display_name.clone(),
                                    account.avatar_url.clone(),
                                ),
                                None => (id.clone(), id.clone(), None),
                            })
                            .collect();
                        let mut candidates: Vec<crate::data::account_api::PublicAccount> =
                            resolved.all().cloned().collect();
                        candidates.sort_by(|a, b| {
                            a.display_name
                                .to_lowercase()
                                .cmp(&b.display_name.to_lowercase())
                        });
                        (owner_avatar, collaborators, candidates)
                    };
                    let image_cache = app.image_cache.clone();
                    let authors = AuthorsEditor {
                        editable,
                        editing: app.authors.is_editing(),
                        picker_open: app.authors.is_picking(),
                        search: app.authors_search.as_ref(),
                        query: &app.authors_query,
                        candidates: &candidates,
                    };
                    let tags = TagEditor {
                        catalog: &tags,
                        picker_open: app.tag_picker_open,
                        search: app.tag_search.as_ref(),
                        query: &app.tag_query,
                    };
                    let delete = app.project_delete.as_ref().map(|delete| DeleteEditor {
                        confirm_name: delete.confirm_name.as_str(),
                        input: &delete.input,
                        matched: delete.input.read(cx).value() == delete.confirm_name.as_str(),
                    });
                    let (versions, versions_loading, versions_error) = {
                        let state = app.store.versions.read(cx);
                        if state.belongs_to(&found.id) {
                            (
                                state.all().to_vec(),
                                state.is_loading(),
                                state.error().map(str::to_owned),
                            )
                        } else {
                            (Vec::new(), true, None)
                        }
                    };
                    let selected = selected_version(app.selected_version.as_deref(), &versions);
                    let versions = VersionsState {
                        project_id: &found.id,
                        items: &versions,
                        selected,
                        loading: versions_loading,
                        error: versions_error.as_deref(),
                        editable,
                        draft: found.is_draft(),
                        version_edit: app.version_edit.as_ref().filter(|_| {
                            app.version_edit_project.as_deref() == Some(found.id.as_str())
                        }),
                        version_rename: app
                            .version_rename
                            .as_ref()
                            .filter(|rename| rename.project_id == found.id)
                            .map(|rename| (rename.version_id.as_str(), &rename.input)),
                        version_label_edit: app
                            .version_label_edit
                            .as_ref()
                            .filter(|edit| edit.project_id == found.id)
                            .map(|edit| (edit.version_id.as_str(), &edit.input)),
                        delete_pending: app.version_delete_pending.as_deref(),
                    };
                    let saved_view =
                        app.store
                            .current_user
                            .read(cx)
                            .account()
                            .and_then(|account| {
                                crate::three_d_viewer::state::saved_view(
                                    &account.viewer_preferences,
                                    &found.id,
                                )
                            });
                    project(
                        &found,
                        tags,
                        delete,
                        &collaborators,
                        owner_avatar.as_deref(),
                        &image_cache,
                        viewer.as_deref(),
                        app.title_edit.as_ref(),
                        authors,
                        versions,
                        &app.model_viewer,
                        &app.cross_viewer,
                        saved_view,
                        presence.progress,
                        exiting,
                        on_close(),
                        window,
                        cx,
                    )
                    .into_any_element()
                }
                None => div().into_any_element(),
            }
        }
        Modal::Profile { .. } => {
            let image_cache = app.image_cache.clone();
            let passkeys: Vec<crate::data::passkey_api::PasskeyInfo> =
                app.store.passkeys.read(cx).all().to_vec();
            let mine = app.store.current_user.read(cx).account().cloned();
            let shown = app
                .profile_account
                .as_deref()
                .and_then(|id| app.store.accounts.read(cx).get(id).cloned());
            let editable = mine
                .as_ref()
                .is_some_and(|account| app.profile_account.as_deref() == Some(account.id.as_str()));
            let linked = app.store.linked_providers.read(cx).all().to_vec();
            let card = profile(
                shown.as_ref(),
                mine.as_ref(),
                &passkeys,
                &image_cache,
                &linked,
                app.passkey_name_edit.as_ref(),
                crate::components::ui::modals::profile::BioEditor {
                    editable,
                    input: app.bio_edit.as_ref(),
                },
                on_close(),
                window,
                cx,
            );
            card.into_any_element()
        }
        Modal::Login => login(app.pending_login, on_close(), window, cx).into_any_element(),
        Modal::None => div().into_any_element(),
    };

    let surface = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .opacity(presence.progress)
        .child(modal);

    if presence.should_render() {
        surface
            .id("modal-surface")
            .track_focus(&app.modal_focus)
            .into_any_element()
    } else {
        surface.into_any_element()
    }
}
