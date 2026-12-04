//! Focal band: a grid of project cards.

use std::{rc::Rc, time::Duration};

use gpui::{Context, Div, Hsla, ParentElement, Styled, Window, div, px};

use crate::{
    app::App as RootView,
    components::ui::{
        button::Button,
        icons::misc::loader,
        pagination::{PageHandler, pagination_bar},
        project_card::{FavoriteHandler, project_card},
    },
    data::project::Project,
    store::Store,
    theme,
};

/// Horizontal gap between cards.
const GRID_GAP: f32 = 16.0;

/// Minimum width a card may shrink to before the grid drops a column.
const CARD_MIN_WIDTH: f32 = 280.0;

/// Vertical padding around the grid.
const BAND_PADDING: f32 = 32.0;

/// Number of cards on one page of the grid, matching the request's `limit`.
///
/// Shared with the root view so the request paging and the page count agree.
pub(crate) const PAGE_SIZE: u32 = 24;

/// Font size of the status line shown instead of the grid.
const STATUS_SIZE: f32 = 13.0;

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

/// Tags used by the sample rows, mirroring `shared::tags`.
const SAMPLE_TAGS: &[TagStyle] = &[
    TagStyle {
        wire_id: "3d_model",
        label: "3D Model",
        color: 0x001d_4ed8,
    },
    TagStyle {
        wire_id: "parametric",
        label: "Parametric",
        color: 0x007e_22ce,
    },
    TagStyle {
        wire_id: "furniture",
        label: "Furniture",
        color: 0x000f_766e,
    },
    TagStyle {
        wire_id: "fabrication",
        label: "Fabrication",
        color: 0x00c2_410c,
    },
    TagStyle {
        wire_id: "electronics",
        label: "Electronics",
        color: 0x00b9_1c1c,
    },
];

/// Blueprint hero: the main project showcase.
pub(crate) fn hero(
    store: &Store,
    page: usize,
    window: &mut Window,
    cx: &mut Context<RootView>,
) -> Div {
    let (items, total, loading, status_text, viewer) = {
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
        (items, total, loading, status_text, viewer)
    };

    let total_pages = total.map_or(0, |total| {
        usize::try_from(total.div_ceil(u64::from(PAGE_SIZE))).unwrap_or(0)
    });

    let content = match (status_text, loading, items.is_empty()) {
        (Some(message), _, _) => div()
            .flex()
            .flex_col()
            .child(status(&message, theme::ERROR))
            .child(retry_button()),
        (None, true, true) => loading_indicator(),
        (None, false, true) => status("No projects yet.", theme::TERTIARY),
        (None, _, false) => {
            let summary = total.map(|total| format!("{total} projects"));
            let on_page = page_handler();
            div()
                .flex()
                .flex_col()
                .child(grid(&items, viewer.as_deref(), window, cx))
                .children(summary.map(|summary| status(&summary, theme::TERTIARY)))
                .children(pagination_bar(page, total_pages, &on_page))
        }
    };

    div().w_full().py(px(BAND_PADDING)).child(content)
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
    div().w_full().flex().justify_center().py(px(8.0)).child(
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

/// Lays the cards out in a wrapping grid.
fn grid(
    items: &[Project],
    viewer: Option<&str>,
    window: &mut Window,
    cx: &mut Context<RootView>,
) -> Div {
    let tags: Vec<(&str, String, Hsla)> = SAMPLE_TAGS
        .iter()
        .map(|tag| {
            (
                tag.wire_id,
                tag.label.to_owned(),
                gpui::rgb(tag.color).into(),
            )
        })
        .collect();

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

    div()
        .flex()
        .flex_wrap()
        .gap(px(GRID_GAP))
        .children(items.iter().enumerate().map(|(index, project)| {
            div()
                .flex_grow(1.0)
                .flex_basis(px(CARD_MIN_WIDTH))
                .min_w(px(0.0))
                .child(project_card(
                    ("project-card", index),
                    project,
                    &tags,
                    viewer,
                    on_favorite.clone(),
                    window,
                    cx,
                ))
        }))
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
fn status(message: &str, color: gpui::Rgba) -> Div {
    div()
        .w_full()
        .flex()
        .justify_center()
        .py(px(48.0))
        .text_size(px(STATUS_SIZE))
        .text_color(color)
        .child(message.to_owned())
}
