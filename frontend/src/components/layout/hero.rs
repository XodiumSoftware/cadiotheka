//! Focal band: a grid of project cards.

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui::{
    Context, Div, Hsla, InteractiveElement, ParentElement, Pixels, StatefulInteractiveElement,
    Styled, Window, div, px,
};
use gpui_base::ElementExt;

use crate::{
    app::App as RootView,
    components::ui::{
        button::Button,
        icons::status::loader,
        kbd::Kbd,
        pagination::{PageHandler, pagination_bar},
        project_card::{AuthorHandler, CardHandlers, FavoriteHandler, OpenHandler, project_card},
    },
    data::project::Project,
    store::Store,
    theme,
};

/// Horizontal gap between cards.
const GRID_GAP: f32 = 16.0;

/// Minimum width a card may shrink to before the grid drops a column.
///
/// Shared with the root view, which derives the column count from it.
pub(crate) const CARD_MIN_WIDTH: f32 = 280.0;

/// Vertical padding around the grid.
const BAND_PADDING: f32 = 32.0;

/// Horizontal padding that keeps cards off the page edges.
pub(crate) const BAND_PADDING_X: f32 = 24.0;

/// Number of cards on one page of the grid, matching the request's `limit`.
///
/// Shared with the root view so the request paging and the page count agree.
pub(crate) const PAGE_SIZE: u32 = 24;

/// Font size of the status line shown instead of the grid.
const STATUS_SIZE: f32 = 13.0;

/// Font size of the arrow-key hint above the grid.
const HINT_SIZE: f32 = 12.0;

/// Gap between the arrow-key hint and the grid.
const HINT_GAP: f32 = 16.0;

/// Size of the spinner glyph while a load is in flight.
const SPINNER_SIZE: f32 = 20.0;

/// How long one full turn of the spinner takes.
const SPINNER_PERIOD: Duration = Duration::from_millis(900);

/// A tag's wire id, display label, and colour.
struct TagStyle {
    /// Wire id, as stored on a project row.
    wire_id: &'static str,
    /// Label shown in the badge.
    label: &'static str,
    /// Badge background.
    color: u32,
}

/// Every tag in `shared::tags`, with the same wire ids, labels, and colours.
///
/// `shared` is not a dependency of the wasm build, so the table is a manual
/// copy; keep both in step when the tag set changes.
const SAMPLE_TAGS: &[TagStyle] = &[
    TagStyle {
        wire_id: "3d_model",
        label: "3D Model",
        color: 0x001d_4ed8,
    },
    TagStyle {
        wire_id: "2d_drawing",
        label: "2D Drawing",
        color: 0x000e_7490,
    },
    TagStyle {
        wire_id: "parametric",
        label: "Parametric",
        color: 0x007e_22ce,
    },
    TagStyle {
        wire_id: "fabrication",
        label: "Fabrication",
        color: 0x00c2_410c,
    },
    TagStyle {
        wire_id: "robotics",
        label: "Robotics",
        color: 0x00b9_1c1c,
    },
    TagStyle {
        wire_id: "furniture",
        label: "Furniture",
        color: 0x0092_400e,
    },
    TagStyle {
        wire_id: "vehicle",
        label: "Vehicle",
        color: 0x0015_803d,
    },
    TagStyle {
        wire_id: "architecture",
        label: "Architecture",
        color: 0x0037_4151,
    },
    TagStyle {
        wire_id: "electronics",
        label: "Electronics",
        color: 0x00ca_8a04,
    },
    TagStyle {
        wire_id: "tooling",
        label: "Tooling",
        color: 0x0047_5569,
    },
    TagStyle {
        wire_id: "lighting",
        label: "Lighting",
        color: 0x00d9_7706,
    },
    TagStyle {
        wire_id: "diy",
        label: "DIY",
        color: 0x00ea_580c,
    },
    TagStyle {
        wire_id: "interior",
        label: "Interior",
        color: 0x00be_123c,
    },
    TagStyle {
        wire_id: "engineering",
        label: "Engineering",
        color: 0x0033_4155,
    },
    TagStyle {
        wire_id: "aerospace",
        label: "Aerospace",
        color: 0x0003_69a1,
    },
    TagStyle {
        wire_id: "decor",
        label: "Decor",
        color: 0x00e1_1d48,
    },
    TagStyle {
        wire_id: "medical",
        label: "Medical",
        color: 0x0004_7857,
    },
    TagStyle {
        wire_id: "game_asset",
        label: "Game Asset",
        color: 0x00be_185d,
    },
    TagStyle {
        wire_id: "art",
        label: "Art",
        color: 0x00a2_1caf,
    },
    TagStyle {
        wire_id: "educational",
        label: "Educational",
        color: 0x000f_766e,
    },
    TagStyle {
        wire_id: "wip",
        label: "WIP",
        color: 0x004d_7c0f,
    },
];

