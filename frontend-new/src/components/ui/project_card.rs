//! Grid card summarizing a project.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, BoxShadow, CursorStyle, Div, ElementId, Entity, FontWeight, Hsla,
    InteractiveElement, IntoElement, ParentElement, Pixels, StatefulInteractiveElement, Styled,
    Window, div, hsla, px,
};
use gpui_base::ElementExt;

use gpui::prelude::FluentBuilder;

use crate::components::ui::corner_frame::{CornerFrame, Corners};
use crate::components::ui::icons::misc::{clock, download_arrow, heart, heart_filled};
use crate::components::ui::overflow_row::{OverflowItem, overflow_row};
use crate::components::ui::tooltip::{Position, TooltipGlobal};
use crate::data::project::Project;
use crate::format::{format_number, format_number_full, format_time_ago, format_time_full};
use crate::theme;

/// Width of the shadow drawn under a resting card.
const SHADOW_REST: f32 = 4.0;

/// Padding inside the card body.
///
/// Kept well clear of [`CORNER_INSET`] so the glyphs never crowd the content.
const BODY_PADDING: f32 = 24.0;

/// Font size of the title row.
const TITLE_SIZE: f32 = 16.0;

/// Font size of the footer metrics.
const METRIC_SIZE: f32 = 12.0;

/// Size of the icons in the footer metrics.
const METRIC_ICON_SIZE: f32 = 14.0;

/// Called with a project id when its heart is clicked.
pub(crate) type FavoriteHandler = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// Called with a project id when the card body is clicked.
pub(crate) type OpenHandler = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// Called with an author account id when the author name is clicked.
pub(crate) type AuthorHandler = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// The optional click handlers wired into a card.
#[derive(Default, Clone)]
pub(crate) struct CardHandlers {
    /// Fires when the card body is clicked; `None` leaves the card inert.
    pub(crate) open: Option<OpenHandler>,
    /// Fires when the author name is clicked; `None` leaves it plain text.
    pub(crate) author: Option<AuthorHandler>,
    /// Fires when the heart is clicked; `None` makes the heart a read-only metric.
    pub(crate) favorite: Option<FavoriteHandler>,
}

/// Distance the corner glyphs sit inside the card's border.
const CORNER_INSET: f32 = 7.0;

/// Renders one project as a framed card.
///
/// `viewer` is the signed-in account id, used to light the heart when that
/// account has favorited the project. `handlers` wires the clickable parts.
pub(crate) fn project_card(
    id: impl Into<ElementId>,
    project: &Project,
    tag_labels: &[(&str, String, Hsla)],
    viewer: Option<&str>,
    focused: bool,
    handlers: &CardHandlers,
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
                .flex_nowrap()
                .w_full()
                .items_baseline()
                .gap(px(4.0))
                .child(
                    div()
                        .flex_shrink_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_color(theme::PRIMARY)
                        .font_weight(FontWeight::BOLD)
                        .child(project.title.clone()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(theme::TERTIARY)
                        .font_weight(FontWeight::NORMAL)
                        .child("by"),
                )
                .child(author_name(
                    ElementId::NamedChild(id.clone().into(), "author".into()),
                    project.author.clone(),
                    project.author_id.clone(),
                    handlers.author.clone(),
                )),
        )
        .child(overflow_row(
            ElementId::NamedChild(id.clone().into(), "tags".into()),
            &tags,
            window,
            cx,
        ))
        .child(div().my(px(4.0)).h(px(1.0)).bg(theme::RULE.opacity(0.2)))
        .child(metrics(
            &id,
            project,
            viewer,
            handlers.favorite.clone(),
            window,
            cx,
        ));

    let card_id = project.id.clone();
    let mut surface = div()
        .id(ElementId::NamedChild(id.clone().into(), "surface".into()))
        .size_full()
        .rounded_none()
        .border_2()
        .bg(theme::BASE)
        .border_color(if focused {
            theme::PRIMARY
        } else {
            theme::SECONDARY
        })
        .when(project.draft != 0, |style| {
            style.border_dashed().border_color(theme::TERTIARY)
        })
        .hover(|style| style.border_color(theme::PRIMARY))
        .cursor(CursorStyle::PointingHand)
        .shadow(vec![BoxShadow::new(
            px(SHADOW_REST),
            px(SHADOW_REST),
            hsla(0.0, 0.0, 0.0, 0.8),
        )]);

    if let Some(handler) = handlers.open.clone() {
        surface = surface.on_click(move |_, window, cx| handler(&card_id, window, cx));
    }

    surface.child(
        CornerFrame::new(ElementId::NamedChild(id.into(), "frame".into()))
            .corners(Corners::Square)
            .inset(CORNER_INSET)
            .content(body),
    )
}

