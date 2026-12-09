//! Versions card in the project modal.
//!
//! The listing and detail payloads omit a project's IFC versions, so the card
//! renders the slice the app fetches when the modal opens. Each row downloads
//! its version through the public asset redirect.

use gpui::{
    AnyElement, CursorStyle, Div, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::app::App as RootView;
use crate::components::ui::icons::action::download_arrow;
use crate::components::ui::tooltip::{Position, with_tooltip};
use crate::data::project::ProjectVersion;
use crate::hover::{Hover, eased_hover_color};
use crate::theme;
use crate::utils::{format_file_size, format_number, format_time_full, parse_rfc3339};

use super::project::{card, section_label};

/// Font size of the body copy.
const TEXT_SIZE: f32 = 13.0;

/// Font size of the version badge.
const BADGE_SIZE: f32 = 11.0;

/// The versions the card renders for the open project.
#[derive(Clone, Copy)]
pub(crate) struct VersionsState<'a> {
    /// Versions, newest first.
    pub(crate) items: &'a [ProjectVersion],
    /// Whether the list is being fetched.
    pub(crate) loading: bool,
    /// The last fetch failure, if any.
    pub(crate) error: Option<&'a str>,
}

/// Builds the versions card.
pub(crate) fn versions_card(
    state: VersionsState<'_>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Div {
    let count = state.items.len();
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .child(section_label("Versions"))
        .children((count > 0).then(|| {
            div()
                .text_size(px(BADGE_SIZE))
                .text_color(theme::TERTIARY)
                .child(count.to_string())
        }));

    let body: AnyElement = if state.loading && state.items.is_empty() {
        status_line("Loading versions...", theme::TERTIARY).into_any_element()
    } else if let Some(error) = state.error.filter(|_| state.items.is_empty()) {
        error_line(error).into_any_element()
    } else if state.items.is_empty() {
        status_line("No versions uploaded yet.", theme::TERTIARY).into_any_element()
    } else {
        div()
            .id("project-versions-list")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .gap(px(6.0))
            .overflow_y_scroll()
            .children(
                state
                    .items
                    .iter()
                    .enumerate()
                    .map(|(index, version)| version_row(index, version, window, cx)),
            )
            .into_any_element()
    };

    card()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(8.0))
        .child(header)
        .child(body)
}

/// A muted line for the empty and loading states.
fn status_line(text: &str, color: impl Into<gpui::Hsla>) -> Div {
    div()
        .text_size(px(TEXT_SIZE))
        .text_color(color)
        .child(text.to_owned())
}

/// The error state: the failure and a retry action.
fn error_line(error: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .text_size(px(TEXT_SIZE))
                .text_color(theme::ERROR)
                .child(format!("Could not load versions: {error}")),
        )
        .child(
            div()
                .id("project-versions-retry")
                .cursor(CursorStyle::PointingHand)
                .text_size(px(BADGE_SIZE))
                .text_color(theme::PRIMARY)
                .on_click(|_, window, cx| {
                    let Some(Some(root)) = window.root::<RootView>() else {
                        return;
                    };
                    root.update(cx, RootView::retry_versions);
                })
                .child("Retry"),
        )
}

/// One version: its label, filename, metadata, and download action.
fn version_row(
    index: usize,
    version: &ProjectVersion,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let id = ElementId::Name(format!("project-version-{}", version.id).into());
    let label = if version.version.is_empty() {
        "—".to_owned()
    } else if version.version.starts_with('v') {
        version.version.clone()
    } else {
        format!("v{}", version.version)
    };
    let downloads = u64::try_from(version.downloads).unwrap_or(0);
    let meta = format!(
        "{} · {} · {} downloads",
        format_time_full(parse_rfc3339(&version.created_at)),
        format_file_size(version.file_size),
        format_number(downloads),
    );

    let title = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .min_w(px(0.0))
        .child(with_tooltip(
            div()
                .id(ElementId::Name(
                    format!("project-version-name-{}", version.id).into(),
                ))
                .min_w(px(0.0))
                .truncate()
                .text_size(px(12.0))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::SECONDARY)
                .child(version.filename.clone()),
            version.filename.clone(),
            Position::Bottom,
            None,
            cx,
        ));

    let row = div()
        .id(id.clone())
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(6.0))
        .py(px(6.0))
        .border_1()
        .border_color(theme::RULE.opacity(0.3))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .flex_shrink_0()
                .gap(px(2.0))
                .child(
                    div()
                        .border_1()
                        .border_color(theme::RULE.opacity(0.3))
                        .px(px(6.0))
                        .py(px(2.0))
                        .text_size(px(BADGE_SIZE))
                        .text_color(theme::SECONDARY)
                        .child(label),
                )
                .children((index == 0).then(|| {
                    div()
                        .text_size(px(10.0))
                        .text_color(theme::SUCCESS)
                        .child("Latest")
                })),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .child(title)
                .child(
                    div()
                        .text_size(px(BADGE_SIZE))
                        .text_color(theme::TERTIARY)
                        .truncate()
                        .child(meta),
                ),
        )
        .child(download_button(version, window, cx));

    Hover::new(id)
        .background(gpui::transparent_black(), theme::RULE.opacity(0.18))
        .apply(row, window, cx)
}

/// The download action on a version row.
fn download_button(
    version: &ProjectVersion,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let version = version.clone();
    let id = ElementId::Name(format!("project-version-download-{}", version.id).into());
    let hovered = window.use_keyed_state(
        ElementId::NamedChild(id.clone().into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let is_hovered = *hovered.read(cx);
    let color = eased_hover_color(
        ElementId::NamedChild(id.clone().into(), "color".into()),
        is_hovered,
        theme::TERTIARY.into(),
        theme::PRIMARY.into(),
        window,
        cx,
    );

    let button = div()
        .id(id)
        .flex_shrink_0()
        .p(px(4.0))
        .cursor(CursorStyle::PointingHand)
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            crate::data::project_api::download_version(&version);
        })
        .child(download_arrow().size(px(14.0)).text_color(color));

    with_tooltip(
        button,
        "Download version",
        Position::Bottom,
        Some(hovered),
        cx,
    )
}