/// Blueprint hero: the main project showcase.
pub(crate) fn hero(
    store: &Store,
    page: usize,
    columns: usize,
    focus: Option<usize>,
    card_tops: &Rc<RefCell<Vec<(Pixels, Pixels)>>>,
    window: &mut Window,
    cx: &mut Context<RootView>,
) -> Div {
    let (items, total, loading, status_text, viewer, filtering) = {
        let projects = store.projects.read(cx);
        let items = projects.all().to_vec();
        let total = projects.total();
        let loading = projects.is_loading();
        let status_text = projects
            .error()
            .map(|error| format!("Could not load projects: {error}"));
        let viewer = store
            .current_user
            .read(cx)
            .account()
            .map(|account| account.id.clone());
        let filtering = !store.search.read(cx).is_empty();
        (items, total, loading, status_text, viewer, filtering)
    };

    let total_pages = total.map_or(0, |total| {
        usize::try_from(total.div_ceil(u64::from(PAGE_SIZE))).unwrap_or(0)
    });

    let content = match (status_text, loading, items.is_empty()) {
        (Some(message), _, _) => div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(16.0))
            .py(px(48.0))
            .child(status(&message, theme::ERROR))
            .child(retry_button()),
        (None, true, true) => loading_indicator(),
        (None, false, true) if filtering => empty_filtered(),
        (None, false, true) => div()
            .py(px(48.0))
            .child(status("No projects yet.", theme::TERTIARY)),
        (None, _, false) => {
            let summary = total.map(|total| format!("{total} projects"));
            let on_page = page_handler();
            div()
                .flex()
                .flex_col()
                .child(navigation_hint())
                .child(grid(
                    &items,
                    columns,
                    focus,
                    card_tops,
                    viewer.as_deref(),
                    window,
                    cx,
                ))
                .children(summary.map(|summary| status(&summary, theme::TERTIARY)))
                .children(pagination_bar(page, total_pages, &on_page))
        }
    };

    div()
        .w_full()
        .py(px(BAND_PADDING))
        .px(px(BAND_PADDING_X))
        .child(content)
}

/// The handler the pagination bar calls to select a page.
fn page_handler() -> PageHandler {
    Rc::new(|page, window: &mut Window, cx: &mut gpui::App| {
        let Some(Some(root)) = window.root::<RootView>() else {
            return;
        };
        root.update(cx, |root, cx| root.set_page(page, cx));
    })
}

/// A button offering another attempt after a failed load.
fn retry_button() -> Div {
    div().w_full().flex().justify_center().child(
        Button::new("projects-retry")
            .label("Retry")
            .on_click(|_, window, cx| {
                let Some(Some(root)) = window.root::<RootView>() else {
                    return;
                };
                root.update(cx, |root, cx| root.load_projects(cx));
            }),
    )
}

/// The empty state shown when a filter is active and matches nothing.
///
/// Offers a button that clears the filter so the full grid comes back.
fn empty_filtered() -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(16.0))
        .py(px(48.0))
        .child(
            div()
                .text_size(px(STATUS_SIZE))
                .text_color(theme::TERTIARY)
                .child("No projects match this filter."),
        )
        .child(
            Button::new("projects-clear-filter")
                .label("Clear filter")
                .on_click(|_, window, cx| {
                    let Some(Some(root)) = window.root::<RootView>() else {
                        return;
                    };
                    root.update(cx, |root, cx| root.clear_search(window, cx));
                }),
        )
}

/// Number of equal-width columns that fit in `width`, keeping each at least
/// [`CARD_MIN_WIDTH`] wide with [`GRID_GAP`] between them.
pub(crate) fn column_count(width: Pixels) -> usize {
    let usable = f32::from(width).max(0.0);
    let per = CARD_MIN_WIDTH + GRID_GAP;
    let mut count: usize = 1;
    let mut needed = per;
    while needed + per <= usable + GRID_GAP {
        count += 1;
        needed += per;
    }
    count
}

/// The known tags as wire id, display label, and colour.
///
/// Centralised here so the grid and the project modal resolve badges the same
/// way; the tag set itself is a hardcoded list with no store behind it.
pub(crate) fn tag_labels() -> Vec<(&'static str, String, Hsla)> {
    SAMPLE_TAGS
        .iter()
        .map(|tag| {
            (
                tag.wire_id,
                tag.label.to_owned(),
                gpui::rgb(tag.color).into(),
            )
        })
        .collect()
}

