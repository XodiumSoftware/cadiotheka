//! Root view.

mod edits;
mod lifecycle;
mod overlays;
mod passkeys;
mod routes;
mod search;
mod tags;
mod viewer;

use search::Directives;

use std::time::Duration;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::{
    Animation, AnimationExt, AppContext, Bounds, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, ScrollEvent, ScrollHandle,
    StatefulInteractiveElement, Styled, Window, div, ease_out_quint, point, px,
};

use crate::{
    components::layout::footer::footer,
    components::layout::header::header,
    components::layout::hero::{PAGE_SIZE, hero},
    components::shortcuts,
    components::ui::modals::login::LoginAction,
    components::ui::toast::toast_overlay,
    components::ui::tooltip::{ActiveTooltip, TooltipGlobal},
    data::project_api::{ProjectQuery, fetch_projects, toggle_favorite},
    motion,
    route::{self, Route},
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

/// Longest stem a version filename may be typed to, leaving room for the
/// extension inside the shared filename limit.
const MAX_FILENAME_STEM_LENGTH: usize =
    shared::validation::MAX_IFC_FILENAME_LENGTH - shared::validation::IFC_EXTENSION.len();

/// Height assumed for one line of a keyboard-driven line scroll.
const SCROLL_LINE_HEIGHT: f32 = 16.0;

/// Clearance kept between a focused card and the hero region's edge when the
/// keyboard scrolls it into view.
const CARD_SCROLL_MARGIN: f32 = 16.0;

/// Widest the page column grows before it stops and centres.
const COLUMN_MAX_WIDTH: f32 = 1024.0;

/// Smallest gap kept between the page column and the viewport edge.
const FRAME_INSET: f32 = 18.0;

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
    /// The filename input while a version is being renamed.
    version_rename: Option<VersionRename>,
    /// The version-number input while a version's number is being edited.
    version_label_edit: Option<VersionLabelEdit>,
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
    /// Project the modal shows when the grid does not carry it: one opened
    /// straight from creation, or one fetched by a deep link. The modal host
    /// reads it while the id it wants is missing, and keeps it after closing so
    /// the fade-out still has content.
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
    /// WebGL2 viewer hosted by the project modal's Cross section tile.
    ///
    /// A separate canvas from `model_viewer`: the cross-section camera and
    /// clipping plane are independent of the Model tile's camera.
    cross_viewer: Entity<ModelViewer>,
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

/// State for renaming a version's file.
struct VersionRename {
    /// Project the renamed version belongs to.
    project_id: String,
    /// Version being renamed.
    version_id: String,
    /// The editable part of the name; the extension is fixed.
    stem: String,
    /// The input holding `stem`.
    input: Entity<gpui_base::input::InputState>,
}

/// State for editing a version's number.
struct VersionLabelEdit {
    /// Project the edited version belongs to.
    project_id: String,
    /// Version being edited.
    version_id: String,
    /// The stored number, so an unchanged commit can close without a request.
    original: String,
    /// The input holding the number.
    input: Entity<gpui_base::input::InputState>,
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
            .with_enter(motion::duration(SCROLLBAR_FADE))
            .with_exit(motion::duration(SCROLLBAR_FADE))
            .with_expand(motion::duration(SCROLLBAR_EXPAND));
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
            version_rename: None,
            version_label_edit: None,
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
            cross_viewer: cx.new(|_| ModelViewer::new()),
            request_generation: 0,
            viewer_save_acknowledged: None,
            viewer_save_pending: None,
            viewer_save_in_flight: false,
        }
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
                this.request_generation = next_generation(this.request_generation);
                this.request_generation
            }) else {
                return;
            };

            let outcome = fetch_projects(&query).await;
            let _ = this.update(cx, |this, cx| {
                if !is_latest_generation(this.request_generation, generation) {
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
    /// does not keep a selection behind the modal. The open records a history
    /// entry, so Back closes the modal.
    pub(crate) fn open_card(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.is_modal_open(cx) {
            return;
        }
        self.show_project(id.to_owned(), true, cx);
    }

    /// Whether a modal is currently open, disabling the page behind it.
    pub(crate) fn is_modal_open(&self, cx: &gpui::App) -> bool {
        self.store.modals.read(cx).is_open()
    }

    /// Opens the sign-in modal, recording a history entry.
    pub(crate) fn open_login(&mut self, cx: &mut Context<Self>) {
        if self.is_modal_open(cx) {
            return;
        }
        self.show_login(true, cx);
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
                        project_id: project.id.clone(),
                    });
                    cx.notify();
                });
                route::push(&Route::Project(project.id));
                self.ensure_accounts(&wanted, cx);
                self.load_projects(cx);
            }
            CreateOutcome::Invalid(_) | CreateOutcome::Failed(_) => {
                web_sys::console::error_1(&"project create failed".into());
                self.show_toast("Could not create a new project", cx);
            }
        }
    }

    /// Closes whatever modal is open, if any.
    ///
    /// The closing modal is remembered so the host can keep painting it while
    /// its fade-out plays; closing again during that fade leaves it in place.
    /// Closing the project modal saves its camera and schedules the overlay's
    /// teardown once the fade finishes. A routed modal also steps the history
    /// back to the entry its open pushed, so Back never reopens what the close
    /// button just dismissed.
    pub(crate) fn close_modal(&mut self, cx: &mut Context<Self>) {
        let routed = matches!(
            self.store.modals.read(cx).active(),
            Modal::Project { .. } | Modal::Profile { .. } | Modal::Login
        );
        self.close_active_modal(cx);
        if routed {
            route::back();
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
        self.version_rename = None;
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

    /// Opens the inline filename editor for one version.
    ///
    /// Only the part before the extension is editable, so the model keeps the
    /// extension the viewer loads. The field is focused with that part selected,
    /// so typing replaces the name instead of appending to it.
    pub(crate) fn start_version_rename(
        &mut self,
        project_id: String,
        version_id: String,
        filename: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(rename) = &self.version_rename
            && rename.version_id == version_id
        {
            rename.input.update(cx, |input, cx| input.focus(window, cx));
            return;
        }
        self.version_rename = None;
        self.version_edit = None;
        self.version_edit_project = None;

        let (stem, _) = shared::validation::split_ifc_filename(filename);
        let stem = stem.to_owned();
        let input = cx.new(|cx| {
            let mut input = gpui_base::input::InputState::new(window, cx);
            input.set_value(stem.clone(), window, cx);
            input
        });
        input.update(cx, |input, cx| {
            input.set_submit_on_enter(true, cx);
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        cx.subscribe(
            &input,
            |this, _, event: &gpui_base::input::InputEvent, cx| {
                if matches!(
                    event,
                    gpui_base::input::InputEvent::PressEnter { shift: false, .. }
                ) {
                    this.save_version_rename(cx);
                }
            },
        )
        .detach();
        cx.observe_in(&input, window, |_, input, window, cx| {
            let value = input.read(cx).value();
            if shared::validation::exceeds(&value, MAX_FILENAME_STEM_LENGTH) {
                let clamped: String = value.chars().take(MAX_FILENAME_STEM_LENGTH).collect();
                window.defer(cx, move |window, cx| {
                    input.update(cx, |input, cx| input.set_value(clamped, window, cx));
                });
            }
            cx.notify();
        })
        .detach();

        self.version_rename = Some(VersionRename {
            project_id,
            version_id,
            stem,
            input,
        });
        cx.notify();
    }

    /// Saves the filename being edited, closing the inline editor first.
    ///
    /// A name that leaves nothing before the extension is rejected locally, with
    /// a toast, so the input stays open instead of sending a doomed request.
    /// Committing an unchanged name just closes the editor.
    pub(crate) fn save_version_rename(&mut self, cx: &mut Context<Self>) {
        let Some(rename) = self.version_rename.take() else {
            return;
        };
        let typed = rename.input.read(cx).value().to_string();
        if typed == rename.stem {
            cx.notify();
            return;
        }
        let filename = shared::validation::ifc_filename(&typed, &rename.stem);
        if let Some(error) = shared::validation::ifc_filename_error(&filename) {
            self.version_rename = Some(rename);
            self.show_toast(error, cx);
            return;
        }

        let project_id = rename.project_id.clone();
        let version_id = rename.version_id.clone();
        let versions = self.store.versions.clone();
        let handle = cx.entity();
        cx.spawn(async move |_, cx| {
            let result =
                crate::data::project_api::rename_version(&project_id, &version_id, &filename).await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| match result {
                    Ok(()) => {
                        versions.update(cx, |versions, cx| {
                            versions.set_filename(&project_id, &version_id, &filename);
                            cx.notify();
                        });
                        cx.notify();
                    }
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("version rename failed: {error}").into(),
                        );
                        this.show_toast("Could not rename the file", cx);
                    }
                });
            });
        })
        .detach();
        cx.notify();
    }

    /// Abandons the filename edit without saving.
    pub(crate) fn cancel_version_rename(&mut self, cx: &mut Context<Self>) {
        if self.version_rename.take().is_some() {
            cx.notify();
        }
    }

    /// Opens the inline version-number editor for one version.
    ///
    /// The whole number is editable and selected, so typing replaces it. The
    /// filename editor shares this behaviour, and opening one closes the other
    /// so only a single field edits a version at a time.
    pub(crate) fn start_version_label_edit(
        &mut self,
        project_id: String,
        version_id: String,
        version: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(edit) = &self.version_label_edit
            && edit.version_id == version_id
        {
            edit.input.update(cx, |input, cx| input.focus(window, cx));
            return;
        }
        self.version_label_edit = None;
        self.version_rename = None;
        self.version_edit = None;
        self.version_edit_project = None;

        let original = version.to_owned();
        let value = original.clone();
        let input = cx.new(|cx| {
            let mut input = gpui_base::input::InputState::new(window, cx);
            input.set_value(value, window, cx);
            input
        });
        input.update(cx, |input, cx| {
            input.set_submit_on_enter(true, cx);
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        cx.subscribe(
            &input,
            |this, _, event: &gpui_base::input::InputEvent, cx| {
                if matches!(
                    event,
                    gpui_base::input::InputEvent::PressEnter { shift: false, .. }
                ) {
                    this.save_version_label_edit(cx);
                }
            },
        )
        .detach();
        cx.observe_in(&input, window, |_, input, window, cx| {
            let value = input.read(cx).value();
            if shared::validation::exceeds(&value, shared::validation::MAX_VERSION_LENGTH) {
                let clamped: String = value
                    .chars()
                    .take(shared::validation::MAX_VERSION_LENGTH)
                    .collect();
                window.defer(cx, move |window, cx| {
                    input.update(cx, |input, cx| input.set_value(clamped, window, cx));
                });
            }
            cx.notify();
        })
        .detach();

        self.version_label_edit = Some(VersionLabelEdit {
            project_id,
            version_id,
            original,
            input,
        });
        cx.notify();
    }

    /// Saves the version number being edited, closing the editor first.
    ///
    /// An invalid number is rejected locally, with a toast, so the input stays
    /// open. Committing an unchanged number just closes the editor.
    pub(crate) fn save_version_label_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.version_label_edit.take() else {
            return;
        };
        let typed = edit.input.read(cx).value().trim().to_owned();
        if typed == edit.original {
            cx.notify();
            return;
        }
        if let Some(error) = shared::validation::version_label_error(&typed) {
            self.version_label_edit = Some(edit);
            self.show_toast(error, cx);
            return;
        }

        let project_id = edit.project_id.clone();
        let version_id = edit.version_id.clone();
        let versions = self.store.versions.clone();
        let handle = cx.entity();
        cx.spawn(async move |_, cx| {
            let result =
                crate::data::project_api::set_version_label(&project_id, &version_id, &typed).await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| match result {
                    Ok(()) => {
                        versions.update(cx, |versions, cx| {
                            versions.set_version_label(&project_id, &version_id, &typed);
                            cx.notify();
                        });
                        cx.notify();
                    }
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("version relabel failed: {error}").into(),
                        );
                        this.show_toast("Could not rename the version", cx);
                    }
                });
            });
        })
        .detach();
        cx.notify();
    }

    /// Abandons the version-number edit without saving.
    pub(crate) fn cancel_version_label_edit(&mut self, cx: &mut Context<Self>) {
        if self.version_label_edit.take().is_some() {
            cx.notify();
        }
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
        let Some(id) = self
            .store
            .current_user
            .read(cx)
            .account()
            .map(|account| account.id.clone())
        else {
            return;
        };
        self.show_profile(&id, true, cx);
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
    /// Swaps whatever modal is open for the profile through `store.modals`.
    /// Card focus is dropped as in [`Self::open_card`], and the open records a
    /// history entry, so Back returns to the view it was opened from.
    pub(crate) fn open_author(&mut self, account_id: &str, cx: &mut Context<Self>) {
        self.show_profile(account_id, true, cx);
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
            Ok(updated) => {
                projects.update(cx, |projects, cx| {
                    projects.replace(&updated);
                    cx.notify();
                });
                cx.update(move |cx| {
                    let Some(this) = this.upgrade() else {
                        return;
                    };
                    this.update(cx, move |root, cx| {
                        root.sync_viewed(&updated);
                        cx.notify();
                    });
                });
            }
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
                Ok(Some(updated)) => {
                    projects.update(cx, |projects, cx| {
                        projects.replace(&updated);
                        cx.notify();
                    });
                    cx.update(move |cx| {
                        let Some(this) = this.upgrade() else {
                            return;
                        };
                        this.update(cx, move |root, cx| {
                            root.sync_viewed(&updated);
                            cx.notify();
                        });
                    });
                }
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

    /// Title reflecting the open modal and any loaded project or profile.
    fn document_title(&self, cx: &Context<Self>) -> String {
        const SUFFIX: &str = " · Cadiotheka";

        let modal = self.store.modals.read(cx).active().clone();
        match modal {
            Modal::None => "Cadiotheka".to_owned(),
            Modal::Login => format!("Sign in{SUFFIX}"),
            Modal::Project { project_id } => {
                let title = self
                    .viewed
                    .as_ref()
                    .filter(|project| project.id == project_id)
                    .map(|project| project.title.clone())
                    .or_else(|| {
                        self.store
                            .projects
                            .read(cx)
                            .all()
                            .iter()
                            .find(|project| project.id == project_id)
                            .map(|project| project.title.clone())
                    });
                title.map_or_else(
                    || format!("Project{SUFFIX}"),
                    |title| format!("{title}{SUFFIX}"),
                )
            }
            Modal::Profile { account } => {
                let name = account
                    .as_deref()
                    .map(|account| account.display_name.clone())
                    .or_else(|| {
                        self.profile_account.as_deref().and_then(|id| {
                            self.store
                                .accounts
                                .read(cx)
                                .get(id)
                                .map(|account| account.display_name.clone())
                        })
                    });
                name.map_or_else(
                    || format!("Profile{SUFFIX}"),
                    |name| format!("{name}{SUFFIX}"),
                )
            }
        }
    }
}

fn clamp_offset(offset: Pixels, max_offset: Pixels) -> Pixels {
    offset.clamp(px(0.0), max_offset.max(px(0.0)))
}

/// Advances the request generation, wrapping back to zero on overflow.
///
/// Stale project replies are dropped by comparing this counter, so wrapping is
/// harmless: a stale reply only matches if generations collide, which takes
/// `u64::MAX` requests between them.
const fn next_generation(current: u64) -> u64 {
    current.wrapping_add(1)
}

/// Whether a reply tagged with `seen` is the newest request.
///
/// Only the latest in-flight request may write to the grid; an earlier reply
/// that lands after a newer request started is discarded.
const fn is_latest_generation(current: u64, seen: u64) -> bool {
    current == seen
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

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        shortcuts::clear();
        crate::document::set_title(&self.document_title(cx));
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
                                Animation::new(motion::duration(SCROLL_DURATION))
                                    .with_easing(ease_out_quint()),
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
            .child(overlays::search_suggestions_overlay(
                &suggestions,
                &self.image_cache,
                &self.search_bounds,
            ))
            .child(overlays::modal_host(self, window, cx))
            .child(overlays::tooltip_overlay(tooltip, window, cx))
            .child({
                let (message, visible) = {
                    let toasts = self.store.toasts.read(cx);
                    (toasts.message().to_owned(), toasts.is_visible())
                };
                toast_overlay(message, visible, window, cx)
            })
    }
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

#[cfg(test)]
mod generation_tests {
    use super::{is_latest_generation, next_generation};

    #[test]
    fn generation_increments() {
        assert_eq!(next_generation(0), 1);
        assert_eq!(next_generation(41), 42);
    }

    #[test]
    fn generation_wraps_on_overflow() {
        assert_eq!(next_generation(u64::MAX), 0);
    }

    #[test]
    fn only_the_latest_generation_matches() {
        let current = 7;
        assert!(is_latest_generation(current, 7));
        assert!(!is_latest_generation(current, 6));
        assert!(!is_latest_generation(current, 8));
    }
}
