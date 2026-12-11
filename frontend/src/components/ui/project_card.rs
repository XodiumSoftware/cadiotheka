//! Grid card summarizing a project.

use std::rc::Rc;

use gpui::{
    App, BoxShadow, CursorStyle, Div, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement, Styled, Window, div, hsla, px,
};

use gpui::prelude::FluentBuilder;
use shared::tags::Tag;

use crate::components::shortcuts::{self, ShortcutHandler};
use crate::components::ui::corner_frame::CornerFrame;
use crate::components::ui::icons::action::{download_arrow, heart, heart_filled};
use crate::components::ui::icons::detail::clock;
use crate::components::ui::kbd::{Kbd, Key, KeyCombo};
use crate::components::ui::overflow_row::{OverflowItem, tag_badge, tag_row};
use crate::components::ui::tooltip::tooltip_metric;
use crate::data::project::Project;
use crate::hover::{Hover, eased_hover_color};
use crate::theme;
use crate::utils::{
    format_number, format_number_full, format_time_ago, format_time_full, preview_favorite_count,
};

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

/// Called with a project id when its download chip is clicked.
pub(crate) type DownloadHandler = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// Called with a project id when the card body is clicked.
pub(crate) type OpenHandler = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// Called with an author account id when the author name is clicked.
pub(crate) type AuthorHandler = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// Called with a tag wire id when a tag badge is clicked as a filter.
pub(crate) type TagHandler = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// The optional click handlers wired into a card.
#[derive(Default, Clone)]
pub(crate) struct CardHandlers {
    /// Fires when the card body is clicked; `None` leaves the card inert.
    pub(crate) open: Option<OpenHandler>,
    /// Fires when the author name is clicked; `None` leaves it plain text.
    pub(crate) author: Option<AuthorHandler>,
    /// Fires when the heart is clicked; `None` makes the heart a read-only metric.
    pub(crate) favorite: Option<FavoriteHandler>,
    /// Fires when the download chip is clicked; `None` makes it read-only.
    pub(crate) download: Option<DownloadHandler>,
    /// Fires when a tag badge is clicked; `None` leaves tags inert labels.
    pub(crate) tag: Option<TagHandler>,
}

/// Distance the corner glyphs sit inside the card's border.
const CORNER_INSET: f32 = 7.0;

/// Renders one project as a framed card.
///
/// `viewer` is the signed-in account id, used to light the heart when that
/// account has favorited the project. `handlers` wires the clickable parts.
#[allow(clippy::too_many_arguments)]
pub(crate) fn project_card(
    id: impl Into<ElementId>,
    project: &Project,
    tags: &[Tag],
    viewer: Option<&str>,
    focused: bool,
    handlers: &CardHandlers,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let id = id.into();
    let badges: Vec<OverflowItem> = project
        .tags
        .iter()
        .map(|tag_id| tag_badge(tag_id, tags))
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
                    window,
                    cx,
                )),
        )
        .child(tag_row(
            ElementId::NamedChild(id.clone().into(), "tags".into()),
            &badges,
            handlers.tag.as_ref(),
            window,
            cx,
        ))
        .child(div().my(px(4.0)).h(px(1.0)).bg(theme::RULE.opacity(0.2)))
        .child(metrics(
            &id,
            project,
            viewer,
            handlers.favorite.clone(),
            handlers.download.clone(),
            window,
            cx,
        ));

    let card_id = project.id.clone();
    let surface_id = ElementId::NamedChild(id.clone().into(), "surface".into());
    let rest_border = if focused {
        theme::PRIMARY
    } else if project.is_draft() {
        theme::TERTIARY
    } else {
        theme::SECONDARY
    };
    let mut surface = div()
        .id(surface_id.clone())
        .size_full()
        .rounded_none()
        .border_2()
        .bg(theme::BASE)
        .border_color(rest_border)
        .when(project.is_draft(), Styled::border_dashed)
        .cursor(CursorStyle::PointingHand)
        .shadow(vec![BoxShadow::new(
            px(SHADOW_REST),
            px(SHADOW_REST),
            hsla(0.0, 0.0, 0.0, 0.8),
        )]);

    surface = Hover::new(surface_id)
        .border(rest_border, theme::PRIMARY)
        .apply(surface, window, cx);

    if let Some(handler) = handlers.open.clone() {
        surface = surface.on_click(move |_, window, cx| handler(&card_id, window, cx));
    }

    surface.child(
        CornerFrame::new(ElementId::NamedChild(id.into(), "frame".into()))
            .inset(CORNER_INSET)
            .content(body),
    )
}