/// Lays the cards out in rows of `columns` equal-width cards.
///
/// Cards are grouped into rows so a partly filled last row keeps the same
/// card width as a full one, instead of stretching to fill the row.
fn grid(
    items: &[Project],
    columns: usize,
    focus: Option<usize>,
    card_tops: &Rc<RefCell<Vec<(Pixels, Pixels)>>>,
    viewer: Option<&str>,
    window: &mut Window,
    cx: &mut Context<RootView>,
) -> Div {
    let tags = tag_labels();

    let on_favorite: Option<FavoriteHandler> = viewer.map(|_| {
        let handler: FavoriteHandler =
            Rc::new(move |id: &str, window: &mut Window, cx: &mut gpui::App| {
                let Some(Some(root)) = window.root::<RootView>() else {
                    return;
                };
                root.update(cx, |root, cx| root.toggle_favorite(id.to_owned(), cx));
            });
        handler
    });

    let on_open: OpenHandler = Rc::new(|id: &str, window: &mut Window, cx: &mut gpui::App| {
        let Some(Some(root)) = window.root::<RootView>() else {
            return;
        };
        root.update(cx, |root, cx| root.open_card(id, cx));
    });

    let on_author: AuthorHandler = Rc::new(|id: &str, window: &mut Window, cx: &mut gpui::App| {
        let Some(Some(root)) = window.root::<RootView>() else {
            return;
        };
        root.update(cx, |root, cx| root.open_author(id, cx));
    });

    let columns = columns.max(1);

    let mut rows: Vec<Div> = Vec::new();
    for (row_index, chunk) in items.chunks(columns).enumerate() {
        let mut row = div().flex().w_full().gap(px(GRID_GAP));
        for (offset, project) in chunk.iter().enumerate() {
            let index = row_index * columns + offset;
            let focused = focus == Some(index);
            let tops = card_tops.clone();
            row = row.child(
                div()
                    .id(("card-slot", index))
                    .flex_1()
                    .min_w(px(0.0))
                    .on_prepaint(move |bounds, _, _| {
                        let mut tops = tops.borrow_mut();
                        if tops.len() <= index {
                            tops.resize(index + 1, (px(0.0), px(0.0)));
                        }
                        let top = bounds.origin.y;
                        let bottom = bounds.origin.y + bounds.size.height;
                        tops[index] = (top, bottom);
                    })
                    .on_hover(move |hovered, window, cx| {
                        if !*hovered {
                            return;
                        }
                        let Some(Some(root)) = window.root::<RootView>() else {
                            return;
                        };
                        root.update(cx, |root, cx| root.focus_card(index, cx));
                    })
                    .child(project_card(
                        ("project-card", index),
                        project,
                        &tags,
                        viewer,
                        focused,
                        &CardHandlers {
                            open: Some(on_open.clone()),
                            author: Some(on_author.clone()),
                            favorite: on_favorite.clone(),
                        },
                        window,
                        cx,
                    )),
            );
        }
        for slot in chunk.len()..columns {
            row = row.child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(div().id(("card-spacer", row_index * columns + slot))),
            );
        }
        rows.push(row);
    }

    div()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(GRID_GAP))
        .children(rows)
}

/// A centred line above the grid naming the keys that move focus and open a
/// card.
///
/// The keycaps are drawn for looks only; they do not dispatch.
fn navigation_hint() -> Div {
    let arrow = |id: &'static str, glyph: &'static str| {
        Kbd::new(id, glyph).text_color(Hsla::from(theme::SECONDARY))
    };

    div()
        .flex()
        .w_full()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .pb(px(HINT_GAP))
        .text_size(px(HINT_SIZE))
        .text_color(theme::TERTIARY)
        .child("Use")
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(arrow("hint-left", "←"))
                .child(arrow("hint-up", "↑"))
                .child(arrow("hint-down", "↓"))
                .child(arrow("hint-right", "→")),
        )
        .child("to navigate the cards")
        .child("·")
        .child(Kbd::new("hint-enter", "enter").text_color(Hsla::from(theme::SECONDARY)))
        .child("to open")
}

/// A centred spinner shown while a load is in flight.
///
/// The rotation is a paint-time transformation on the SVG, so a slow request
/// turns an already-rasterised sprite instead of re-rendering this view.
fn loading_indicator() -> Div {
    div().w_full().flex().justify_center().py(px(48.0)).child(
        loader(SPINNER_PERIOD)
            .size(px(SPINNER_SIZE))
            .text_color(theme::PRIMARY),
    )
}

/// A single centred line of text, used for empty and failed states.
///
/// Carries no vertical padding of its own, so callers that stack it with a
/// button can control the gap uniformly.
fn status(message: &str, color: gpui::Rgba) -> Div {
    div()
        .w_full()
        .flex()
        .justify_center()
        .text_size(px(STATUS_SIZE))
        .text_color(color)
        .child(message.to_owned())
}
