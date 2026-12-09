//! Project detail modal: a project's viewer, versions, and metadata.
//!
//! Mirrors the Leptos layout: a wide box split into a left pane with the
//! "3D viewer" and "Versions" tabs, and a right column with the title, the
//! action row, the tags, and collaborators.
//!
//! The heavy parts are stubbed for now — the 3D viewer (4.4), the version
//! table, Markdown rendering (4.1), editing, and uploads all show placeholder
//! text rather than real behaviour.

use gpui::{
    CursorStyle, Div, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    Stateful, StatefulInteractiveElement, Styled, StyledImage, Window, div, px,
};

use crate::{
    app::App as RootView,
    components::ui::{
        icons::{
            action::{download_arrow, heart, heart_filled},
            detail::clock,
        },
        kbd::Kbd,
        modal::{CloseHandler, Modal},
        overflow_row::{OverflowItem, overflow_row},
        tooltip::{Position, tooltip_metric},
    },
    data::project::Project,
    hover::eased_hover_color,
    theme,
    utils::{format_number, format_number_full, format_time_full, preview_favorite_count},
};

/// Width the project box grows to, in pixels.
const WIDTH: f32 = 1100.0;

/// Height the project box grows to, in pixels.
const HEIGHT: f32 = 680.0;

/// Width of the left pane (viewer and versions), in pixels.
const PANE_WIDTH: f32 = 560.0;

/// Font size of the title.
const TITLE_SIZE: f32 = 18.0;

/// Font size of body copy.
const BODY_SIZE: f32 = 13.0;

/// Padding inside the outlined viewer pane.
const PANE_PADDING: f32 = 10.0;

/// Size of an author avatar in the authors card, in pixels.
const AUTHOR_AVATAR_SIZE: f32 = 36.0;

/// Offset of the hard drop shadow shared with [`Button`](crate::components::ui::button::Button)
/// and the project cards, in pixels.
const SHADOW_OFFSET: f32 = 4.0;

/// Horizontal gap between the two columns.
const COLUMN_GAP: f32 = 20.0;

/// Padding inside a bordered card.
const CARD_PADDING: f32 = 14.0;

/// Vertical gap between the cards in the right column.
const CARD_GAP: f32 = 12.0;

/// Builds the project detail modal, calling `on_close` on a backdrop click.
///
/// `tag_labels` maps a project's tag wire ids to their badge label and colour,
/// shared with the grid so the badges read the same in both places.
#[allow(clippy::too_many_arguments)]
pub(crate) fn project(
    project: &Project,
    tag_labels: &[(&str, String, Hsla)],
    collaborators: &[(String, String, Option<String>)],
    owner_avatar: Option<&str>,
    image_cache: &gpui::Entity<gpui::RetainAllImageCache>,
    viewer: Option<&str>,
    on_close: CloseHandler,
    window: &mut Window,
    cx: &mut gpui::App,
) -> impl IntoElement {
    Modal::new("project-modal")
        .max_width(WIDTH)
        .max_height(HEIGHT)
        .dashed(project.draft != 0)
        .on_close(on_close)
        .content(
            div()
                .flex()
                .flex_row()
                .w_full()
                .gap(px(COLUMN_GAP))
                .child(viewer_pane(project))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(CARD_GAP))
                        .child(title_card(project))
                        .child(action_card(project, viewer, window, cx))
                        .child(authors_card(
                            project,
                            collaborators,
                            owner_avatar,
                            image_cache,
                            window,
                            cx,
                        ))
                        .child(tags_card(tag_labels, project, window, cx)),
                ),
        )
}

/// The left pane: the viewer and versions tabs, framed over a stubbed body.
fn viewer_pane(project: &Project) -> Div {
    div()
        .flex()
        .flex_col()
        .w(px(PANE_WIDTH))
        .h_full()
        .flex_shrink_0()
        .gap(px(8.0))
        .p(px(PANE_PADDING))
        .border_1()
        .border_color(theme::RULE.opacity(0.3))
        .child(tab_bar())
        .child(
            div()
                .flex()
                .flex_1()
                .min_h(px(0.0))
                .items_center()
                .justify_center()
                .border_1()
                .border_color(theme::RULE.opacity(0.3))
                .text_size(px(BODY_SIZE))
                .text_color(theme::TERTIARY)
                .child(format!(
                    "TODO: 3D viewer and version table for \"{}\"",
                    project.title
                )),
        )
}

