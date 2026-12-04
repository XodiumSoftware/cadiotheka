//! Root view.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AppContext, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, ScrollEvent, ScrollHandle, StatefulInteractiveElement, Styled,
    Window, div, ease_out_quint, point, px,
};
use gpui_base::motion::{Easing, Transition, transition};

use crate::{
    components::layout::footer::footer,
    components::layout::header::header,
    components::layout::hero::{PAGE_SIZE, hero},
    components::shortcuts,
    components::ui::tooltip::{ActiveTooltip, Position, Tooltip, TooltipGlobal},
    data::project_api::{ProjectQuery, fetch_projects, toggle_favorite},
    store::Store,
    theme,
};
use gpui_base::{Scrollbar, ScrollbarMode};

/// How long one leg of a hover tint runs for, entering or leaving.
pub(crate) const EASE_DURATION: Duration = Duration::from_millis(90);

/// Time a wheel scroll takes to settle on its new offset.
const SCROLL_DURATION: Duration = Duration::from_millis(180);

/// Height assumed for one line of a keyboard-driven line scroll.
const SCROLL_LINE_HEIGHT: f32 = 16.0;

/// Widest the page column grows before it stops and centres.
const COLUMN_MAX_WIDTH: f32 = 1024.0;

/// Smallest gap kept between the page column and the viewport edge.
const FRAME_INSET: f32 = 18.0;

/// Root view hosting the page bands.
///
/// The header and footer are pinned to the viewport edges and the hero fills
/// the space between them. Only the hero scrolls: the wheel moves a target
/// offset and each frame eases toward it, so notched wheels glide instead of
/// jumping. The eased offset is written to the hero's scroll handle.
pub(crate) struct App {
    /// Offset the wheel is asking for, as a distance from the top of the hero.
    target: Pixels,
    /// Paint-time scroll offset of the hero band.
    scroll_handle: ScrollHandle,
    /// Tooltip state shared with the buttons on the page.
    tooltip: Entity<ActiveTooltip>,
    /// App state, one entity per concern.
    store: Store,
    /// Which page and ordering the grid is showing.
    listing: Listing,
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

impl App {
    /// Creates the root view and installs the tooltip slot buttons report into.
    pub(crate) fn new(cx: &mut gpui::App) -> Self {
        let tooltip = cx.new(|_| ActiveTooltip::default());
        cx.set_global(TooltipGlobal(tooltip.clone()));

        Self {
            target: px(0.0),
            scroll_handle: ScrollHandle::new(),
            tooltip,
            store: Store::new(cx),
            listing: Listing::default(),
        }
    }

    /// Repaints the page whenever the tooltip slot or the project list changes,
    /// refetches when the search query changes, and dispatches reported
    /// shortcuts.
    pub(crate) fn observe_tooltip(&self, cx: &mut Context<Self>) {
        cx.observe(&self.tooltip, |_, _, cx| cx.notify()).detach();
        cx.observe(&self.store.projects, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&self.store.search, |this, _, cx| {
            this.listing.page = 0;
            this.load_projects(cx);
        })
        .detach();
        cx.observe_keystrokes(|_, event, window, cx| {
            if shortcuts::dispatch(event, window, &mut *cx) {
                cx.stop_propagation();
            }
        })
        .detach();
    }

    /// Refetches the current page using the active search and ordering.
    pub(crate) fn load_projects(&self, cx: &mut Context<Self>) {
        self.store
            .projects
            .update(cx, |projects, _| projects.begin_loading());

        let projects = self.store.projects.clone();
        let query = self.query(&*cx);

        cx.spawn(async move |_, cx| {
            let outcome = fetch_projects(&query).await;
            projects.update(cx, |projects, _| match outcome {
                Ok(page) => {
                    projects.set(page.projects, page.total);
                    projects.finish(None);
                }
                Err(error) => projects.finish(Some(error)),
            });
        })
        .detach();
    }