/// A card pinned to the first grid cell while a filter is active.
///
/// Clicking it, or pressing its shortcut, clears the search query that every
/// filter is expressed as. The shortcut is reported here rather than bound, so
/// it is inert whenever this card is not on screen.
pub(crate) fn reset_filter_card(id: impl Into<ElementId>) -> impl IntoElement {
    let id = id.into();
    let combo = KeyCombo::new(&[Key::ALT, Key::char('r')]);
    let clear: ShortcutHandler = Rc::new(|window, cx| {
        let Some(Some(root)) = window.root::<crate::app::App>() else {
            return;
        };
        root.update(cx, |root, cx| root.clear_search(window, cx));
    });
    shortcuts::report(combo.clone(), clear.clone());

    let body = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .w_full()
        .h_full()
        .gap(px(8.0))
        .p(px(BODY_PADDING))
        .text_size(px(TITLE_SIZE))
        .text_color(theme::BLACK)
        .font_weight(FontWeight::BOLD)
        .child("Click to reset the filter")
        .child(
            Kbd::combo(
                ElementId::NamedChild(id.clone().into(), "kbd".into()),
                &combo,
            )
            .text_color(theme::BLACK),
        );

    div()
        .id(ElementId::NamedChild(id.clone().into(), "surface".into()))
        .size_full()
        .bg(theme::SECONDARY)
        .cursor(CursorStyle::PointingHand)
        .on_click(move |_, window, cx| clear(window, cx))
        .child(
            CornerFrame::new(ElementId::NamedChild(id.into(), "frame".into()))
                .black()
                .fill()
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
    window: &mut Window,
    cx: &mut App,
) -> gpui::Stateful<Div> {
    let hover_id = id.clone();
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
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                handler(&account_id, window, cx);
            });
        name_el = Hover::new(hover_id)
            .text(theme::SECONDARY, theme::PRIMARY)
            .apply(name_el, window, cx);
    }

    name_el
}

/// The download, favorite, and age row beneath the divider.
fn metrics(
    id: &ElementId,
    project: &Project,
    viewer: Option<&str>,
    on_favorite: Option<FavoriteHandler>,
    on_download: Option<DownloadHandler>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let favorites = u64::try_from(project.favorites.len()).unwrap_or(0);
    let timestamp = crate::data::project::timestamp_parsed(project);

    let download_id = ElementId::NamedChild(id.clone().into(), "downloads".into());
    let download_hovered = window.use_keyed_state(
        ElementId::NamedChild(download_id.clone().into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let is_download_hovered = *download_hovered.read(cx);
    let download_color = eased_hover_color(
        ElementId::NamedChild(download_id.clone().into(), "tint".into()),
        is_download_hovered,
        theme::TERTIARY.into(),
        theme::PRIMARY.into(),
        window,
        cx,
    );

    let downloads = tooltip_metric(
        download_id,
        format!("{} download(s)", format_number_full(project.downloads)),
        Some(download_hovered),
        cx,
    )
    .child(
        download_arrow()
            .size(px(METRIC_ICON_SIZE))
            .text_color(download_color),
    )
    .child(
        div()
            .text_color(download_color)
            .child(format_number(project.downloads)),
    );

    let downloads = match on_download {
        Some(handler) => {
            let project_id = project.id.clone();
            downloads
                .cursor(CursorStyle::PointingHand)
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    handler(&project_id, window, cx);
                })
                .into_any_element()
        }
        None => downloads.into_any_element(),
    };

    let is_favorited =
        viewer.is_some_and(|account_id| project.favorites.iter().any(|id| id == account_id));

    let favorite_id = ElementId::NamedChild(id.clone().into(), "favorites".into());
    let hovered = window.use_keyed_state(
        ElementId::NamedChild(favorite_id.clone().into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let is_hovered = *hovered.read(cx);

    let heart_color: Hsla = if is_favorited {
        eased_hover_color(
            ElementId::NamedChild(favorite_id.clone().into(), "heart".into()),
            is_hovered,
            theme::HEART.into(),
            theme::TERTIARY.into(),
            window,
            cx,
        )
    } else {
        eased_hover_color(
            ElementId::NamedChild(favorite_id.clone().into(), "heart".into()),
            is_hovered,
            theme::TERTIARY.into(),
            theme::HEART.into(),
            window,
            cx,
        )
    };

    let heart_icon = if is_favorited && !is_hovered {
        heart_filled()
            .size(px(METRIC_ICON_SIZE))
            .text_color(heart_color)
    } else {
        heart().size(px(METRIC_ICON_SIZE)).text_color(heart_color)
    };

    let shown_favorites = preview_favorite_count(favorites, is_favorited, is_hovered);

    let favorite_chip = tooltip_metric(
        favorite_id.clone(),
        format!("{shown_favorites} favorite(s)"),
        Some(hovered.clone()),
        cx,
    )
    .child(heart_icon)
    .child(
        div()
            .text_color(heart_color)
            .child(format_number(shown_favorites)),
    );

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
