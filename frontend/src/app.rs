//! Root view.

use std::time::Duration;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::{
    Anchor, Animation, AnimationExt, AppContext, Bounds, Context, Entity, FocusHandle,
    InteractiveElement, IntoElement, ParentElement, Pixels, Render, ScrollEvent, ScrollHandle,
    StatefulInteractiveElement, Styled, Window, anchored, deferred, div, ease_out_quint, point, px,
};
use gpui_base::motion::{Easing, Presence, Transition, transition};

use crate::{
    components::layout::footer::footer,
    components::layout::header::header,
    components::layout::hero::{PAGE_SIZE, hero},
    components::shortcuts,
    components::ui::modals::login::{LoginAction, login},
    components::ui::modals::profile::profile,
    components::ui::modals::project::project,
    components::ui::modals::project_versions::{VersionsState, selected_version},
    components::ui::toast::toast_overlay,
    components::ui::tooltip::{ActiveTooltip, Position, Tooltip, TooltipGlobal},
    data::auth_api::Provider,
    data::project_api::{ProjectQuery, fetch_projects, toggle_favorite},
    store::Store,
    store::modals::Modal,
    store::toasts::TOAST_DURATION,
    theme,
    three_d_viewer::host::ModelViewer,
};
use gpui_base::{Scrollbar, ScrollbarMode, ScrollbarMotion, ScrollbarTheme, Theme};

/// How long one leg of a hover tint runs for, entering or leaving.
pub(crate) const EASE_DURATION: Duration = Duration::from_millis(90);

/// Time a wheel scroll takes to settle on its new offset.
const SCROLL_DURATION: Duration = Duration::from_millis(180);

/// Largest gap between the offset the animation last wrote and the handle's
/// own offset that still counts as the animation's write. A bigger difference
/// means something else moved the handle, such as dragging the scrollbar.
const SCROLL_SYNC_TOLERANCE: f32 = 0.5;

/// Time the scrollbar takes to fade in when scrolling starts and out once its
/// idle hold expires.
const SCROLLBAR_FADE: Duration = Duration::from_millis(120);

/// Time the scrollbar thumb takes to reach its hover width.
const SCROLLBAR_EXPAND: Duration = Duration::from_millis(90);

/// How long the modal and its scrim take to fade in or out.
const MODAL_FADE_DURATION: Duration = Duration::from_millis(180);

/// How long a version delete waits for the confirming second click.
const VERSION_DELETE_CONFIRM_TIMEOUT: Duration = Duration::from_secs(5);

/// Height assumed for one line of a keyboard-driven line scroll.
const SCROLL_LINE_HEIGHT: f32 = 16.0;

/// Clearance kept between a focused card and the hero region's edge when the
/// keyboard scrolls it into view.
const CARD_SCROLL_MARGIN: f32 = 16.0;

/// Widest the page column grows before it stops and centres.
const COLUMN_MAX_WIDTH: f32 = 1024.0;

/// Smallest gap kept between the page column and the viewport edge.
const FRAME_INSET: f32 = 18.0;

/// Most `#tag` completions offered under the search field at once.
const MAX_TAG_SUGGESTIONS: usize = 6;

/// Tags shown in the default (no-sigil) menu, so a large catalog does not
/// flood the popover before the user types `#`.
const DEFAULT_TAG_SUGGESTIONS: usize = 3;

/// Sort fields offered by the `@sort:` completion, matching the backend.
const SORT_FIELDS: [&str; 3] = ["newest", "downloads", "favorites"];

/// Directives offered when the `@` word is empty or a partial command.
const AT_COMMANDS: [&str; 4] = ["me", "fav:", "sort:", "order:"];

/// How the project modal's authors row is behaving.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum AuthorsMode {
    /// Read-only, with the pencil overlay for owners.
    #[default]
    View,
    /// Showing remove overlays and the add tile.
    Editing,
    /// Editing with the people picker open.
    Picking,
}

impl AuthorsMode {
    /// Whether the row is in either edit state.
    const fn is_editing(self) -> bool {
        !matches!(self, Self::View)
    }

    /// Whether the people picker is open.
    const fn is_picking(self) -> bool {
        matches!(self, Self::Picking)
    }
}

/// Root view hosting the page bands.
///
/// The header and footer are pinned to the viewport edges and the hero fills
/// the space between them. Only the hero scrolls: the wheel moves a target
/// offset and each frame eases toward it, so notched wheels glide instead of
/// jumping. The eased offset is written to the hero's scroll handle.
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct App {
    /// Offset the wheel is asking for, as a distance from the top of the hero.
    target: Pixels,
    /// Paint-time scroll offset of the hero band.
    scroll_handle: ScrollHandle,
    /// Offset the animation last wrote to the handle, as a distance from the
    /// top. Compared against the handle's own offset to notice outside moves.
    applied_scroll: Rc<Cell<Option<Pixels>>>,
    /// Tooltip state shared with the buttons on the page.
    tooltip: Entity<ActiveTooltip>,
    /// App state, one entity per concern.
    store: Store,
    /// Which page and ordering the grid is showing.
    listing: Listing,
    /// Index of the grid card the keyboard is acting on, once engaged.
    focus: Option<usize>,
    /// Column count from the last render, used to move focus by a row.
    columns: usize,
    /// Card count on the current page, for clamping focus moves.
    card_count: usize,
    /// Top and bottom edges of each card from the last frame, in window
    /// coordinates.
    card_tops: Rc<RefCell<Vec<(Pixels, Pixels)>>>,
    /// Whether the header button is showing as the search field.
    search_open: bool,
    /// The search field's editing state, created the first time it opens.
    search_input: Option<Entity<gpui_base::input::InputState>>,
    /// Window bounds of the search field from the last frame, for click-away.
    search_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The bio textarea while the owner edits it, created when editing starts.
    bio_edit: Option<Entity<gpui_base::input::TextareaState>>,
    /// The project title input while the owner edits it inline.
    title_edit: Option<Entity<gpui_base::input::InputState>>,
    /// Id of the project whose title is being edited.
    title_edit_project: Option<String>,
    /// The version-number input while an upload is being named.
    version_edit: Option<Entity<gpui_base::input::InputState>>,
    /// Id of the project the version input belongs to.
    version_edit_project: Option<String>,
    /// Version id awaiting a second click before deletion.
    version_delete_pending: Option<String>,
    /// Version the Model tile renders. `None` follows the newest version.
    selected_version: Option<String>,
    /// Typed-name confirmation for deleting the open project.
    project_delete: Option<ProjectDelete>,
    /// How the project modal's authors row is behaving.
    authors: AuthorsMode,
    /// The author picker's search field, created the first time it opens.
    authors_search: Option<Entity<gpui_base::input::InputState>>,
    /// Text typed into the author picker, used to filter the account list.
    authors_query: String,
    /// Whether the tag picker is open over the project modal.
    tag_picker_open: bool,
    /// The tag picker's search field, created the first time it opens.
    tag_search: Option<Entity<gpui_base::input::InputState>>,
    /// Text typed into the tag picker, used to filter the catalog.
    tag_query: String,
    /// The passkey-name input while a new passkey is being named.
    passkey_name_edit: Option<Entity<gpui_base::input::InputState>>,
    /// Registration options fetched ahead of the prompt, so the click that opens
    /// the authenticator still counts as the gesture `WebAuthn` requires.
    passkey_options: Option<Result<crate::data::passkey_api::RegisterBegin, String>>,
    /// The sign-in action in flight, shown as a spinner in the login modal.
    pending_login: Option<LoginAction>,
    /// Whether the signed-in account's dropdown menu is showing.
    account_menu_open: bool,
    /// Project opened straight from creation, before the grid reloads to
    /// include it. The modal host reads it while the id it wants is missing,
    /// and keeps it after closing so the fade-out still has content.
    viewed: Option<crate::data::project::Project>,
    /// Modal that just closed, kept on screen while its fade-out plays.
    exiting_modal: Option<Modal>,
    /// Focus target that keeps keystrokes inside an open modal.
    modal_focus: FocusHandle,
    /// Whether a modal was open on the last render, so opening and closing each
    /// move focus exactly once.
    modal_was_open: bool,
    /// Account id the profile modal is showing, so its avatar can be resolved.
    profile_account: Option<String>,
    /// Cache backing remote avatar images loaded by `img`.
    image_cache: Entity<gpui::RetainAllImageCache>,
    /// WebGL2 viewer hosted by the project modal's Model tile.
    model_viewer: Entity<ModelViewer>,
    /// Monotonic id of the latest project request, so stale replies are dropped.
    request_generation: u64,
    /// Viewer-preferences blob the server has accepted, so an unchanged close
    /// does not re-PUT it and a failed PUT can still be retried.
    viewer_save_acknowledged: Option<String>,
    /// Newest preferences blob not yet confirmed by the server.
    viewer_save_pending: Option<String>,
    /// Whether a preferences PUT is currently in flight, so writes serialize
    /// instead of racing whole-blob replacements.
    viewer_save_in_flight: bool,
}

/// Page number and ordering the grid is currently showing.
///
/// Kept here rather than in a slice: it is view state, not shared data, and it
/// only matters to the one place that issues fetches.
#[derive(Debug, Default)]
struct Listing {
    /// Zero-based page index into the filtered results.
    page: usize,
    /// Field to sort by, when the user has chosen one.
    sort: Option<String>,
    /// Direction of that sort.
    order: Option<String>,
}

/// State for the typed-name confirmation before deleting a project.
struct ProjectDelete {
    /// Project being deleted.
    project_id: String,
    /// Exact text the user must type to confirm.
    confirm_name: String,
    /// The confirmation input.
    input: Entity<gpui_base::input::InputState>,
}

impl App {
    /// Creates the root view, installs the tooltip slot buttons report into,
    /// and gives the scrollbar its fade motion.
    pub(crate) fn new(cx: &mut gpui::App) -> Self {
        let tooltip = cx.new(|_| ActiveTooltip::default());
        cx.set_global(TooltipGlobal(tooltip.clone()));
        let modal_focus = cx.focus_handle();

        let scrollbar_motion = ScrollbarMotion::default()
            .with_enter(SCROLLBAR_FADE)
            .with_exit(SCROLLBAR_FADE)
            .with_expand(SCROLLBAR_EXPAND);
        let base_theme = Theme::global_mut(cx);
        base_theme.scrollbar = ScrollbarTheme::new().with_motion(scrollbar_motion);
        base_theme.tokens.colors.foreground = theme::SECONDARY.into();
        base_theme.tokens.colors.muted_foreground = theme::TERTIARY.into();

        Self {
            target: px(0.0),
            scroll_handle: ScrollHandle::new(),
            applied_scroll: Rc::new(Cell::new(None)),
            tooltip,
            store: Store::new(cx),
            listing: Listing::default(),
            focus: None,
            columns: 1,
            card_count: 0,
            card_tops: Rc::new(RefCell::new(Vec::new())),
            search_open: false,
            search_input: None,
            search_bounds: Rc::new(Cell::new(None)),
            bio_edit: None,
            title_edit: None,
            title_edit_project: None,
            version_edit: None,
            version_edit_project: None,
            version_delete_pending: None,
            selected_version: None,
            project_delete: None,
            authors: AuthorsMode::default(),
            authors_search: None,
            authors_query: String::new(),
            tag_picker_open: false,
            tag_search: None,
            tag_query: String::new(),
            passkey_name_edit: None,
            passkey_options: None,
            pending_login: None,
            account_menu_open: false,
            viewed: None,
            exiting_modal: None,
            modal_focus,
            modal_was_open: false,
            profile_account: None,
            image_cache: gpui::RetainAllImageCache::new(cx),
            model_viewer: cx.new(|_| ModelViewer::new()),
            request_generation: 0,
            viewer_save_acknowledged: None,
            viewer_save_pending: None,
            viewer_save_in_flight: false,
        }
    }

