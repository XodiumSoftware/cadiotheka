//! Project detail modal: a project's full description, tags, and stats.
//!
//! Opens from a project card. This first pass shows the listing data already on
//! the row — title, author, tags, counts, age, and the plain description. The
//! Markdown rendering (4.1), version list, download actions, and 3D viewer are
//! left as placeholders to fill in later.

use gpui::{Div, ElementId, FontWeight, Hsla, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    components::ui::{
        kbd::Kbd,
        modal::{CloseHandler, Modal},
        overflow_row::{OverflowItem, overflow_row},
    },
    data::project::Project,
    format::{format_number, format_number_full, format_time_ago, format_time_full},
    theme,
};

/// Width the project box grows to, in pixels.
const WIDTH: f32 = 640.0;

/// Font size of the title.
const TITLE_SIZE: f32 = 18.0;

/// Font size of body copy.
const BODY_SIZE: f32 = 13.0;

/// Vertical gap between the modal's sections.
const SECTION_GAP: f32 = 16.0;

/// Builds the project detail modal, calling `on_close` on a backdrop click.
///
/// `tag_labels` maps a project's tag wire ids to their badge label and colour,
/// shared with the grid so the badges read the same in both places.
pub(crate) fn project(
    project: &Project,
    tag_labels: &[(&str, String, Hsla)],
    on_close: CloseHandler,
    window: &mut Window,
    cx: &mut gpui::App,
) -> impl IntoElement {
    Modal::new("project-modal")
        .max_width(WIDTH)
        .on_close(on_close)
        .content(
            div()
                .flex()
                .flex_col()
                .gap(px(SECTION_GAP))
                .child(heading(project))
                .child(tags(tag_labels, project, window, cx))
                .child(metrics(project))
                .child(description(project))
                .child(versions_placeholder()),
        )
}

/// The title row: the title on the left, an `esc` hint on the right.
fn heading(project: &Project) -> Div {
    div()
        .flex()
        .w_full()
        .items_baseline()
        .gap(px(8.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(TITLE_SIZE))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::PRIMARY)
                .child(project.title.clone()),
        )
        .child(Kbd::new("project-esc", "esc"))
}

/// The byline: who made it, shown under the title.
fn byline(project: &Project) -> Div {
    div()
        .flex()
        .items_baseline()
        .gap(px(4.0))
        .text_size(px(BODY_SIZE))
        .text_color(theme::TERTIARY)
        .child("by")
        .child(
            div()
                .text_color(theme::SECONDARY)
                .font_weight(FontWeight::SEMIBOLD)
                .child(project.author.clone()),
        )
}

/// The tag badges, resolved through the shared labels and folded into an
/// overflow row when there are more than fit.
fn tags(
    tag_labels: &[(&str, String, Hsla)],
    project: &Project,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Div {
    let items: Vec<OverflowItem> = project
        .tags
        .iter()
        .filter_map(|wire_id| {
            tag_labels
                .iter()
                .find(|(known, _, _)| known == wire_id)
                .map(|(_, label, color)| OverflowItem::new(label.clone(), *color))
        })
        .collect();

    let row = overflow_row(ElementId::from("project-tags"), &items, window, cx);
    div().w_full().child(row)
}

/// The download, favorite, and age row.
fn metrics(project: &Project) -> Div {
    let favorites = u64::try_from(project.favorites.len()).unwrap_or(0);
    let timestamp = project.timestamp_parsed();

    div()
        .flex()
        .items_center()
        .gap(px(16.0))
        .text_size(px(BODY_SIZE))
        .text_color(theme::TERTIARY)
        .child(format!(
            "{} downloads",
            format_number_full(project.downloads)
        ))
        .child(format!("{} favorites", format_number(favorites)))
        .child(format!(
            "Updated {} ({})",
            format_time_ago(timestamp),
            format_time_full(timestamp),
        ))
        .child(byline(project))
}

/// The description as plain text until Markdown rendering lands (4.1).
fn description(project: &Project) -> Div {
    let text = if project.description.trim().is_empty() {
        "No description yet.".to_owned()
    } else {
        project.description.clone()
    };

    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(section_label("Description"))
        .child(
            div()
                .text_size(px(BODY_SIZE))
                .text_color(theme::SECONDARY)
                .child(text),
        )
}

/// Placeholder for the version list and viewer, which land later.
fn versions_placeholder() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(section_label("Versions"))
        .child(
            div()
                .text_size(px(BODY_SIZE))
                .text_color(theme::TERTIARY)
                .child("Version list and viewer come later."),
        )
}

/// A small uppercase section heading.
fn section_label(text: &str) -> Div {
    div()
        .text_size(px(11.0))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::TERTIARY)
        .child(text.to_owned())
}