/// The tab bar drawn above the pane.
///
/// Both tabs are visual for now; selecting them is part of mounting the viewer
/// in 4.4 and the version list in 3.9.a.
fn tab_bar() -> Div {
    let tab = |id: &'static str, label: &'static str, active: bool| {
        let mut tab = div()
            .id(id)
            .px(px(10.0))
            .py(px(6.0))
            .border_b_2()
            .text_size(px(BODY_SIZE))
            .cursor(CursorStyle::PointingHand)
            .child(label);
        tab = if active {
            tab.border_color(theme::PRIMARY).text_color(theme::PRIMARY)
        } else {
            tab.border_color(gpui::transparent_black())
                .text_color(theme::TERTIARY)
        };
        tab
    };

    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(tab("project-tab-viewer", "3D viewer", true))
        .child(tab("project-tab-versions", "Versions", false))
}

/// The title at the top of the right column.
fn title_card(project: &Project) -> Div {
    card().child(
        div()
            .flex()
            .items_center()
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
            .child(Kbd::new("project-esc", "esc")),
    )
}

/// The action row: downloads, favorites, and the last update, mirroring the
/// metrics strip on a project card.
///
/// Each metric carries the same hover tooltip as its card counterpart, and the
/// favorite chip toggles the same way: the heart fills red while hovered or
/// favorited. The download count still needs the version endpoints.
fn action_card(
    project: &Project,
    viewer: Option<&str>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Div {
    let favorites = u64::try_from(project.favorites.len()).unwrap_or(0);
    let timestamp = crate::data::project::timestamp_parsed(project);
    let id = ElementId::from("project-modal-metrics");

    let downloads = tooltip_metric(
        ElementId::NamedChild(id.clone().into(), "downloads".into()),
        format!("{} download(s)", format_number_full(project.downloads)),
        None,
        cx,
    )
    .child(download_arrow().size(px(14.0)).text_color(theme::TERTIARY))
    .child(format_number(project.downloads));

    let favorite_id = ElementId::NamedChild(id.clone().into(), "favorites".into());
    let hovered = window.use_keyed_state(
        ElementId::NamedChild(favorite_id.clone().into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let is_hovered = *hovered.read(cx);
    let is_favorited =
        viewer.is_some_and(|account_id| project.favorites.iter().any(|id| id == account_id));

    let heart_color = if is_favorited {
        if is_hovered {
            theme::TERTIARY
        } else {
            theme::HEART
        }
    } else if is_hovered {
        theme::HEART
    } else {
        theme::TERTIARY
    };
    let heart_icon = if is_favorited && !is_hovered {
        heart_filled().size(px(14.0)).text_color(heart_color)
    } else {
        heart().size(px(14.0)).text_color(heart_color)
    };

    let shown_favorites = preview_favorite_count(favorites, is_favorited, is_hovered);
    let project_id = project.id.clone();
    let favorite = tooltip_metric(
        favorite_id,
        format!("{shown_favorites} favorite(s)"),
        Some(hovered),
        cx,
    )
    .child(heart_icon)
    .child(
        div()
            .text_color(heart_color)
            .child(format_number(shown_favorites)),
    )
    .cursor(CursorStyle::PointingHand)
    .on_click(move |_, window, cx| {
        cx.stop_propagation();
        let Some(Some(root)) = window.root::<RootView>() else {
            return;
        };
        let project_id = project_id.clone();
        root.update(cx, |root, cx| root.toggle_favorite(project_id, cx));
    });

    let updated = tooltip_metric(
        ElementId::NamedChild(id.into(), "updated".into()),
        format!("Updated {}", format_time_full(timestamp)),
        None,
        cx,
    )
    .child(clock().size(px(14.0)).text_color(theme::TERTIARY))
    .child(format_time_full(timestamp));

    card()
        .flex()
        .items_center()
        .gap(px(16.0))
        .text_size(px(BODY_SIZE))
        .text_color(theme::TERTIARY)
        .child(downloads)
        .child(favorite)
        .child(updated)
}

/// The authors card: the owner's avatar, then one per collaborator.
///
/// The owner is always known from the row; collaborators arrive as an account
/// id, a display name, and an optional avatar, so each falls back to a letter
/// placeholder taken from its id until accounts load.
fn authors_card(
    project: &Project,
    collaborators: &[(String, String, Option<String>)],
    owner_avatar: Option<&str>,
    image_cache: &gpui::Entity<gpui::RetainAllImageCache>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Div {
    card()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(section_label("Authors"))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(author_link(
                    &project.author_username,
                    &project.author,
                    &project.author_id,
                    owner_avatar,
                    ElementId::Name("project-author-owner".into()),
                    true,
                    image_cache,
                    window,
                    cx,
                ))
                .children(collaborators.iter().enumerate().map(
                    |(index, (account_id, name, url))| {
                        author_link(
                            name,
                            name,
                            account_id,
                            url.as_deref(),
                            ElementId::Name(format!("project-author-collaborator-{index}").into()),
                            false,
                            image_cache,
                            window,
                            cx,
                        )
                    },
                )),
        )
}

/// One clickable author avatar, with a tooltip naming the account.
///
/// Routes through [`App::open_author`](crate::app::App::open_author), which
/// swaps the project modal for the profile. `label` is drawn in the avatar
/// placeholder, `tooltip` is shown while hovered, and `account_id` is the id
/// that opens the profile.
#[allow(clippy::too_many_arguments)]
fn author_link(
    label: &str,
    tooltip: &str,
    account_id: &str,
    avatar_url: Option<&str>,
    id: ElementId,
    owner: bool,
    image_cache: &gpui::Entity<gpui::RetainAllImageCache>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let hovered = window.use_keyed_state(
        ElementId::NamedChild(id.clone().into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let is_hovered = *hovered.read(cx);
    let border = eased_hover_color(
        ElementId::NamedChild(id.clone().into(), "border".into()),
        is_hovered,
        gpui::transparent_black(),
        theme::PRIMARY.into(),
        window,
        cx,
    );

    let account_id = account_id.to_owned();
    let link = div()
        .id(id)
        .cursor(CursorStyle::PointingHand)
        .border_1()
        .border_color(border)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            let account_id = account_id.clone();
            root.update(cx, |root, cx| root.open_author(&account_id, cx));
        })
        .child(author_avatar(label, avatar_url, owner, image_cache));

    crate::components::ui::tooltip::with_tooltip(
        link,
        tooltip.to_owned(),
        Position::Bottom,
        Some(hovered),
        cx,
    )
}

/// One square author avatar, with a placeholder letter for an unknown account.
///
/// The owner gets the same username-derived colour the account menu uses for
/// them, so the two read as one identity. Collaborators only arrive as account
/// ids, so they keep the neutral background until accounts load.
fn author_avatar(
    label: &str,
    avatar_url: Option<&str>,
    owner: bool,
    image_cache: &gpui::Entity<gpui::RetainAllImageCache>,
) -> gpui::AnyElement {
    if let Some(url) = avatar_url {
        return gpui::img(url.to_owned())
            .image_cache(image_cache)
            .w(px(AUTHOR_AVATAR_SIZE))
            .h(px(AUTHOR_AVATAR_SIZE))
            .object_fit(gpui::ObjectFit::Cover)
            .shadow(vec![gpui::BoxShadow::new(
                px(SHADOW_OFFSET),
                px(SHADOW_OFFSET),
                gpui::hsla(0.0, 0.0, 0.0, 0.8),
            )])
            .into_any_element();
    }

    let background = if owner {
        crate::components::ui::account_menu::placeholder_color(label)
    } else {
        theme::RULE.opacity(0.15).into()
    };

    div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(AUTHOR_AVATAR_SIZE))
        .h(px(AUTHOR_AVATAR_SIZE))
        .border_1()
        .border_color(gpui::transparent_black())
        .bg(background)
        .shadow(vec![gpui::BoxShadow::new(
            px(SHADOW_OFFSET),
            px(SHADOW_OFFSET),
            gpui::hsla(0.0, 0.0, 0.0, 0.8),
        )])
        .text_size(px(16.0))
        .font_weight(FontWeight::BOLD)
        .text_color(if owner {
            theme::BLACK
        } else {
            theme::SECONDARY
        })
        .child(crate::utils::placeholder_letter(label))
        .into_any_element()
}

/// The tag badges card, folded into an overflow row.
fn tags_card(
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
    card()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(section_label("Tags"))
        .child(row)
}

/// A bordered card in the right column.
fn card() -> Div {
    div()
        .w_full()
        .p(px(CARD_PADDING))
        .border_1()
        .border_color(theme::RULE.opacity(0.3))
}

/// A small uppercase section heading.
fn section_label(text: &str) -> Div {
    div()
        .text_size(px(11.0))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::TERTIARY)
        .child(text.to_owned())
}
