//! Grid card summarizing a project.

use crate::components::ui::corner_frame::{CornerFrame, Corners};
use crate::components::ui::icons::misc::{clock, download_arrow, heart};
use crate::components::ui::overflow_row::{OverflowItem, overflow_row};
use crate::data::project::Project;
use crate::format::{format_number, format_time_ago};
use crate::theme;
use gpui::{
    App, BoxShadow, Div, ElementId, FontWeight, Hsla, IntoElement, ParentElement, Styled, Window,
    div, hsla, px,
};

/// Width of the shadow drawn under a resting card.
const SHADOW_REST: f32 = 4.0;

/// Vertical padding inside the card body.
const BODY_PADDING: f32 = 16.0;

/// Height reserved for the title block, so cards in a row align.
const TITLE_SIZE: f32 = 16.0;

/// Font size of the footer metrics.
const METRIC_SIZE: f32 = 12.0;

/// Renders one project as a framed card.
///
/// The card is static: it shows the project's title, author, tags, and metrics
/// without any hover or click behaviour, which arrives in Phase 3.
pub(crate) fn project_card(
    id: impl Into<ElementId>,
    project: &Project,
    tag_labels: &[(&str, String, Hsla)],
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let id = id.into();
    let tags: Vec<OverflowItem> = project
        .tags
        .iter()
        .filter_map(|wire_id| {
            tag_labels
                .iter()
                .find(|(known, _, _)| known == wire_id)
                .map(|(_, label, color)| OverflowItem::new(label.clone(), *color))
        })
        .collect();

    let body = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(BODY_PADDING))
        .text_size(px(TITLE_SIZE))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_baseline()
                .gap(px(4.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_color(theme::PRIMARY)
                        .font_weight(FontWeight::BOLD)
                        .child(project.title.clone()),
                )
                .child(
                    div()
                        .text_color(theme::TERTIARY)
                        .font_weight(FontWeight::NORMAL)
                        .child("by"),
                )
                .child(
                    div()
                        .truncate()
                        .text_color(theme::SECONDARY)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(project.author.clone()),
                ),
        )
        .child(overflow_row(
            ElementId::NamedChild(id.clone().into(), "tags".into()),
            &tags,
            window,
            cx,
        ))
        .child(div().my(px(4.0)).h(px(1.0)).bg(theme::RULE.opacity(0.2)))
        .child(metrics(project));

    div()
        .size_full()
        .rounded_none()
        .border_2()
        .border_color(theme::RULE.opacity(0.25))
        .shadow(vec![BoxShadow::new(
            px(SHADOW_REST),
            px(SHADOW_REST),
            hsla(0.0, 0.0, 0.0, 0.8),
        )])
        .child(CornerFrame::new(id).corners(Corners::Square).content(body))
}

/// The download, favorite, and age row beneath the divider.
fn metrics(project: &Project) -> Div {
    let icon_color = theme::TERTIARY;

    div()
        .flex()
        .items_center()
        .gap(px(16.0))
        .text_size(px(METRIC_SIZE))
        .text_color(theme::TERTIARY)
        .child(
            metric()
                .child(download_arrow().size(px(14.0)).text_color(icon_color))
                .child(format_number(project.downloads)),
        )
        .child(
            metric()
                .child(heart().size(px(14.0)).text_color(icon_color))
                .child(format_number(
                    u64::try_from(project.favorites.len()).unwrap_or(0),
                )),
        )
        .child(
            metric()
                .child(clock().size(px(14.0)).text_color(icon_color))
                .child(format_time_ago(project.timestamp_parsed())),
        )
}

/// A metric chip: an icon followed by its value.
fn metric() -> Div {
    div().flex().items_center().gap(px(4.0))
}