/// The author's display name, styled as a link that opens their profile.
///
/// The click is consumed here so it does not also bubble to the card surface
/// and open the project instead.
fn author_name(
    id: ElementId,
    name: String,
    account_id: String,
    on_author: Option<AuthorHandler>,
) -> gpui::Stateful<Div> {
    let mut name_el = div()
        .id(id)
        .flex_shrink_0()
        .truncate()
        .text_color(theme::SECONDARY)
        .font_weight(FontWeight::SEMIBOLD)
        .child(name);

    if let Some(handler) = on_author {
        name_el = name_el
            .cursor(CursorStyle::PointingHand)
            .hover(|style| style.text_color(theme::PRIMARY))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                handler(&account_id, window, cx);
            });
    }

    name_el
}

/// The download, favorite, and age row beneath the divider.
fn metrics(
    id: &ElementId,
    project: &Project,
    viewer: Option<&str>,
    on_favorite: Option<FavoriteHandler>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let favorites = u64::try_from(project.favorites.len()).unwrap_or(0);
    let timestamp = project.timestamp_parsed();

    let downloads = tooltip_metric(
        ElementId::NamedChild(id.clone().into(), "downloads".into()),
        format!("{} downloads", format_number_full(project.downloads)),
        None,
        cx,
    )
    .child(
        download_arrow()
            .size(px(METRIC_ICON_SIZE))
            .text_color(theme::TERTIARY),
    )
    .child(format_number(project.downloads));

    let is_favorited =
        viewer.is_some_and(|account_id| project.favorites.iter().any(|id| id == account_id));

    let favorite_id = ElementId::NamedChild(id.clone().into(), "favorites".into());
    let hovered = window.use_keyed_state(
        ElementId::NamedChild(favorite_id.clone().into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let is_hovered = *hovered.read(cx);

    let heart_color: Hsla = if is_favorited || is_hovered {
        theme::PINK.into()
    } else {
        theme::TERTIARY.into()
    };

    let heart_icon = if is_favorited {
        heart_filled()
            .size(px(METRIC_ICON_SIZE))
            .text_color(heart_color)
    } else {
        heart().size(px(METRIC_ICON_SIZE)).text_color(heart_color)
    };

    let favorite_chip = tooltip_metric(
        favorite_id.clone(),
        format!("{favorites} favorites"),
        Some(hovered.clone()),
        cx,
    )
    .child(heart_icon)
    .child(format_number(favorites));

    let favorite_chip = match on_favorite {
        Some(handler) => {
            let project_id = project.id.clone();
            favorite_chip
                .cursor(CursorStyle::PointingHand)
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    handler(&project_id, window, cx);
                })
                .into_any_element()
        }
        None => favorite_chip.into_any_element(),
    };

    let updated = tooltip_metric(
        ElementId::NamedChild(id.clone().into(), "updated".into()),
        format!("Updated {}", format_time_full(timestamp)),
        None,
        cx,
    )
    .child(
        clock()
            .size(px(METRIC_ICON_SIZE))
            .text_color(theme::TERTIARY),
    )
    .child(format_time_ago(timestamp));

    div()
        .flex()
        .items_center()
        .gap(px(16.0))
        .text_size(px(METRIC_SIZE))
        .text_color(theme::TERTIARY)
        .child(downloads)
        .child(favorite_chip)
        .child(updated)
}

/// Builds a metric chip and wires its hover tooltip.
///
/// When `hover_flag` is given, the chip's hover state is also written into it,
/// so elements inside can recolor while hovered without a second `on_hover`.
fn tooltip_metric(
    id: ElementId,
    label: String,
    hover_flag: Option<Entity<bool>>,
    cx: &mut App,
) -> gpui::Stateful<Div> {
    let state = div().id(id).flex().items_center().gap(px(4.0));

    let Some(slot) = cx
        .try_global::<TooltipGlobal>()
        .map(|global| global.0.clone())
    else {
        return state;
    };

    let bounds = Rc::new(Cell::new(None::<Bounds<Pixels>>));
    let writer = bounds.clone();

    state
        .on_prepaint(move |rect, _, _| writer.set(Some(rect)))
        .on_hover(move |hovered, _, cx| {
            slot.update(cx, |slot, cx| {
                slot.hovered = *hovered;
                if *hovered {
                    slot.label = Some(label.clone());
                    slot.bounds = bounds.get();
                    slot.position = Position::Top;
                }
                cx.notify();
            });
            if let Some(flag) = &hover_flag {
                flag.update(cx, |flag, cx| {
                    *flag = *hovered;
                    cx.notify();
                });
            }
        })
}