    /// Repaints the page whenever the tooltip slot or the project list changes,
    /// refetches when the search query changes, and dispatches reported
    /// shortcuts.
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
                this.title_edit = None;
                this.title_edit_project = None;
                this.version_edit = None;
                this.version_edit_project = None;
                this.version_delete_pending = None;
                this.selected_version = None;
                this.project_delete = None;
                this.authors = AuthorsMode::View;
                this.authors_query.clear();
                this.tag_picker_open = false;
                this.tag_query.clear();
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
            if shortcuts::dispatch(event, window, &mut *cx) {
                cx.stop_propagation();
            }
        })
        .detach();
    }

    /// Moves card focus for an unmodified arrow, `Home`, or `End` key press.
    ///
    /// Returns whether the key was consumed. Only acts once a card is focused,
    /// and ignores the key entirely while a modifier is held, so it never
    /// shadows shortcuts or typing.
    ///
    /// Enter activates the focused card like a click. Space is deliberately left
    /// alone so it can fall through to whatever nested control has focus.
    fn handle_grid_keys(&mut self, keystroke: &gpui::Keystroke, cx: &mut Context<Self>) -> bool {
        let modifiers = &keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return false;
        }
        if self.is_modal_open(cx) {
            return false;
        }
        let Some(focus) = self.focus else {
            return false;
        };

        if keystroke.key == "enter" {
            let id = self
                .store
                .projects
                .read(cx)
                .all()
                .get(focus)
                .map(|project| project.id.clone());
            if let Some(id) = id {
                self.open_card(&id, cx);
            }
            return true;
        }

        let columns = isize::try_from(self.columns.max(1)).unwrap_or(1);
        match keystroke.key.as_str() {
            "right" => self.move_focus(1, cx),
            "left" => self.move_focus(-1, cx),
            "down" => self.move_focus(columns, cx),
            "up" => self.move_focus(-columns, cx),
            "home" => self.focus_first(cx),
            "end" => self.focus_last(cx),
            _ => return false,
        }
        true
    }

    /// Moves keyboard focus to the next or previous control, wrapping inside an
    /// open modal.
    ///
    /// Tab is handled here rather than left to [`Window::focus_next`] so focus
    /// cannot leave a modal and land on a control hidden behind the scrim. A
    /// modal with no controls of its own keeps focus on its surface.
    fn cycle_modal_focus(&self, backwards: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.modal_focus.contains_focused(window, cx) {
            self.focus_modal_edge(backwards, window, cx);
            return;
        }

        if backwards {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        if !self.modal_focus.contains_focused(window, cx) {
            self.focus_modal_edge(backwards, window, cx);
        }
    }

    /// Focuses the first or last control in the open modal, falling back to the
    /// modal surface when it has none. Used when Tab wraps around.
    fn focus_modal_edge(&self, last: bool, window: &mut Window, cx: &mut Context<Self>) {
        if last {
            window.blur(cx);
            window.focus_prev(cx);
        } else {
            self.modal_focus.focus(window, cx);
            window.focus_next(cx);
        }

        if !self.modal_focus.contains_focused(window, cx) {
            self.modal_focus.focus(window, cx);
        }
    }

    /// Refetches the current page using the active search and ordering.
    ///
    /// Each call takes the next request generation; a reply whose generation is
    /// no longer the latest is dropped, so a slow earlier request can never
    /// overwrite the results of a later one.
    pub(crate) fn load_projects(&self, cx: &mut Context<Self>) {
        self.store
            .projects
            .update(cx, |projects, _| projects.begin_loading());

        let projects = self.store.projects.clone();
        let query = self.query(&*cx);

        cx.spawn(async move |this, cx| {
            let Ok(generation) = this.update(cx, |this, _| {
                this.request_generation = this.request_generation.wrapping_add(1);
                this.request_generation
            }) else {
                return;
            };

            let outcome = fetch_projects(&query).await;
            let _ = this.update(cx, |this, cx| {
                if this.request_generation != generation {
                    return;
                }
                projects.update(cx, |projects, cx| {
                    match outcome {
                        Ok(page) => {
                            projects.set(page.projects, page.total);
                            projects.finish(None);
                        }
                        Err(error) => projects.finish(Some(error)),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// Builds the request for the grid's current state.
    ///
    /// The raw search text may carry `@author:<name>` or `@favorited_by:<id>`
    /// directives, as the account menu sets them. Those are lifted into the
    /// backend's dedicated `author` and `favorited_by` filters and removed from
    /// the free-text term, so they narrow results instead of being searched for
    /// literally.
    fn query(&self, cx: &gpui::App) -> ProjectQuery {
        let raw = self.store.search.read(cx).query();
        let directives = Directives::parse(raw);
        let mut tags = directives.tags;
        for id in self.store.tag_filter.read(cx).ids() {
            if !tags.iter().any(|tag| tag == id) {
                tags.push(id.clone());
            }
        }
        ProjectQuery {
            text: Some(directives.text).filter(|text| !text.is_empty()),
            tags,
            author: directives.author,
            favorited_by: directives.favorited_by,
            sort: self.listing.sort.clone(),
            order: self.listing.order.clone(),
            limit: PAGE_SIZE,
            offset: u32::try_from(self.listing.page).unwrap_or(0) * PAGE_SIZE,
        }
    }

    /// Zero-based index of the page the grid is showing.
    pub(crate) fn page(&self) -> usize {
        self.listing.page
    }

    /// Replaces the search query and refetches from the first page.
    ///
    /// The search box lands in 3.5; until then this is the entry point it will
    /// call, and the one to drive from a test.
    pub(crate) fn set_search(&self, query: impl Into<String>, cx: &mut Context<Self>) {
        self.store.search.update(cx, |search, cx| {
            search.set(query);
            cx.notify();
        });
    }

    /// Clears the search filter, refetching the full grid.
    ///
    /// If the search field is open, its text is reset too, so the box does not
    /// keep showing a query the grid is no longer applying.
    pub(crate) fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = &self.search_input {
            input.update(cx, |input, cx| {
                input.set_value(String::new(), window, cx);
            });
        }
        self.store.tag_filter.update(cx, |filter, cx| {
            if !filter.is_empty() {
                filter.clear();
                cx.notify();
            }
        });
        self.set_search(String::new(), cx);
    }

    /// Adds `id` to the grid's tag filter when absent, or removes it when
    /// present. The grid refetches through the tag filter's observer.
    pub(crate) fn toggle_tag_filter(&mut self, id: &str, cx: &mut Context<Self>) {
        self.store.tag_filter.update(cx, |filter, cx| {
            filter.toggle(id);
            cx.notify();
        });
    }

    /// Applies `id` as the only tag filter. Used when a tag is clicked inside
    /// the project modal, so the revealed grid is filtered to just that tag.
    pub(crate) fn apply_tag_filter(&mut self, id: &str, cx: &mut Context<Self>) {
        self.store.tag_filter.update(cx, |filter, cx| {
            filter.clear();
            filter.insert(id);
            cx.notify();
        });
    }

    /// Filters the grid to `id` and closes the project modal, revealing it.
    pub(crate) fn filter_by_tag_and_close(&mut self, id: &str, cx: &mut Context<Self>) {
        self.apply_tag_filter(id, cx);
        self.close_modal(cx);
    }

    /// The `#tag` fragment the caret currently sits in, if the search field is
    /// open and the word under the caret begins with `#`.
    fn search_tag_fragment(&self, cx: &gpui::App) -> Option<SigilFragment> {
        let input = self.search_input.as_ref()?;
        let state = input.read(cx);
        tag_fragment(&state.value(), state.cursor())
    }

    /// Catalog tags that complete the `#` fragment under the caret.
    ///
    /// Returns an empty list when there is no fragment, so the caller can skip
    /// rendering the suggestion menu.
    fn tag_suggestions(&self, cx: &gpui::App) -> Vec<crate::data::tag::Tag> {
        let Some(fragment) = self.search_tag_fragment(cx) else {
            return Vec::new();
        };
        let prefix = fragment.prefix.to_lowercase();
        self.store
            .tags
            .read(cx)
            .all()
            .iter()
            .filter(|tag| {
                prefix.is_empty()
                    || tag.id.starts_with(&prefix)
                    || tag.label.to_lowercase().contains(&prefix)
            })
            .take(MAX_TAG_SUGGESTIONS)
            .cloned()
            .collect()
    }

    /// Builds the suggestion rows for the fragment under the search caret.
    ///
    /// A `#` fragment offers tags; an `@` fragment offers directives, their
    /// values, and author usernames. With no sigil under the caret (an empty or
    /// ordinary query) it offers both the directives and the top tags, so the
    /// menu is useful the moment the search opens.
    fn build_search_suggestions(
        &self,
        cx: &gpui::App,
    ) -> Vec<crate::components::layout::header::SearchSuggestion> {
        use crate::components::layout::header::SearchSuggestion;

        let Some(input) = self.search_input.as_ref() else {
            return Vec::new();
        };
        let state = input.read(cx);
        let value = state.value().to_string();
        let cursor = state.cursor();

        if tag_fragment(&value, cursor).is_some() {
            return self
                .tag_suggestions(cx)
                .into_iter()
                .map(|tag| SearchSuggestion {
                    label: tag.label,
                    color: Some(tag.color),
                    insert: format!("#{} ", tag.id),
                    avatar: None,
                })
                .collect();
        }
        if let Some(fragment) = sigil_fragment(&value, cursor, '@') {
            return self.at_suggestions(&fragment.prefix, cx);
        }

        let mut suggestions = self.at_suggestions("", cx);
        suggestions.extend(
            self.store
                .tags
                .read(cx)
                .all()
                .iter()
                .take(DEFAULT_TAG_SUGGESTIONS)
                .map(|tag| SearchSuggestion {
                    label: format!("#{}", tag.label),
                    color: Some(tag.color),
                    insert: format!("#{} ", tag.id),
                    avatar: None,
                }),
        );
        suggestions
    }

    /// Builds suggestions for the text typed after an `@`.
    ///
    /// `word` is the fragment without the `@`: empty or a partial command shows
    /// the command list, `sort:`/`order:`/`fav:` offer their values, and any
    /// other word suggests author usernames.
    fn at_suggestions(
        &self,
        word: &str,
        cx: &gpui::App,
    ) -> Vec<crate::components::layout::header::SearchSuggestion> {
        use crate::components::layout::header::{Avatar, SearchSuggestion};

        let lowercase = word.to_lowercase();

        if let Some(value) = lowercase.strip_prefix("sort:") {
            return SORT_FIELDS
                .iter()
                .filter(|field| field.starts_with(value))
                .map(|field| SearchSuggestion {
                    label: format!("@sort:{field}"),
                    color: None,
                    insert: format!("@sort:{field} "),
                    avatar: None,
                })
                .collect();
        }
        if let Some(value) = lowercase.strip_prefix("order:") {
            return ["asc", "desc"]
                .iter()
                .filter(|dir| dir.starts_with(value))
                .map(|dir| SearchSuggestion {
                    label: format!("@order:{dir}"),
                    color: None,
                    insert: format!("@order:{dir} "),
                    avatar: None,
                })
                .collect();
        }
        if let Some(value) = word.strip_prefix("fav:") {
            return self
                .username_matches(value, cx)
                .into_iter()
                .map(|(username, avatar_url)| SearchSuggestion {
                    label: format!("@fav:{username}"),
                    color: None,
                    insert: format!("@fav:{username} "),
                    avatar: Some(Avatar {
                        url: avatar_url,
                        seed: username,
                    }),
                })
                .collect();
        }

        let mut suggestions: Vec<SearchSuggestion> = AT_COMMANDS
            .iter()
            .filter(|command| command.starts_with(&lowercase))
            .map(|command| SearchSuggestion {
                label: format!("@{command}"),
                color: None,
                insert: format!("@{command}"),
                avatar: None,
            })
            .collect();

        // Only offer usernames once the user has typed something after `@`, so
        // the bare default shows commands (and tags) without a wall of accounts.
        if !word.is_empty() {
            suggestions.extend(self.username_matches(word, cx).into_iter().map(
                |(username, avatar_url)| SearchSuggestion {
                    label: format!("@{username}"),
                    color: None,
                    insert: format!("@author:{username} "),
                    avatar: Some(Avatar {
                        url: avatar_url,
                        seed: username,
                    }),
                },
            ));
        }
        suggestions.truncate(MAX_TAG_SUGGESTIONS);
        suggestions
    }

    /// Username and avatar of accounts whose username starts with `prefix`.
    fn username_matches(&self, prefix: &str, cx: &gpui::App) -> Vec<(String, Option<String>)> {
        let prefix = prefix.to_lowercase();
        let mut matches: Vec<_> = self
            .store
            .accounts
            .read(cx)
            .all()
            .filter(|account| account.username.to_lowercase().starts_with(&prefix))
            .map(|account| (account.username.clone(), account.avatar_url.clone()))
            .collect();
        matches.sort_by(|a, b| a.0.cmp(&b.0));
        matches
    }

    /// Replaces whichever `#` or `@` fragment the caret sits in with `insert`.
    pub(crate) fn accept_search_suggestion(
        &mut self,
        insert: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(input) = self.search_input.clone() else {
            return;
        };
        let (value, cursor) = {
            let state = input.read(cx);
            (state.value().to_string(), state.cursor())
        };
        let Some(fragment) =
            tag_fragment(&value, cursor).or_else(|| author_fragment(&value, cursor))
        else {
            return;
        };

        let bytes = value.as_bytes();
        let start = fragment.start.min(bytes.len());
        let end = fragment.end.min(bytes.len());
        if start > end || !value.is_char_boundary(start) || !value.is_char_boundary(end) {
            return;
        }
        let mut replaced = String::with_capacity(value.len() + insert.len());
        replaced.push_str(&value[..start]);
        replaced.push_str(insert);
        replaced.push_str(&value[end..]);
        let caret = start + insert.len();

        input.update(cx, |state, cx| {
            state.set_value(replaced.clone(), window, cx);
            state.set_selected_range(caret..caret, cx);
        });
        if replaced != self.store.search.read(cx).query() {
            self.set_search(replaced, cx);
        }
        input.update(cx, |state, cx| state.focus(window, cx));
    }

    /// Whether the header button is currently expanded into the search field.
    pub(crate) fn is_search_open(&self) -> bool {
        self.search_open
    }

    /// Expands the header button into the search field and focuses it.
    pub(crate) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_open || self.is_modal_open(cx) {
            return;
        }
        self.search_open = true;
        self.focus = None;

        self.tooltip.update(cx, |slot, cx| {
            slot.hovered = false;
            slot.label = None;
            cx.notify();
        });

        self.load_accounts(cx);

        let input = if let Some(input) = &self.search_input {
            input.clone()
        } else {
            let input = cx.new(|cx| {
                gpui_base::input::InputState::new(window, cx)
                    .placeholder("Search projects…  #tag  @author  @me  @sort:")
            });
            cx.subscribe(
                &input,
                |this, input, event: &gpui_base::input::InputEvent, cx| {
                    if matches!(event, gpui_base::input::InputEvent::Change) {
                        let value = input.read(cx).value().to_string();
                        if value != this.store.search.read(cx).query() {
                            this.set_search(value, cx);
                        }
                    }
                },
            )
            .detach();
            self.search_input = Some(input.clone());
            input
        };

        input.update(cx, |input, cx| input.focus(window, cx));
    }

    /// Collapses the search field back to the header button.
    ///
    /// The query is kept, so the grid stays filtered and reopening the field
    /// shows the same text. Clearing is an explicit action, not a side effect
    /// of closing.
    pub(crate) fn close_search(&mut self, cx: &mut Context<Self>) {
        if !self.search_open {
            return;
        }
        self.search_open = false;
        cx.notify();
    }

    /// Shows `page`, zero-based, of the current results, gliding the hero back
    /// to the top so the new page starts at its first card.
    pub(crate) fn set_page(&mut self, page: usize, cx: &mut Context<Self>) {
        if page == self.listing.page || self.is_modal_open(cx) {
            return;
        }
        self.listing.page = page;
        self.focus = None;
        self.target = px(0.0);
        self.load_projects(cx);
    }

    /// Opens the detail view for the project with `id`.
    ///
    /// Opens the project modal through `store.modals`; the modal host in
    /// [`render`](Render::render) paints it. Card focus is dropped so the grid
    /// does not keep a selection behind the modal.
    pub(crate) fn open_card(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.is_modal_open(cx) {
            return;
        }
        self.focus = None;
        self.viewed = None;
        let id = id.to_owned();
        let wanted = self
            .store
            .projects
            .read(cx)
            .all()
            .iter()
            .find(|project| project.id == id)
            .map_or_else(Vec::new, project_account_ids);
        self.store.modals.update(cx, |modals, cx| {
            modals.open(Modal::Project { project_id: id });
            cx.notify();
        });
        self.ensure_accounts(&wanted, cx);
    }

    /// Whether a modal is currently open, disabling the page behind it.
    pub(crate) fn is_modal_open(&self, cx: &gpui::App) -> bool {
        self.store.modals.read(cx).is_open()
    }

    /// Opens the sign-in modal.
    pub(crate) fn open_login(&mut self, cx: &mut Context<Self>) {
        if self.is_modal_open(cx) {
            return;
        }
        self.focus = None;
        self.store.modals.update(cx, |modals, cx| {
            modals.open(Modal::Login);
            cx.notify();
        });
    }

    /// Opens the create-project modal, closing the menu first.
    /// Creates an empty draft project, closing the menu first.
    ///
    /// There is no form: a new project is just an id the backend assigns, owned
    /// by the signed-in account and hidden from the public listing until it is
    /// published. The owner can open it from the grid, where its card is drawn
    /// with a dashed border.
    pub(crate) fn open_add_project(&mut self, cx: &mut Context<Self>) {
        self.account_menu_open = false;
        if self.is_modal_open(cx) {
            return;
        }
        self.focus = None;
        Self::create_draft(cx);
    }

    /// Sends the draft-create request and applies the outcome.
    fn create_draft(cx: &mut Context<Self>) {
        let handle = cx.entity();
        cx.spawn(async move |_, cx| {
            let outcome = crate::data::project_api::create_draft().await;
            cx.update(move |cx| {
                handle.update(cx, |this, cx| this.finish_draft(outcome, cx));
            });
        })
        .detach();
    }

    /// Applies a create outcome: refreshes the grid on success, toasts otherwise.
    fn finish_draft(
        &mut self,
        outcome: crate::data::project_api::CreateOutcome,
        cx: &mut Context<Self>,
    ) {
        use crate::data::project_api::CreateOutcome;
        match outcome {
            CreateOutcome::Created(project) => {
                let project = *project;
                self.listing.page = 0;
                let wanted = project_account_ids(&project);
                self.viewed = Some(project.clone());
                self.store.modals.update(cx, |modals, cx| {
                    modals.open(Modal::Project {
                        project_id: project.id,
                    });
                    cx.notify();
                });
                self.ensure_accounts(&wanted, cx);
                self.load_projects(cx);
            }
            CreateOutcome::Invalid(_) | CreateOutcome::Failed(_) => {
                web_sys::console::error_1(&"project create failed".into());
                self.show_toast("Could not create a new project", cx);
            }
        }
    }

    /// Resolves the accounts a project credits, so the modal can name them.
    ///
    /// Ids already cached, or already in flight, are skipped, so reopening the
    /// same project costs nothing.
    pub(crate) fn ensure_accounts(&self, ids: &[String], cx: &mut Context<Self>) {
        let accounts = self.store.accounts.clone();
        let missing = accounts.read(cx).missing(ids.iter().map(String::as_str));
        if missing.is_empty() {
            return;
        }
        accounts.update(cx, |accounts, _| accounts.begin_loading(&missing));

        cx.spawn(async move |_, cx| {
            let outcome = crate::data::account_api::fetch_accounts(&missing).await;
            accounts.update(cx, |accounts, cx| {
                match outcome {
                    Ok(found) => accounts.insert_all(found),
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("account lookup failed: {error}").into(),
                        );
                        for id in &missing {
                            accounts.abandon(id);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Loads the signed-in account's passkeys, once.
    pub(crate) fn load_passkeys(&mut self, cx: &mut Context<Self>) {
        let slot = self.store.passkeys.clone();
        if slot.read(cx).is_loading() {
            return;
        }
        slot.update(cx, |slot, _| slot.begin_loading());
        cx.spawn(async move |_, cx| {
            let outcome = crate::data::passkey_api::fetch_passkeys().await;
            slot.update(cx, |slot, cx| {
                match outcome {
                    Ok(rows) => slot.finish_loading(rows),
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("passkey lookup failed: {error}").into(),
                        );
                        slot.abandon();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Loads the OAuth providers linked to the signed-in account, once.
    pub(crate) fn load_linked_providers(&mut self, cx: &mut Context<Self>) {
        let slot = self.store.linked_providers.clone();
        if slot.read(cx).is_loading() {
            return;
        }
        slot.update(cx, |slot, _| slot.begin_loading());
        cx.spawn(async move |_, cx| {
            let outcome = crate::data::auth_api::fetch_linked_providers().await;
            slot.update(cx, |slot, cx| {
                match outcome {
                    Ok(providers) => slot.finish_loading(providers),
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("linked provider lookup failed: {error}").into(),
                        );
                        slot.abandon();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Starts linking an OAuth provider to the signed-in account.
    ///
    /// The browser leaves for the provider; the callback links the provider
    /// because the request carried the session cookie.
    pub(crate) fn start_provider_link(provider: Provider, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            if let Err(error) = crate::data::auth_api::start_oauth(provider).await {
                web_sys::console::error_1(&format!("provider link failed: {error}").into());
                cx.update(move |cx| {
                    if let Some(this) = this.upgrade() {
                        this.update(cx, |root, cx| {
                            root.show_toast("Could not start provider linking", cx);
                        });
                    }
                });
            }
        })
        .detach();
    }

    /// Unlinks an OAuth provider from the signed-in account, then refreshes
    /// the list.
    pub(crate) fn unlink_provider(provider: Provider, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            match crate::data::auth_api::unlink_provider(provider).await {
                Ok(()) => {
                    cx.update(move |cx| {
                        if let Some(this) = this.upgrade() {
                            this.update(cx, App::load_linked_providers);
                        }
                    });
                }
                Err(error) => {
                    web_sys::console::error_1(&format!("provider unlink failed: {error}").into());
                    cx.update(move |cx| {
                        if let Some(this) = this.upgrade() {
                            this.update(cx, |root, cx| {
                                root.show_toast("Could not unlink the provider", cx);
                            });
                        }
                    });
                }
            }
        })
        .detach();
    }

    /// Opens the inline name field for a new passkey.
    ///
    /// The field is prefilled with the label derived from the current device,
    /// so the common case is one click away while a custom name stays possible.
    /// The registration options are fetched now, before the click that opens the
    /// prompt, so that click still carries the user activation `WebAuthn` needs.
    pub(crate) fn start_passkey_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.passkey_name_edit.is_some() {
            return;
        }
        let input =
            cx.new(|cx| gpui_base::input::InputState::new(window, cx).placeholder("Passkey name"));
        input.update(cx, |input, cx| {
            input.set_value(crate::data::passkey_api::device_label(), window, cx);
            input.focus(window, cx);
        });
        cx.subscribe(
            &input,
            |this, _, event: &gpui_base::input::InputEvent, cx| {
                if matches!(event, gpui_base::input::InputEvent::PressEnter { .. }) {
                    this.confirm_add_passkey_from_gesture(cx);
                }
            },
        )
        .detach();
        self.passkey_name_edit = Some(input);
        self.fetch_passkey_options(cx);
        cx.notify();
    }

    /// Fetches the creation options in the background and stashes the outcome.
    fn fetch_passkey_options(&mut self, cx: &mut Context<Self>) {
        self.passkey_options = None;
        cx.spawn(async move |this, cx| {
            let options = crate::data::passkey_api::begin_registration().await;
            let _ = this.update(cx, move |app, cx| {
                if app.passkey_name_edit.is_some() {
                    app.passkey_options = Some(options);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Registers a passkey under the name typed into the inline field.
    ///
    /// An empty name falls back to the derived device label rather than sending
    /// a blank row.
    ///
    /// This is the click handler for the Create action, so it dispatches the
    /// ceremony synchronously: awaiting the options fetch here would spend the
    /// transient activation Firefox requires before the prompt can open. If the
    /// fetch has not landed yet the click restarts it, and the follow-up click
    /// that arrives once it has will run the ceremony.
    pub(crate) fn confirm_add_passkey_from_gesture(&mut self, cx: &mut Context<Self>) {
        let Some(options) = self.passkey_options.take() else {
            self.fetch_passkey_options(cx);
            cx.notify();
            return;
        };
        let Some(input) = self.passkey_name_edit.take() else {
            return;
        };
        let name = input.read(cx).value().trim().to_owned();
        let name = if name.is_empty() {
            crate::data::passkey_api::device_label()
        } else {
            name
        };
        cx.notify();
        let begin = match options {
            Ok(begin) => begin,
            Err(error) => {
                web_sys::console::error_1(&format!("passkey registration failed: {error}").into());
                self.show_toast(error, cx);
                self.fetch_passkey_options(cx);
                return;
            }
        };
        Self::run_passkey_ceremony(begin, name, cx);
    }

    /// Runs the ceremony for prefetched options, then reloads the list.
    fn run_passkey_ceremony(
        begin: crate::data::passkey_api::RegisterBegin,
        name: String,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let outcome = crate::data::passkey_api::finish_registration(&begin, &name).await;
            cx.update(move |cx| {
                let Some(this) = this.upgrade() else {
                    return;
                };
                this.update(cx, |root, cx| match outcome {
                    Ok(()) => root.load_passkeys(cx),
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("passkey registration failed: {error}").into(),
                        );
                        root.show_toast(error, cx);
                    }
                });
            });
        })
        .detach();
    }

    /// Closes the passkey name field without registering.
    pub(crate) fn cancel_passkey_name(&mut self, cx: &mut Context<Self>) {
        self.passkey_options = None;
        if self.passkey_name_edit.take().is_some() {
            cx.notify();
        }
    }

    /// Removes one passkey and refreshes the list.
    pub(crate) fn remove_passkey(&mut self, id: String, cx: &mut Context<Self>) {
        let slot = self.store.passkeys.clone();
        cx.spawn(
            async move |this, cx| match crate::data::passkey_api::delete_passkey(&id).await {
                Ok(()) => {
                    cx.update(move |cx| {
                        if let Some(this) = this.upgrade() {
                            this.update(cx, App::load_passkeys);
                        }
                    });
                }
                Err(error) => {
                    web_sys::console::error_1(&format!("passkey delete failed: {error}").into());
                    cx.update(move |cx| {
                        slot.update(cx, |_, cx| cx.notify());
                    });
                }
            },
        )
        .detach();
    }

    /// Closes whatever modal is open, if any.
    ///
    /// The closing modal is remembered so the host can keep painting it while
    /// its fade-out plays; closing again during that fade leaves it in place.
    /// Closing the project modal saves its camera and schedules the overlay's
    /// teardown once the fade finishes.
    pub(crate) fn close_modal(&mut self, cx: &mut Context<Self>) {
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

    /// Saves the camera and tears the overlay down when the project modal ends.
    ///
    /// `fade` keeps the canvas through the closing fade; a modal swap has no
    /// fade, so it shuts down immediately.
    fn detach_project_viewer(&mut self, cx: &mut Context<Self>, fade: bool) {
        let Modal::Project { project_id } = self.store.modals.read(cx).active().clone() else {
            return;
        };
        self.save_viewer_state(&project_id, cx);
        if fade {
            Self::schedule_viewer_shutdown(cx);
        } else {
            self.model_viewer.update(cx, |viewer, _| viewer.shutdown());
        }
    }

    /// Saves the open project's camera into the account's viewer preferences.
    ///
    /// Writes are serialized and coalesced: at most one PUT is in flight, and a
    /// save that arrives during it only updates the pending blob the running
    /// save picks up next. The pending blob is cleared once a PUT succeeds, so a
    /// failed save stays pending and an unchanged close retries it instead of
    /// treating the local blob as already saved.
    fn save_viewer_state(&mut self, project_id: &str, cx: &mut Context<Self>) {
        let Some(state) = self.model_viewer.read(cx).view_state() else {
            return;
        };
        let Some(account) = self.store.current_user.read(cx).account() else {
            return;
        };
        let preferences = crate::three_d_viewer::state::with_saved_view(
            &account.viewer_preferences,
            project_id,
            &state,
        );
        if self.viewer_save_pending.is_none()
            && self.viewer_save_acknowledged.as_deref() == Some(preferences.as_str())
        {
            return;
        }

        self.store.current_user.update(cx, |user, cx| {
            user.set_viewer_preferences(preferences.clone());
            cx.notify();
        });
        self.viewer_save_pending = Some(preferences);
        self.flush_viewer_preferences(cx);
    }

    /// Sends the pending viewer preferences unless a PUT is already in flight.
    ///
    /// On success the acknowledged blob advances to what was sent and, if the
    /// pending blob changed meanwhile, the newest pending blob is sent next. On
    /// failure the pending blob is kept so a later save can retry it.
    fn flush_viewer_preferences(&mut self, cx: &mut Context<Self>) {
        if self.viewer_save_in_flight {
            return;
        }
        let Some(preferences) = self.viewer_save_pending.clone() else {
            return;
        };
        self.viewer_save_in_flight = true;
        cx.spawn(async move |this, cx| {
            let outcome = crate::data::auth_api::update_viewer_preferences(&preferences).await;
            if let Err(error) = &outcome {
                web_sys::console::error_1(
                    &format!("viewer preference save failed: {error}").into(),
                );
            }
            let _ = this.update(cx, |this, cx| {
                this.viewer_save_in_flight = false;
                if outcome.is_ok() {
                    this.viewer_save_acknowledged = Some(preferences.clone());
                    if this.viewer_save_pending.as_deref() == Some(preferences.as_str()) {
                        this.viewer_save_pending = None;
                    }
                    this.flush_viewer_preferences(cx);
                }
            });
        })
        .detach();
    }

    /// Tears the overlay down once the project modal's fade-out has finished.
    fn schedule_viewer_shutdown(cx: &mut Context<Self>) {
        let handle = cx.entity();
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(MODAL_FADE_DURATION).await;
            cx.update(move |cx| {
                handle.update(cx, |this, cx| {
                    if !matches!(this.store.modals.read(cx).active(), Modal::Project { .. }) {
                        this.model_viewer.update(cx, |viewer, _| viewer.shutdown());
                    }
                });
            });
        })
        .detach();
    }

    /// Starts inline editing of the signed-in account's bio.
    ///
    /// The textarea is seeded with the current bio and focused, so typing
    /// starts immediately. Enter submits; Escape cancels.
    pub(crate) fn start_bio_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.bio_edit.is_some() {
            return;
        }
        let Some(account) = self.store.current_user.read(cx).account() else {
            return;
        };
        let bio = account.bio.clone();

        let input = cx.new(|cx| gpui_base::input::TextareaState::new(window, cx).auto_grow(1, 4));
        input.update(cx, |input, cx| {
            input.set_submit_on_enter(true, cx);
            input.set_value(bio, window, cx);
            input.focus(window, cx);
        });
        cx.subscribe(
            &input,
            |this, _, event: &gpui_base::input::InputEvent, cx| {
                if matches!(
                    event,
                    gpui_base::input::InputEvent::PressEnter { shift: false, .. }
                ) {
                    this.save_bio(cx);
                }
            },
        )
        .detach();
        cx.observe_in(&input, window, |_, input, window, cx| {
            let value = input.read(cx).value();
            if value.chars().count() > shared::validation::MAX_BIO_LENGTH {
                let clamped: String = value
                    .chars()
                    .take(shared::validation::MAX_BIO_LENGTH)
                    .collect();
                let cursor =
                    bio_cursor_position(&clamped, input.read(cx).cursor().min(clamped.len()));
                window.defer(cx, move |window, cx| {
                    input.update(cx, |input, cx| {
                        input.set_value(clamped, window, cx);
                        input.set_cursor_position(cursor, window, cx);
                    });
                });
            }
            cx.notify();
        })
        .detach();
        self.bio_edit = Some(input);
        cx.notify();
    }

    /// Saves the bio being edited, closing the inline editor first.
    ///
    /// A bio over the shared limit is rejected locally, with a toast, so the
    /// textarea stays open instead of sending a doomed request.
    pub(crate) fn save_bio(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.bio_edit.take() else {
            return;
        };
        let bio = input.read(cx).value().to_string();
        if shared::validation::exceeds(&bio, shared::validation::MAX_BIO_LENGTH) {
            self.bio_edit = Some(input);
            self.show_toast(shared::validation::bio_too_long_message(), cx);
            return;
        }

        let handle = cx.entity();
        let current_user = self.store.current_user.clone();
        cx.spawn(async move |_, cx| {
            let result = crate::data::auth_api::update_bio(&bio).await;
            cx.update(move |cx| {
                handle.update(cx, |this, cx| match result {
                    Ok(()) => {
                        current_user.update(cx, |user, cx| {
                            user.set_bio(bio);
                            cx.notify();
                        });
                        cx.notify();
                    }
                    Err(error) => {
                        web_sys::console::error_1(&format!("save bio failed: {error}").into());
                        this.show_toast("Could not save your bio", cx);
                    }
                });
            });
        })
        .detach();
        cx.notify();
    }

    /// Abandons the bio edit without saving.
    pub(crate) fn cancel_bio_edit(&mut self, cx: &mut Context<Self>) {
        if self.bio_edit.take().is_some() {
            cx.notify();
        }
    }

    /// Starts inline editing of a project title.
    ///
    /// The input is seeded with the current title and focused, so typing starts
    /// immediately. Enter submits; Escape cancels.
    pub(crate) fn start_title_edit(
        &mut self,
        project_id: String,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.title_edit.is_some() {
            return;
        }
        self.end_authors_edit(cx);

        let input = cx.new(|cx| gpui_base::input::InputState::new(window, cx));
        input.update(cx, |input, cx| {
            input.set_submit_on_enter(true, cx);
            input.set_value(title, window, cx);
            input.focus(window, cx);
        });
        cx.subscribe(
            &input,
            |this, _, event: &gpui_base::input::InputEvent, cx| {
                if matches!(
                    event,
                    gpui_base::input::InputEvent::PressEnter { shift: false, .. }
                ) {
                    this.save_title(cx);
                }
            },
        )
        .detach();
        cx.observe_in(&input, window, |_, input, window, cx| {
            let value = input.read(cx).value();
            if shared::validation::exceeds(&value, shared::validation::MAX_TITLE_LENGTH) {
                let clamped: String = value
                    .chars()
                    .take(shared::validation::MAX_TITLE_LENGTH)
                    .collect();
                window.defer(cx, move |window, cx| {
                    input.update(cx, |input, cx| input.set_value(clamped, window, cx));
                });
            }
            cx.notify();
        })
        .detach();

        self.title_edit = Some(input);
        self.title_edit_project = Some(project_id);
        cx.notify();
    }

    /// Saves the project title being edited, closing the inline editor first.
    ///
    /// A title over the shared limit is rejected locally, with a toast, so the
    /// input stays open instead of sending a doomed request.
    pub(crate) fn save_title(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.title_edit.take() else {
            return;
        };
        let Some(project_id) = self.title_edit_project.take() else {
            return;
        };
        let title = input.read(cx).value().to_string();
        if shared::validation::exceeds(&title, shared::validation::MAX_TITLE_LENGTH) {
            self.title_edit = Some(input);
            self.title_edit_project = Some(project_id);
            self.show_toast(shared::validation::title_too_long_message(), cx);
            return;
        }

        let handle = cx.entity();
        let projects = self.store.projects.clone();
        cx.spawn(async move |_, cx| {
            let result = crate::data::project_api::update_title(&project_id, &title).await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| match result {
                    Ok(()) => {
                        projects.update(cx, |projects, cx| {
                            projects.set_title(&project_id, title.clone());
                            cx.notify();
                        });
                        if let Some(viewed) = this.viewed.as_mut()
                            && viewed.id == project_id
                        {
                            viewed.title = title;
                        }
                        cx.notify();
                    }
                    Err(error) => {
                        web_sys::console::error_1(&format!("save title failed: {error}").into());
                        this.show_toast("Could not save the project title", cx);
                    }
                });
            });
        })
        .detach();
        cx.notify();
    }

    /// Abandons the title edit without saving.
    pub(crate) fn cancel_title_edit(&mut self, cx: &mut Context<Self>) {
        self.title_edit_project = None;
        if self.title_edit.take().is_some() {
            cx.notify();
        }
    }

    /// Starts editing the project's credited authors.
    ///
    /// The accounts listing is requested here so the picker opens with names
    /// ready, and any title edit closes because the two share the modal.
    pub(crate) fn begin_authors_edit(&mut self, cx: &mut Context<Self>) {
        self.authors = AuthorsMode::Editing;
        self.authors_query.clear();
        self.tag_picker_open = false;
        self.tag_query.clear();
        self.title_edit = None;
        self.title_edit_project = None;
        self.load_accounts(cx);
        cx.notify();
    }

    /// Leaves the authors edit mode without touching the saved authors.
    pub(crate) fn end_authors_edit(&mut self, cx: &mut Context<Self>) {
        let was_active = self.authors.is_editing();
        self.authors = AuthorsMode::View;
        self.authors_query.clear();
        if was_active {
            cx.notify();
        }
    }

    /// Opens the people picker over the project modal and focuses its search.
    pub(crate) fn open_authors_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.authors.is_editing() {
            return;
        }
        self.authors = AuthorsMode::Picking;
        self.authors_query.clear();
        self.load_accounts(cx);

        let input = if let Some(input) = &self.authors_search {
            input.clone()
        } else {
            let input = cx.new(|cx| {
                gpui_base::input::InputState::new(window, cx)
                    .placeholder("Search people by name or username...")
            });
            cx.subscribe(
                &input,
                |this, input, event: &gpui_base::input::InputEvent, cx| {
                    if matches!(event, gpui_base::input::InputEvent::Change) {
                        this.authors_query = input.read(cx).value().to_string();
                        cx.notify();
                    }
                },
            )
            .detach();
            self.authors_search = Some(input.clone());
            input
        };
        input.update(cx, |input, cx| {
            input.set_value(String::new(), window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    /// Hides the people picker, keeping the authors edit mode open.
    pub(crate) fn close_authors_picker(&mut self, cx: &mut Context<Self>) {
        if !self.authors.is_picking() {
            return;
        }
        self.authors = AuthorsMode::Editing;
        self.authors_query.clear();
        cx.notify();
    }

    /// Fetches the public account listing once, for the author picker.
    pub(crate) fn load_accounts(&mut self, cx: &mut Context<Self>) {
        if self.store.accounts.read(cx).is_listing_requested() {
            return;
        }
        self.store
            .accounts
            .update(cx, |accounts, _| accounts.begin_listing());
        let handle = cx.entity();
        let accounts = self.store.accounts.clone();
        cx.spawn(async move |_, cx| {
            let outcome = crate::data::account_api::fetch_all_accounts().await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| {
                    match outcome {
                        Ok(found) => accounts.update(cx, |accounts, cx| {
                            accounts.insert_all(found);
                            cx.notify();
                        }),
                        Err(error) => {
                            web_sys::console::error_1(
                                &format!("account listing failed: {error}").into(),
                            );
                            this.store
                                .accounts
                                .update(cx, |accounts, _| accounts.abandon_listing());
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// Credits `account_id` on the project, unless it is already credited.
    pub(crate) fn add_collaborator(
        &mut self,
        project_id: String,
        account_id: String,
        cx: &mut Context<Self>,
    ) {
        let mut collaborators = self.project_collaborators(&project_id, cx);
        if collaborators.iter().any(|id| id == &account_id) {
            return;
        }
        collaborators.push(account_id);
        self.set_collaborators(project_id, collaborators, cx);
    }

    /// Removes `account_id` from the project's credited authors.
    pub(crate) fn remove_collaborator(
        &mut self,
        project_id: String,
        account_id: &str,
        cx: &mut Context<Self>,
    ) {
        let mut collaborators = self.project_collaborators(&project_id, cx);
        collaborators.retain(|id| id != account_id);
        self.set_collaborators(project_id, collaborators, cx);
    }

    /// Fetches the tag catalog once, for the badges and the picker.
    pub(crate) fn load_tags(&self, cx: &mut Context<Self>) {
        {
            let tags = self.store.tags.read(cx);
            if tags.is_loading() || tags.is_loaded() {
                return;
            }
        }
        self.store.tags.update(cx, |tags, _| tags.begin_loading());

        let tags = self.store.tags.clone();
        cx.spawn(async move |_, cx| {
            let outcome = crate::data::tag_api::fetch_tags().await;
            cx.update(move |cx| {
                tags.update(cx, |tags, cx| {
                    match outcome {
                        Ok(found) => tags.set(found),
                        Err(error) => {
                            web_sys::console::error_1(
                                &format!("tag listing failed: {error}").into(),
                            );
                            tags.finish();
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// Reads the tags attached to the project with `project_id`.
    fn project_tags(&self, project_id: &str, cx: &Context<Self>) -> Vec<String> {
        self.store
            .projects
            .read(cx)
            .all()
            .iter()
            .find(|project| project.id == project_id)
            .map(|project| project.tags.clone())
            .or_else(|| {
                self.viewed
                    .as_ref()
                    .filter(|project| project.id == project_id)
                    .map(|project| project.tags.clone())
            })
            .unwrap_or_default()
    }

    /// Saves a complete tag list and updates the open modal at once.
    ///
    /// The store changes before the request so a second pick builds on the
    /// first instead of replacing it; a failure restores the previous list.
    fn set_tags(&mut self, id: String, tags: Vec<String>, cx: &mut Context<Self>) {
        let previous = self.project_tags(&id, cx);
        self.store.projects.update(cx, |projects, cx| {
            projects.set_tags(&id, tags.clone());
            cx.notify();
        });
        if let Some(viewed) = self.viewed.as_mut()
            && viewed.id == id
        {
            viewed.tags.clone_from(&tags);
        }
        cx.notify();

        let handle = cx.entity();
        let projects = self.store.projects.clone();
        cx.spawn(async move |_, cx| {
            let result = crate::data::project_api::update_tags(&id, &tags).await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| match result {
                    Ok(()) => cx.notify(),
                    Err(error) => {
                        web_sys::console::error_1(&format!("tag update failed: {error}").into());
                        projects.update(cx, |projects, cx| {
                            projects.set_tags(&id, previous.clone());
                            cx.notify();
                        });
                        if let Some(viewed) = this.viewed.as_mut()
                            && viewed.id == id
                        {
                            viewed.tags = previous;
                        }
                        this.show_toast("Could not update the tags", cx);
                    }
                });
            });
        })
        .detach();
    }

    /// Attaches `tag_id` to the project, unless it is already attached.
    pub(crate) fn add_tag(&mut self, project_id: String, tag_id: String, cx: &mut Context<Self>) {
        let mut tags = self.project_tags(&project_id, cx);
        if tags.iter().any(|id| id == &tag_id) {
            return;
        }
        if tags.len() >= shared::tags::MAX_TAGS_PER_PROJECT {
            self.show_toast(
                format!(
                    "A project can have at most {} tags",
                    shared::tags::MAX_TAGS_PER_PROJECT
                ),
                cx,
            );
            return;
        }
        tags.push(tag_id);
        self.set_tags(project_id, tags, cx);
    }

    /// Detaches `tag_id` from the project.
    pub(crate) fn remove_tag(&mut self, project_id: String, tag_id: &str, cx: &mut Context<Self>) {
        let mut tags = self.project_tags(&project_id, cx);
        tags.retain(|id| id != tag_id);
        self.set_tags(project_id, tags, cx);
    }

    /// Creates a tag from `label` and attaches it to the project.
    ///
    /// Creation is idempotent, so a name that already exists resolves to the
    /// stored tag and is attached instead.
    pub(crate) fn create_and_add_tag(project_id: String, label: String, cx: &mut Context<Self>) {
        let handle = cx.entity();
        cx.spawn(async move |_, cx| {
            let outcome = crate::data::tag_api::create_tag(&label).await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| match outcome {
                    Ok(tag) => {
                        let tag_id = tag.id.clone();
                        this.store.tags.update(cx, |tags, cx| {
                            tags.insert(tag);
                            cx.notify();
                        });
                        this.add_tag(project_id, tag_id, cx);
                    }
                    Err(message) => {
                        web_sys::console::error_1(&format!("tag create failed: {message}").into());
                        this.show_toast(message, cx);
                    }
                });
            });
        })
        .detach();
    }

    /// Opens the tag picker over the project modal and focuses its search.
    pub(crate) fn open_tag_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tag_picker_open {
            return;
        }
        if !matches!(self.store.modals.read(cx).active(), Modal::Project { .. }) {
            return;
        }
        self.end_authors_edit(cx);
        self.tag_picker_open = true;
        self.tag_query.clear();
        self.load_tags(cx);

        let input = if let Some(input) = &self.tag_search {
            input.clone()
        } else {
            let input = cx.new(|cx| {
                gpui_base::input::InputState::new(window, cx)
                    .placeholder("Search tags or type a new name...")
            });
            cx.subscribe(
                &input,
                |this, input, event: &gpui_base::input::InputEvent, cx| {
                    if matches!(event, gpui_base::input::InputEvent::Change) {
                        this.tag_query = input.read(cx).value().to_string();
                        cx.notify();
                    }
                },
            )
            .detach();
            self.tag_search = Some(input.clone());
            input
        };
        input.update(cx, |input, cx| {
            input.set_value(String::new(), window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    /// Hides the tag picker, keeping the tags already attached.
    pub(crate) fn close_tag_picker(&mut self, cx: &mut Context<Self>) {
        if !self.tag_picker_open {
            return;
        }
        self.tag_picker_open = false;
        self.tag_query.clear();
        cx.notify();
    }

    /// Loads the open project's IFC versions.
    ///
    /// The listing omits versions, so the card fetches them when the modal
    /// opens. The slice ignores a reply for a project that is no longer open.
    pub(crate) fn load_versions(&mut self, project_id: &str, cx: &mut Context<Self>) {
        let versions = self.store.versions.clone();
        {
            let state = versions.read(cx);
            if state.is_loading() && state.belongs_to(project_id) {
                return;
            }
        }
        versions.update(cx, |versions, _| versions.begin(project_id));
        let project_id = project_id.to_owned();
        cx.spawn(async move |_, cx| {
            let outcome = crate::data::project_api::fetch_versions(&project_id).await;
            cx.update(move |cx| {
                versions.update(cx, move |versions, cx| {
                    match outcome {
                        Ok(found) => versions.set(&project_id, found),
                        Err(error) => {
                            web_sys::console::error_1(
                                &format!("version fetch failed: {error}").into(),
                            );
                            versions.finish(&project_id, Some(error));
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// Retries the versions fetch for the project modal that is open.
    pub(crate) fn retry_versions(&mut self, cx: &mut Context<Self>) {
        let project_id = match self.store.modals.read(cx).active() {
            Modal::Project { project_id } => project_id.clone(),
            _ => return,
        };
        self.load_versions(&project_id, cx);
    }

    /// Renders `version_id` in the project modal's Model tile.
    ///
    /// The versions card keeps the selected row's border in the primary colour;
    /// the tile reloads whenever the selection changes. `None` follows the
    /// newest version, so a later upload becomes the rendered one.
    pub(crate) fn select_version(&mut self, version_id: Option<String>, cx: &mut Context<Self>) {
        if self.selected_version == version_id {
            return;
        }
        self.selected_version = version_id;
        cx.notify();
    }

    /// Asks for confirmation before deleting a version.
    ///
    /// The first click arms the row and shows a red Confirm label; a second
    /// click within [`VERSION_DELETE_CONFIRM_TIMEOUT`] deletes it. Clicking
    /// another version's delete action re-arms that row instead.
    pub(crate) fn request_version_delete(
        &mut self,
        project_id: String,
        version_id: String,
        cx: &mut Context<Self>,
    ) {
        if self.version_delete_pending.as_deref() == Some(version_id.as_str()) {
            self.version_delete_pending = None;
            cx.notify();
            Self::delete_version(project_id, version_id, cx);
            return;
        }

        self.version_delete_pending = Some(version_id.clone());
        cx.notify();

        let handle = cx.entity();
        cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(VERSION_DELETE_CONFIRM_TIMEOUT)
                .await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| {
                    if this.version_delete_pending.as_deref() == Some(version_id.as_str()) {
                        this.version_delete_pending = None;
                        cx.notify();
                    }
                });
            });
        })
        .detach();
    }

    /// Deletes one IFC version, then refreshes the list.
    pub(crate) fn delete_version(project_id: String, version_id: String, cx: &mut Context<Self>) {
        let handle = cx.entity();
        cx.spawn(async move |_, cx| {
            let result = crate::data::project_api::delete_version(&project_id, &version_id).await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| match result {
                    Ok(()) => {
                        this.load_versions(&project_id, cx);
                        this.show_toast("Version deleted", cx);
                    }
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("version delete failed: {error}").into(),
                        );
                        this.show_toast("Could not delete the version", cx);
                    }
                });
            });
        })
        .detach();
    }

    /// Opens the inline version field for a new IFC upload.
    ///
    /// The file picker opens only after this step, so the chosen file can be
    /// labelled with the version number typed here. Enter confirms it.
    pub(crate) fn start_version_input(
        &mut self,
        project_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(input) = &self.version_edit {
            input.update(cx, |input, cx| input.focus(window, cx));
            return;
        }
        let input = cx.new(|cx| {
            gpui_base::input::InputState::new(window, cx).placeholder("Version (e.g. 1.0.0)")
        });
        input.update(cx, |input, cx| {
            input.set_submit_on_enter(true, cx);
            input.focus(window, cx);
        });
        cx.subscribe(
            &input,
            |this, _, event: &gpui_base::input::InputEvent, cx| {
                if matches!(
                    event,
                    gpui_base::input::InputEvent::PressEnter { shift: false, .. }
                ) {
                    this.confirm_version_upload(cx);
                }
            },
        )
        .detach();
        self.version_edit = Some(input);
        self.version_edit_project = Some(project_id.to_owned());
        cx.notify();
    }

    /// Opens the file picker for the version named in the inline field.
    ///
    /// The field stays open until a file is actually chosen, so dismissing the
    /// picker lets the user retry without retyping the version.
    pub(crate) fn confirm_version_upload(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.version_edit.clone() else {
            return;
        };
        let Some(project_id) = self.version_edit_project.clone() else {
            return;
        };
        let version = input.read(cx).value().trim().to_owned();
        let handle = cx.entity();
        let app = cx.to_async();
        crate::file_picker::pick_file(".ifc", move |file| {
            app.update(move |cx| {
                handle.update(cx, move |root, cx| {
                    root.finish_version_pick(project_id, version, file, cx);
                });
            });
        });
    }

    /// Closes the version field without starting an upload.
    pub(crate) fn cancel_version_upload(&mut self, cx: &mut Context<Self>) {
        if self.version_edit.take().is_some() {
            self.version_edit_project = None;
            cx.notify();
        }
    }

    /// Opens the typed-name confirmation for deleting the open project.
    pub(crate) fn start_project_delete(
        &mut self,
        project_id: String,
        confirm_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project_delete.is_some() {
            return;
        }

        self.tag_picker_open = false;
        self.tag_query.clear();
        self.authors = AuthorsMode::View;
        self.authors_query.clear();
        self.title_edit = None;
        self.title_edit_project = None;
        self.version_edit = None;
        self.version_edit_project = None;
        self.version_delete_pending = None;

        let input =
            cx.new(|cx| gpui_base::input::InputState::new(window, cx).placeholder("Project name"));
        input.update(cx, |input, cx| {
            input.set_submit_on_enter(true, cx);
            input.focus(window, cx);
        });
        cx.subscribe(
            &input,
            |this, _, event: &gpui_base::input::InputEvent, cx| {
                if matches!(
                    event,
                    gpui_base::input::InputEvent::PressEnter { shift: false, .. }
                ) {
                    this.confirm_project_delete(cx);
                }
            },
        )
        .detach();
        cx.observe_in(&input, window, |_, _, _, cx| cx.notify())
            .detach();

        self.project_delete = Some(ProjectDelete {
            project_id,
            confirm_name,
            input,
        });
        cx.notify();
    }

    /// Deletes the project once the typed name matches its name.
    pub(crate) fn confirm_project_delete(&mut self, cx: &mut Context<Self>) {
        let Some(delete) = self.project_delete.as_ref() else {
            return;
        };
        if delete.input.read(cx).value() != delete.confirm_name.as_str() {
            return;
        }
        let project_id = delete.project_id.clone();
        self.project_delete = None;
        cx.notify();

        let handle = cx.entity();
        cx.spawn(async move |_, cx| {
            let result = crate::data::project_api::delete_project(&project_id).await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| match result {
                    Ok(()) => {
                        this.viewed = None;
                        this.close_modal(cx);
                        this.load_projects(cx);
                        this.show_toast("Project deleted", cx);
                    }
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("project delete failed: {error}").into(),
                        );
                        this.show_toast("Could not delete the project", cx);
                    }
                });
            });
        })
        .detach();
    }

    /// Closes the delete confirmation without deleting anything.
    pub(crate) fn cancel_project_delete(&mut self, cx: &mut Context<Self>) {
        if self.project_delete.take().is_some() {
            cx.notify();
        }
    }

    /// Stores the chosen file under the typed version and starts the upload.
    fn finish_version_pick(
        &mut self,
        project_id: String,
        version: String,
        file: web_sys::File,
        cx: &mut Context<Self>,
    ) {
        self.version_edit = None;
        self.version_edit_project = None;
        cx.notify();
        self.upload_version(project_id, version, file, cx);
    }

    /// Uploads a picked IFC file as a new version of the open project.
    ///
    /// `version` is the label typed in the inline field; an empty string lets
    /// the backend default it to `1.0.0`. The list is refetched after a
    /// successful upload, since the server assigns the version id and timestamp.
    pub(crate) fn upload_version(
        &mut self,
        project_id: String,
        version: String,
        file: web_sys::File,
        cx: &mut Context<Self>,
    ) {
        let name = file.name();
        if !name.to_lowercase().ends_with(".ifc") {
            self.show_toast("IFC file must have a .ifc extension", cx);
            return;
        }
        #[allow(clippy::cast_precision_loss)]
        if file.size() > shared::validation::MAX_IFC_SIZE_BYTES as f64 {
            self.show_toast("IFC model must be 25 MiB or smaller", cx);
            return;
        }

        self.show_toast(format!("Uploading {name}..."), cx);
        let uploaded_name = name.clone();
        let handle = cx.entity();
        cx.spawn(async move |_, cx| {
            let result =
                crate::data::project_api::upload_version(&project_id, &version, &file).await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| match result {
                    Ok(()) => {
                        this.load_versions(&project_id, cx);
                        this.show_toast(format!("Uploaded {uploaded_name}"), cx);
                    }
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("version upload failed: {error}").into(),
                        );
                        this.show_toast(format!("Could not upload {uploaded_name}: {error}"), cx);
                    }
                });
            });
        })
        .detach();
    }

    /// Reads the credited collaborators of the project with `project_id`.
    fn project_collaborators(&self, project_id: &str, cx: &Context<Self>) -> Vec<String> {
        self.store
            .projects
            .read(cx)
            .all()
            .iter()
            .find(|project| project.id == project_id)
            .map(|project| project.collaborator_ids.clone())
            .or_else(|| {
                self.viewed
                    .as_ref()
                    .filter(|project| project.id == project_id)
                    .map(|project| project.collaborator_ids.clone())
            })
            .unwrap_or_default()
    }

    /// Saves a complete collaborator list and updates the open modal at once.
    ///
    /// The store changes before the request so a second pick builds on the
    /// first instead of replacing it; a failure restores the previous list.
    fn set_collaborators(
        &mut self,
        id: String,
        collaborators: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        let previous = self.project_collaborators(&id, cx);
        self.store.projects.update(cx, |projects, cx| {
            projects.set_collaborators(&id, collaborators.clone());
            cx.notify();
        });
        if let Some(viewed) = self.viewed.as_mut()
            && viewed.id == id
        {
            viewed.collaborator_ids.clone_from(&collaborators);
        }
        cx.notify();

        let handle = cx.entity();
        let projects = self.store.projects.clone();
        cx.spawn(async move |_, cx| {
            let result = crate::data::project_api::update_collaborators(&id, &collaborators).await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| match result {
                    Ok(()) => cx.notify(),
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("collaborator update failed: {error}").into(),
                        );
                        projects.update(cx, |projects, cx| {
                            projects.set_collaborators(&id, previous.clone());
                            cx.notify();
                        });
                        if let Some(viewed) = this.viewed.as_mut()
                            && viewed.id == id
                        {
                            viewed.collaborator_ids = previous;
                        }
                        this.show_toast("Could not update the authors", cx);
                    }
                });
            });
        })
        .detach();
    }

    /// Publishes a draft or returns a published project to draft.
    ///
    /// The row is updated in place so the open modal keeps its content; the
    /// grid picks the change up on its next fetch.
    pub(crate) fn set_project_mode(
        &mut self,
        id: String,
        mode: crate::data::project::ProjectMode,
        cx: &mut Context<Self>,
    ) {
        let handle = cx.entity();
        let projects = self.store.projects.clone();
        cx.spawn(async move |_, cx| {
            let result = crate::data::project_api::set_mode(&id, mode).await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| match result {
                    Ok(()) => {
                        projects.update(cx, |projects, cx| {
                            projects.set_mode(&id, mode);
                            cx.notify();
                        });
                        if let Some(viewed) = this.viewed.as_mut()
                            && viewed.id == id
                        {
                            viewed.draft = mode.draft_flag();
                        }
                        if !mode.is_draft() {
                            this.title_edit = None;
                            this.title_edit_project = None;
                            this.end_authors_edit(cx);
                        }
                        this.show_toast(
                            format!(
                                "Project switched to {}",
                                mode.display_name().to_ascii_lowercase()
                            ),
                            cx,
                        );
                        cx.notify();
                    }
                    Err(error) => {
                        web_sys::console::error_1(&format!("status change failed: {error}").into());
                        this.show_toast("Could not change the project status", cx);
                    }
                });
            });
        })
        .detach();
        cx.notify();
    }

    /// Loads the signed-in account, if a session is present.
    ///
    /// The header swaps its sign-in button for the account menu once this
    /// resolves with an account, so the check runs once at startup. The cheap
    /// session probe runs first, so anonymous visitors never send the
    /// authenticated request at all.
    pub(crate) fn load_current_user(&mut self, cx: &mut Context<Self>) {
        self.store
            .current_user
            .update(cx, |user, _| user.begin_loading());

        let current_user = self.store.current_user.clone();
        cx.spawn(async move |_, cx| {
            let outcome = match crate::data::auth_api::has_session().await {
                Ok(true) => crate::data::auth_api::fetch_current_user().await,
                Ok(false) => Ok(None),
                Err(error) => Err(error),
            };
            current_user.update(cx, |user, cx| {
                match outcome {
                    Ok(account) => user.finish_loading(account),
                    Err(error) => {
                        web_sys::console::error_1(&format!("session check failed: {error}").into());
                        user.finish_loading(None);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Toggles the account menu open or shut.
    pub(crate) fn toggle_account_menu(&mut self, cx: &mut Context<Self>) {
        if self.is_modal_open(cx) {
            return;
        }
        self.account_menu_open = !self.account_menu_open;
        cx.notify();
    }

    /// Closes the account menu if it is showing.
    pub(crate) fn close_account_menu(&mut self, cx: &mut Context<Self>) {
        if self.account_menu_open {
            self.account_menu_open = false;
            cx.notify();
        }
    }

    /// Opens the signed-in account's own profile, closing the menu first.
    pub(crate) fn open_self_profile(&mut self, cx: &mut Context<Self>) {
        self.account_menu_open = false;
        let account = self
            .store
            .current_user
            .read(cx)
            .account()
            .cloned()
            .map(Box::new);
        self.profile_account = account.as_ref().map(|account| account.id.clone());
        let wanted: Vec<String> = self.profile_account.iter().cloned().collect();
        if self.is_modal_open(cx) {
            return;
        }
        self.focus = None;
        self.store.modals.update(cx, |modals, cx| {
            modals.open(Modal::Profile { account });
            cx.notify();
        });
        self.ensure_accounts(&wanted, cx);
        self.load_passkeys(cx);
        self.load_linked_providers(cx);
    }

    /// Filters the grid to the projects authored by the signed-in account.
    ///
    /// Mirrors the Leptos menu's `@author:` query, so the same text is typed
    /// into the search box.
    pub(crate) fn show_my_projects(&mut self, cx: &mut Context<Self>) {
        let Some(username) = self
            .store
            .current_user
            .read(cx)
            .account()
            .map(|account| account.username.clone())
        else {
            return;
        };
        self.account_menu_open = false;
        self.set_search(format!("@author:{username}"), cx);
    }

    /// Filters the grid to the signed-in account's favorites.
    ///
    /// Mirrors the Leptos menu's `@favorited_by:` query text.
    pub(crate) fn show_my_favorites(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self
            .store
            .current_user
            .read(cx)
            .account()
            .map(|account| account.id.clone())
        else {
            return;
        };
        self.account_menu_open = false;
        self.set_search(format!("@favorited_by:{id}"), cx);
    }

    /// Starts the chosen sign-in and marks it in flight until it resolves.
    ///
    /// OAuth leaves the page on success; the passkey flow reloads it. A failure
    /// clears the spinner and reports the error as a toast.
    pub(crate) fn start_login(&mut self, action: LoginAction, cx: &mut Context<Self>) {
        if self.pending_login.is_some() {
            return;
        }
        self.pending_login = Some(action);
        cx.notify();

        let handle = cx.entity();
        cx.spawn(async move |_, cx| {
            let outcome = match action {
                LoginAction::OAuth(provider) => crate::data::auth_api::start_oauth(provider).await,
                LoginAction::Passkey => crate::data::auth_api::login_with_passkey().await,
            };
            if let Err(error) = outcome {
                web_sys::console::error_1(&format!("failed to sign in: {error}").into());
                cx.update(move |cx| {
                    handle.update(cx, |root, cx| {
                        root.pending_login = None;
                        root.show_toast(format!("Sign-in failed: {error}"), cx);
                    });
                });
            }
        })
        .detach();
    }

    /// Clears the session on the backend and reloads the page signed out.
    pub(crate) fn logout(&mut self, _cx: &mut Context<Self>) {
        self.account_menu_open = false;
        let redirect_to = current_origin();
        crate::data::auth_api::logout(&redirect_to);
    }

    /// Shows a transient toast and hides it after [`TOAST_DURATION`].
    ///
    /// Replaces any toast already on screen. The hide runs on a spawned task so
    /// a newer toast shown in the meantime keeps its own timer: each hide is
    /// generation-checked against the message it was scheduled for.
    pub(crate) fn show_toast(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        let message = message.into();
        self.store.toasts.update(cx, |toasts, cx| {
            toasts.show(message.clone());
            cx.notify();
        });

        let toasts = self.store.toasts.clone();
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(TOAST_DURATION).await;
            toasts.update(cx, |toasts, cx| {
                if toasts.message() == message {
                    toasts.hide();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Opens the profile for the author with `account_id`.
    ///
    /// Opens the profile modal through `store.modals`. The account itself is not
    /// loaded yet — the accounts slice lands later — so the modal opens in its
    /// loading state. Card focus is dropped as in [`Self::open_card`].
    pub(crate) fn open_author(&mut self, account_id: &str, cx: &mut Context<Self>) {
        self.detach_project_viewer(cx, false);
        self.focus = None;
        self.viewed = None;
        self.profile_account = Some(account_id.to_owned());
        let wanted = [account_id.to_owned()];
        let is_self = self
            .store
            .current_user
            .read(cx)
            .account()
            .is_some_and(|account| account.id == account_id);
        self.store.modals.update(cx, |modals, cx| {
            modals.open(Modal::Profile { account: None });
            cx.notify();
        });
        self.ensure_accounts(&wanted, cx);
        if is_self {
            self.load_linked_providers(cx);
        }
    }

    /// Makes `index` the focused card, engaging keyboard navigation.
    pub(crate) fn focus_card(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.is_modal_open(cx) {
            return;
        }
        self.focus = Some(index);
        cx.notify();
    }

    /// Moves focus by `delta` cards, clamped to the page, then scrolls it into
    /// view.
    ///
    /// `delta` is in cards: `1`/`-1` move along a row, `columns`/`-columns` move
    /// a row at a time. Negative results clamp to the first card, and overshoot
    /// clamps to the last, so a jump never lands on an empty slot.
    pub(crate) fn move_focus(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(current) = self.focus else {
            return;
        };
        if self.card_count == 0 {
            return;
        }
        let last = self.card_count - 1;
        let next = current.saturating_add_signed(delta).min(last);
        self.focus = Some(next);
        self.scroll_into_view(next);
        cx.notify();
    }

    /// Jumps focus to the first card.
    pub(crate) fn focus_first(&mut self, cx: &mut Context<Self>) {
        if self.card_count == 0 {
            return;
        }
        self.focus = Some(0);
        self.scroll_into_view(0);
        cx.notify();
    }

    /// Jumps focus to the last card.
    pub(crate) fn focus_last(&mut self, cx: &mut Context<Self>) {
        if self.card_count == 0 {
            return;
        }
        let last = self.card_count - 1;
        self.focus = Some(last);
        self.scroll_into_view(last);
        cx.notify();
    }

    /// Adjusts the scroll target so card `index` sits inside the hero viewport.
    ///
    /// Card bounds are recorded in window space, so this compares them against
    /// the scroll handle's own viewport bounds. Moving the card up needs a
    /// larger target (scroll down); bringing it back up needs a smaller one.
    /// The margin keeps the card clear of the region's edges.
    fn scroll_into_view(&mut self, index: usize) {
        let top = self.card_tops.borrow().get(index).copied();
        let Some((card_top, card_bottom)) = top else {
            return;
        };

        let viewport = self.scroll_handle.bounds();
        let margin = px(CARD_SCROLL_MARGIN);
        let view_top = viewport.origin.y;
        let view_bottom = viewport.origin.y + viewport.size.height;
        let max = self.max_offset();
        let target = self.target;

        if card_top < view_top + margin {
            self.target = clamp_offset(target - (view_top + margin - card_top), max);
        } else if card_bottom > view_bottom - margin {
            self.target = clamp_offset(target + (card_bottom - (view_bottom - margin)), max);
        }
    }

    /// Toggles the signed-in user's favorite on a project.
    ///
    /// The backend returns the updated row, so the card can refresh in place
    /// without refetching the listing. Signed-out visitors get a toast and no
    /// request at all; a rejected request is also reported as a toast.
    pub(crate) fn toggle_favorite(&mut self, id: String, cx: &mut Context<Self>) {
        if self.store.current_user.read(cx).account().is_none() {
            self.show_toast("Sign in to favorite projects", cx);
            return;
        }

        let projects = self.store.projects.clone();

        cx.spawn(async move |this, cx| match toggle_favorite(&id).await {
            Ok(updated) => projects.update(cx, |projects, cx| {
                projects.replace(&updated);
                cx.notify();
            }),
            Err(_) => cx.update(move |cx| {
                let Some(this) = this.upgrade() else {
                    return;
                };
                this.update(cx, |root, cx| {
                    root.show_toast("Could not update favorites", cx);
                });
            }),
        })
        .detach();
    }

    /// Downloads the newest version of a project, refreshing its counter when
    /// the download was started. Projects without a version say so in a toast.
    pub(crate) fn download_latest_version(&mut self, id: String, cx: &mut Context<Self>) {
        let projects = self.store.projects.clone();

        cx.spawn(async move |this, cx| {
            match crate::data::project_api::download_latest_version(&id).await {
                Ok(Some(updated)) => projects.update(cx, |projects, cx| {
                    projects.replace(&updated);
                    cx.notify();
                }),
                Ok(None) => cx.update(move |cx| {
                    let Some(this) = this.upgrade() else {
                        return;
                    };
                    this.update(cx, |root, cx| {
                        root.show_toast("No version yet for this project", cx);
                    });
                }),
                Err(error) => {
                    web_sys::console::error_1(&format!("download failed: {error}").into());
                }
            }
        })
        .detach();
    }

    /// Highest offset the content allows, in pixels from the top.
    fn max_offset(&self) -> Pixels {
        self.scroll_handle.max_offset().y
    }
}

fn clamp_offset(offset: Pixels, max_offset: Pixels) -> Pixels {
    offset.clamp(px(0.0), max_offset.max(px(0.0)))
}

/// The current page's absolute origin, used as the post-logout return target.
fn current_origin() -> String {
    let Some(window) = web_sys::window() else {
        return "/".to_owned();
    };
    window
        .location()
        .origin()
        .map_or_else(|_| "/".to_owned(), |origin| format!("{origin}/"))
}

/// Search-text directives lifted into structured filters.
///
/// The account menu writes `@author:<name>` and `@favorited_by:<id>` into the
/// search box. A user may also type `#tag`, `@fav:<username>`, `@sort:<field>`,
/// `@order:<asc|desc>`, or `@me`. Parsing turns them into the backend's
/// `author`, `favorited_by`, `tag`, `sort`, and `order` parameters; the
/// remaining words stay as free text.
#[derive(Debug, Default, PartialEq, Eq)]
struct Directives {
    /// Free-text term with the directives removed.
    text: String,
    /// Author username from `@author:`.
    author: Option<String>,
    /// Account id from `@favorited_by:`.
    favorited_by: Option<String>,
    /// Username from `@fav:`, resolved to an account id at request time.
    favorite_username: Option<String>,
    /// Sort field from `@sort:`.
    sort: Option<String>,
    /// Sort direction from `@order:`.
    order: Option<String>,
    /// Whether `@me` narrowed the listing to the signed-in account.
    me: bool,
    /// Tag ids from `#tag` tokens, deduplicated.
    tags: Vec<String>,
}

impl Directives {
    /// Splits `raw` into the directives it carries and the leftover free text.
    fn parse(raw: &str) -> Self {
        let mut direct = Self::default();
        let mut words: Vec<&str> = Vec::new();

        for token in raw.split_whitespace() {
            if let Some(value) = token.strip_prefix("@author:") {
                direct.author = Some(value.to_owned()).filter(|value| !value.is_empty());
            } else if let Some(value) = token.strip_prefix("@favorited_by:") {
                direct.favorited_by = Some(value.to_owned()).filter(|value| !value.is_empty());
            } else if let Some(value) = token.strip_prefix("@fav:") {
                direct.favorite_username = Some(value.to_owned()).filter(|value| !value.is_empty());
            } else if let Some(value) = token.strip_prefix("@sort:") {
                direct.sort = Some(value.to_owned()).filter(|value| !value.is_empty());
            } else if let Some(value) = token.strip_prefix("@order:") {
                direct.order = Some(value.to_owned()).filter(|value| !value.is_empty());
            } else if token == "@me" {
                direct.me = true;
            } else if let Some(value) = token.strip_prefix('#') {
                if shared::tags::is_valid_tag_id(value) {
                    if !direct.tags.iter().any(|tag| tag == value) {
                        direct.tags.push(value.to_owned());
                    }
                } else {
                    words.push(token);
                }
            } else {
                words.push(token);
            }
        }

        direct.text = words.join(" ");
        direct
    }
}

/// A `#tag` or `@author` word the search caret sits in while typing.
///
/// `start` is the byte offset of the leading sigil and `end` one past the last
/// byte of the word, so the whole fragment can be replaced on accept. `prefix`
/// is the part typed after the sigil, used to filter candidates.
#[derive(Debug, PartialEq, Eq)]
struct SigilFragment {
    /// The leading `#` or `@`.
    sigil: char,
    /// Byte offset of the leading sigil.
    start: usize,
    /// Byte offset one past the last byte of the word.
    end: usize,
    /// Text between the sigil and the caret.
    prefix: String,
}

/// Finds the `#` word the caret is inside.
///
/// Returns `None` when the caret is not in a whitespace-delimited word that
/// begins with `#`, so ordinary queries do not open the suggestion menu.
fn tag_fragment(value: &str, cursor: usize) -> Option<SigilFragment> {
    sigil_fragment(value, cursor, '#')
}

/// Finds the `@` word the caret is inside, ignoring an `author:` prefix so
/// both `@zen` and `@author:zen` filter by the same username prefix.
fn author_fragment(value: &str, cursor: usize) -> Option<SigilFragment> {
    let mut fragment = sigil_fragment(value, cursor, '@')?;
    fragment.prefix = fragment
        .prefix
        .strip_prefix("author:")
        .unwrap_or(&fragment.prefix)
        .to_owned();
    Some(fragment)
}

/// Finds the `sigil` word the caret is inside.
fn sigil_fragment(value: &str, cursor: usize, sigil: char) -> Option<SigilFragment> {
    let cursor = cursor.min(value.len());
    if !value.is_char_boundary(cursor) {
        return None;
    }
    let before = &value[..cursor];

    let start = before
        .char_indices()
        .rev()
        .find(|(_, ch)| ch.is_whitespace())
        .map_or(0, |(index, ch)| index + ch.len_utf8());
    if !before[start..].starts_with(sigil) {
        return None;
    }

    let end = value[cursor..]
        .char_indices()
        .find(|(_, ch)| ch.is_whitespace())
        .map_or(value.len(), |(index, _)| cursor + index);

    Some(SigilFragment {
        sigil,
        start,
        end,
        prefix: before[start + sigil.len_utf8()..].to_owned(),
    })
}

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        shortcuts::clear();
        self.target = clamp_offset(self.target, self.max_offset());

        let modal_open = {
            let modals = self.store.modals.read(cx);
            modals.is_open()
        };
        if modal_open != self.modal_was_open {
            self.modal_was_open = modal_open;
            if modal_open {
                window.focus(&self.modal_focus, cx);
            } else {
                window.blur(cx);
            }
        }

        let observed_scroll = -self.scroll_handle.offset().y;
        if self
            .applied_scroll
            .get()
            .is_some_and(|applied| (observed_scroll - applied).abs() > px(SCROLL_SYNC_TOLERANCE))
        {
            self.target = observed_scroll;
        }

        let tooltip = &self.tooltip;

        let available = window.viewport_size().width;
        let inset = ((available - px(COLUMN_MAX_WIDTH)) / 2.0).max(px(FRAME_INSET));
        let content_width = available - inset * 2.0;
        let columns = crate::components::layout::hero::column_count(
            content_width - px(2.0 * crate::components::layout::hero::BAND_PADDING_X),
        );
        self.columns = columns;
        self.card_count = self.store.projects.read(cx).all().len();
        if self.focus.is_some_and(|index| index >= self.card_count) {
            self.focus = None;
        }
        self.card_tops.borrow_mut().clear();

        let from = observed_scroll;
        let target = self.target;
        let scroll_handle = self.scroll_handle.clone();
        let card_tops = self.card_tops.clone();
        let focus = self.focus;
        let search_bounds = self.search_bounds.clone();
        let account = self.store.current_user.read(cx).account().cloned();
        let suggestions = if self.search_open {
            self.build_search_suggestions(cx)
        } else {
            Vec::new()
        };

        div()
            .id("page")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(theme::BASE)
            .text_color(theme::SECONDARY)
            .font_family(theme::FONT_MONO)
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _window, cx| {
                    if this.account_menu_open {
                        this.close_account_menu(cx);
                    }
                    if !this.search_open {
                        return;
                    }
                    let inside = search_bounds
                        .get()
                        .is_some_and(|bounds| bounds.contains(&event.position));
                    if !inside {
                        this.close_search(cx);
                    }
                }),
            )
            .child(
                div()
                    .flex()
                    .w_full()
                    .flex_shrink_0()
                    .px(inset)
                    .child(header(
                        self.search_open,
                        self.search_input.as_ref(),
                        &self.search_bounds,
                        crate::components::layout::header::AccountSlot {
                            account: account.as_ref(),
                            menu_open: self.account_menu_open,
                            image_cache: &self.image_cache,
                        },
                        window,
                        cx,
                    )),
            )
            .child(
                div()
                    .id("hero-region")
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                        if this.is_modal_open(cx) {
                            return;
                        }
                        let delta = event.delta.pixel_delta(px(SCROLL_LINE_HEIGHT)).y;
                        let max = this.max_offset();
                        this.target = clamp_offset(this.target - delta, max);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .id("hero-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .px(inset)
                            .track_scroll(&scroll_handle)
                            .child(hero(
                                &self.store,
                                self.page(),
                                columns,
                                focus,
                                &card_tops,
                                window,
                                cx,
                            ))
                            .with_animation(
                                "hero-scroll",
                                Animation::new(SCROLL_DURATION).with_easing(ease_out_quint()),
                                {
                                    let scroll_handle = scroll_handle.clone();
                                    let applied_scroll = self.applied_scroll.clone();
                                    move |this, progress| {
                                        let offset = from + (target - from) * progress;
                                        scroll_handle.set_offset(point(px(0.0), -offset));
                                        applied_scroll.set(Some(offset));
                                        this
                                    }
                                },
                            ),
                    )
                    .child(
                        Scrollbar::vertical(&scroll_handle)
                            .mode(ScrollbarMode::Hover)
                            .styles(|styles| {
                                styles
                                    .thumb(|thumb| thumb.bg(theme::SECONDARY))
                                    .thumb_hover(|thumb| thumb.bg(theme::SECONDARY))
                                    .thumb_active(|thumb| thumb.bg(theme::SECONDARY))
                            }),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .px(inset)
                    .child(footer(window, cx)),
            )
            .child(search_suggestions_overlay(
                &suggestions,
                &self.image_cache,
                &self.search_bounds,
            ))
            .child(modal_host(self, window, cx))
            .child(tooltip_overlay(tooltip, window, cx))
            .child({
                let (message, visible) = {
                    let toasts = self.store.toasts.read(cx);
                    (toasts.message().to_owned(), toasts.is_visible())
                };
                toast_overlay(message, visible, window, cx)
            })
    }
}

/// Paints the search suggestion popover above the page.
///
/// The menu is drawn at the page level rather than inside the header so it
/// paints over the hero region that follows the header in the layout. It is
/// anchored just below the search field's last-measured bounds.
fn search_suggestions_overlay(
    suggestions: &[crate::components::layout::header::SearchSuggestion],
    image_cache: &Entity<gpui::RetainAllImageCache>,
    search_bounds: &Rc<Cell<Option<Bounds<Pixels>>>>,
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

/// Delay before the tooltip starts to appear once hovered.
const TOOLTIP_SHOW_DELAY: Duration = Duration::from_millis(300);

/// How long the tooltip takes to fade in or out.
const TOOLTIP_FADE_DURATION: Duration = Duration::from_millis(120);

/// Gap kept between a tooltip and the trigger it belongs to.
const TOOLTIP_GAP: f32 = 6.0;

/// Paints the tooltip requested by the currently hovered trigger, fading it in
/// and out.
///
/// The tooltip is deferred so it paints over the page, and anchored to the
/// trigger's bounds so its measured size puts it on the requested edge. When
/// that edge has no room left in the window, the anchor flips to the opposite
/// side instead of letting the label leave the viewport.
fn tooltip_overlay(
    tooltip: &Entity<ActiveTooltip>,
    window: &mut Window,
    cx: &mut Context<App>,
) -> impl IntoElement {
    let active = tooltip.read(cx).clone();

    let opacity = match &active.label {
        Some(_) if active.hovered => transition(
            "tooltip-opacity",
            1.0,
            Transition::new(TOOLTIP_FADE_DURATION)
                .delay(TOOLTIP_SHOW_DELAY)
                .easing(Easing::EaseOut),
            window,
            cx,
        ),
        Some(_) => transition(
            "tooltip-opacity",
            0.0,
            Transition::new(TOOLTIP_FADE_DURATION).easing(Easing::EaseIn),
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

/// Maps a byte offset in `text` to its zero-based LSP position.
///
/// Used to restore the caret after the bio editor trims text past the limit.
fn bio_cursor_position(text: &str, byte_offset: usize) -> gpui_base::input::Position {
    let mut line = 0u32;
    let mut character = 0u32;
    for (index, ch) in text.char_indices() {
        if index >= byte_offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            character = 0;
        } else {
            character += u32::try_from(ch.len_utf16()).unwrap_or_default();
        }
    }
    gpui_base::input::Position::new(line, character)
}

/// Every account id a project refers to: its owner, then its collaborators.
///
/// The owner is listed first because the authors card renders them first, and
/// both the project and profile views need the account behind each id.
fn project_account_ids(project: &crate::data::project::Project) -> Vec<String> {
    let mut ids = Vec::with_capacity(project.collaborator_ids.len() + 1);
    ids.push(project.author_id.clone());
    ids.extend(project.collaborator_ids.iter().cloned());
    ids
}

/// Paints the active modal over the page, or nothing when all are closed.
///
/// The host is the one place that maps a [`Modal`](modals::Modal) variant to a
/// concrete view, so the concrete modals stay unaware of the store. Each
/// modal's `on_close` routes back through [`App::close_modal`]. A [`Presence`]
/// fades the scrim and box in on open and keeps the last modal rendered while
/// it fades out after closing.
fn modal_host(app: &App, window: &mut Window, cx: &mut Context<App>) -> impl IntoElement {
    let store = &app.store;
    let active = store.modals.read(cx).active().clone();
    let open = !matches!(active, Modal::None);
    let presence = Presence::new("modal-presence", open)
        .transition(Transition::new(MODAL_FADE_DURATION).easing(Easing::EaseOut))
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
                    let authors = crate::components::ui::modals::project::AuthorsEditor {
                        editable,
                        editing: app.authors.is_editing(),
                        picker_open: app.authors.is_picking(),
                        search: app.authors_search.as_ref(),
                        query: &app.authors_query,
                        candidates: &candidates,
                    };
                    let tags = crate::components::ui::modals::project::TagEditor {
                        catalog: &tags,
                        picker_open: app.tag_picker_open,
                        search: app.tag_search.as_ref(),
                        query: &app.tag_query,
                    };
                    let delete = app.project_delete.as_ref().map(|delete| {
                        crate::components::ui::modals::project::DeleteEditor {
                            confirm_name: delete.confirm_name.as_str(),
                            input: &delete.input,
                            matched: delete.input.read(cx).value() == delete.confirm_name.as_str(),
                        }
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

#[cfg(test)]
mod directive_tests {
    use super::Directives;

    #[test]
    fn plain_text_is_kept_as_the_needle() {
        let parsed = Directives::parse("gear box");
        assert_eq!(parsed.text, "gear box");
        assert_eq!(parsed.author, None);
        assert_eq!(parsed.favorited_by, None);
    }

    #[test]
    fn author_directive_is_lifted_out() {
        let parsed = Directives::parse("@author:zenflow");
        assert_eq!(parsed.author.as_deref(), Some("zenflow"));
        assert_eq!(parsed.text, "");
    }

    #[test]
    fn favorited_by_directive_is_lifted_out() {
        let parsed = Directives::parse("@favorited_by:acct-1");
        assert_eq!(parsed.favorited_by.as_deref(), Some("acct-1"));
        assert_eq!(parsed.text, "");
    }

    #[test]
    fn fav_username_is_lifted_out() {
        let parsed = Directives::parse("@fav:zenflow");
        assert_eq!(parsed.favorite_username.as_deref(), Some("zenflow"));
        assert_eq!(parsed.favorited_by, None);
        assert_eq!(parsed.text, "");
    }

    #[test]
    fn sort_and_order_directives_are_lifted_out() {
        let parsed = Directives::parse("@sort:downloads @order:asc");
        assert_eq!(parsed.sort.as_deref(), Some("downloads"));
        assert_eq!(parsed.order.as_deref(), Some("asc"));
        assert_eq!(parsed.text, "");
    }

    #[test]
    fn me_directive_is_recognized() {
        let parsed = Directives::parse("box @me");
        assert!(parsed.me);
        assert_eq!(parsed.text, "box");
    }

    #[test]
    fn a_bare_at_sign_stays_as_text() {
        let parsed = Directives::parse("@");
        assert!(!parsed.me);
        assert_eq!(parsed.text, "@");
    }

    #[test]
    fn directives_combine_with_free_text() {
        let parsed = Directives::parse("bench @author:maker @favorited_by:acct-1");
        assert_eq!(parsed.text, "bench");
        assert_eq!(parsed.author.as_deref(), Some("maker"));
        assert_eq!(parsed.favorited_by.as_deref(), Some("acct-1"));
    }

    #[test]
    fn tag_tokens_are_lifted_into_the_filter() {
        let parsed = Directives::parse("gearbox #parametric #3d_model");
        assert_eq!(parsed.text, "gearbox");
        assert_eq!(parsed.tags, ["parametric", "3d_model"]);
    }

    #[test]
    fn repeated_tags_are_deduplicated() {
        let parsed = Directives::parse("#vehicle #vehicle #art");
        assert_eq!(parsed.tags, ["vehicle", "art"]);
    }

    #[test]
    fn non_slug_hash_tokens_stay_as_text() {
        let parsed = Directives::parse("C# #Not-A-Slug");
        assert_eq!(parsed.text, "C# #Not-A-Slug");
        assert_eq!(parsed.tags, Vec::<String>::new());
    }

    #[test]
    fn tag_fragment_spans_the_hash_word_under_the_caret() {
        let value = "gearbox #para";
        let Some(fragment) = super::tag_fragment(value, value.len()) else {
            panic!("expected a fragment");
        };
        assert_eq!(fragment.start, 8);
        assert_eq!(fragment.end, value.len());
        assert_eq!(fragment.prefix, "para");
    }

    #[test]
    fn tag_fragment_is_none_outside_a_hash_word() {
        assert_eq!(super::tag_fragment("gearbox", 7), None);
        assert_eq!(super::tag_fragment("C#", 2), None);
    }

    #[test]
    fn tag_fragment_reports_the_empty_prefix_right_after_hash() {
        let value = "#";
        let Some(fragment) = super::tag_fragment(value, 1) else {
            panic!("expected a fragment");
        };
        assert_eq!(fragment.start, 0);
        assert_eq!(fragment.end, 1);
        assert_eq!(fragment.prefix, "");
    }

    #[test]
    fn author_fragment_strips_the_author_prefix() {
        let value = "@author:zen";
        let Some(fragment) = super::author_fragment(value, value.len()) else {
            panic!("expected a fragment");
        };
        assert_eq!(fragment.prefix, "zen");
        assert_eq!(fragment.start, 0);
    }

    #[test]
    fn author_fragment_matches_a_bare_at_prefix() {
        let value = "box @ze";
        let Some(fragment) = super::author_fragment(value, value.len()) else {
            panic!("expected a fragment");
        };
        assert_eq!(fragment.start, 4);
        assert_eq!(fragment.prefix, "ze");
    }
}