    /// Builds the request for the grid's current state.
    fn query(&self, cx: &gpui::App) -> ProjectQuery {
        let search = self.store.search.read(cx);
        ProjectQuery {
            text: Some(search.query().to_owned()).filter(|text| !text.is_empty()),
            sort: self.listing.sort.clone(),
            order: self.listing.order.clone(),
            limit: PAGE_SIZE,
            offset: u32::try_from(self.listing.page).unwrap_or(0) * PAGE_SIZE,
            ..ProjectQuery::default()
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
        self.store.search.update(cx, |search, _| search.set(query));
    }

    /// Replaces the ordering and refetches from the first page.
    pub(crate) fn set_sort(
        &mut self,
        sort: Option<String>,
        order: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.listing.sort = sort;
        self.listing.order = order;
        self.listing.page = 0;
        self.load_projects(cx);
    }

    /// Shows `page`, zero-based, of the current results.
    pub(crate) fn set_page(&mut self, page: usize, cx: &mut Context<Self>) {
        if page == self.listing.page {
            return;
        }
        self.listing.page = page;
        self.load_projects(cx);
    }

    /// Toggles the signed-in user's favorite on a project.
    ///
    /// The backend returns the updated row, so the card can refresh in place
    /// without refetching the listing.
    pub(crate) fn toggle_favorite(&mut self, id: String, cx: &mut Context<Self>) {
        let projects = self.store.projects.clone();

        cx.spawn(async move |_, cx| {
            let outcome = toggle_favorite(&id).await;
            projects.update(cx, |projects, cx| {
                match outcome {
                    Ok(updated) => projects.replace(&updated),
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("favorite toggle failed: {error}").into(),
                        );
                    }
                }
                cx.notify();
            });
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

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        shortcuts::clear();
        self.target = clamp_offset(self.target, self.max_offset());

        let tooltip = &self.tooltip;

        let available = window.viewport_size().width;
        let inset = ((available - px(COLUMN_MAX_WIDTH)) / 2.0).max(px(FRAME_INSET));
        let content_width = available - inset * 2.0;

        let from = -self.scroll_handle.offset().y;
        let target = self.target;
        let scroll_handle = self.scroll_handle.clone();

        div()
            .id("page")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(theme::BASE)
            .text_color(theme::SECONDARY)
            .child(
                div()
                    .flex()
                    .w_full()
                    .flex_shrink_0()
                    .px(inset)
                    .child(header(window, cx)),
            )
            .child(
                div()
                    .id("hero-region")
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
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
                            .child(hero(&self.store, self.page(), content_width, window, cx))
                            .with_animation(
                                "hero-scroll",
                                Animation::new(SCROLL_DURATION).with_easing(ease_out_quint()),
                                {
                                    let scroll_handle = scroll_handle.clone();
                                    move |this, progress| {
                                        scroll_handle.set_offset(point(
                                            px(0.0),
                                            -(from + (target - from) * progress),
                                        ));
                                        this
                                    }
                                },
                            ),
                    )
                    .child(
                        Scrollbar::vertical(&scroll_handle)
                            .mode(ScrollbarMode::Always)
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
            .child(tooltip_overlay(tooltip, window, cx))
    }
}

/// Delay before the tooltip starts to appear once hovered.
const TOOLTIP_SHOW_DELAY: Duration = Duration::from_millis(300);

/// How long the tooltip takes to fade in or out.
const TOOLTIP_FADE_DURATION: Duration = Duration::from_millis(120);

/// Gap kept between a tooltip and the trigger it belongs to.
const TOOLTIP_GAP: f32 = 6.0;

/// Paints the tooltip requested by the currently hovered trigger, fading it in and out.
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
            let gap = px(TOOLTIP_GAP);
            let height = px(Tooltip::reserved_height());
            let width = Tooltip::measure(&label, window);

            let centred_on_x = bounds.origin.x + (bounds.size.width - width) / 2.0;

            let (top, left) = match active.position {
                Position::Top => (bounds.origin.y - height - gap, centred_on_x),
                Position::Bottom => (bounds.origin.y + bounds.size.height + gap, centred_on_x),
                Position::Left => (bounds.origin.y, bounds.origin.x - width - gap),
                Position::Right => (bounds.origin.y, bounds.origin.x + bounds.size.width + gap),
            };

            div()
                .absolute()
                .top(top)
                .left(left)
                .child(Tooltip::new("active-tooltip").label(label).build())
        });

    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .children(positioned)
        .opacity(opacity)
}
