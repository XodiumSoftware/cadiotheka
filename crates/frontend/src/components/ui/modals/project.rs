//! Project detail modal: a project's viewer, versions, and metadata.
//!
//! Mirrors the Leptos layout: a box split into a tiled left pane for the
//! model, cross sections, and parameters, and a right column with the title,
//! the action row, the tags, the versions, and collaborators.
//!
//! The heavy parts are stubbed for now — the 3D viewer (4.4) and uploads have no
//! real behaviour yet.

use super::author_picker::author_picker;
use super::profile::text_action;
use super::project_delete::project_delete;
use super::project_versions::{VersionsState, versions_card};
use super::project_viewer::{DIVIDER_WIDTH, TileLayout, pane_divider, viewer_pane};
use super::tag_picker::tag_picker;
use gpui::prelude::FluentBuilder;
use gpui::{
    CursorStyle, Div, ElementId, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, StyledImage, Window,
    div, px,
};
use gpui_base::input::InputState;
use gpui_base::{Scrollbar, ScrollbarMode};
use shared::tags::Tag;
use std::rc::Rc;

use crate::{
    app::App as RootView,
    components::ui::{
        icons::{
            action::{download_arrow, heart, heart_filled, minus, pencil, plus, trash},
            detail::clock,
        },
        kbd::Kbd,
        modal::{CloseHandler, Modal},
        overflow_row::{OverflowItem, tag_badge, tag_row},
        project_card::TagHandler,
        switch::Switch,
        tooltip::{Position, tooltip_metric, with_tooltip},
    },
    data::account_api::PublicAccount,
    data::project::{Project, ProjectMode},
    hover::{Hover, eased_hover_color},
    theme,
    three_d_viewer::{host::ModelViewer, state::ViewState},
    utils::{format_number, format_number_full, format_time_full, preview_favorite_count},
};

/// Gap kept between the project box and the window edges, in pixels.
///
/// The box fills the rest of the window, so the gap is all that separates it
/// from the page.
const EDGE_GAP: f32 = 24.0;

/// Width of the right column (title, actions, authors, tags), in pixels.
const RIGHT_COLUMN_WIDTH: f32 = 400.0;

/// Font size of the title.
const TITLE_SIZE: f32 = 18.0;

/// Height of the title input while editing, in pixels.
const TITLE_INPUT_HEIGHT: f32 = 28.0;

/// Opacity the title text fades to while its row is hovered.
const HOVER_VEIL: f32 = 0.6;

/// Font size of body copy.
const BODY_SIZE: f32 = 13.0;

/// Size of an author avatar in the authors card, in pixels.
const AUTHOR_AVATAR_SIZE: f32 = 36.0;

/// Padding inside a bordered card.
const CARD_PADDING: f32 = 14.0;

/// Vertical gap between the cards in the right column.
const CARD_GAP: f32 = 12.0;

/// How the authors card behaves for the project being shown.
#[derive(Clone, Copy)]
pub(crate) struct AuthorsEditor<'a> {
    /// Whether the viewer may change the credited authors.
    pub(crate) editable: bool,
    /// Whether the row is showing its remove and add controls.
    pub(crate) editing: bool,
    /// Whether the people picker is open over the modal.
    pub(crate) picker_open: bool,
    /// The picker's search field, created when it first opens.
    pub(crate) search: Option<&'a Entity<InputState>>,
    /// Text typed into the picker, used to filter the account list.
    pub(crate) query: &'a str,
    /// Public accounts the picker can offer.
    pub(crate) candidates: &'a [PublicAccount],
}

/// The tag catalog and picker state the project modal reads.
#[derive(Clone, Copy)]
pub(crate) struct TagEditor<'a> {
    /// Every tag in the catalog, for badges and the picker.
    pub(crate) catalog: &'a [Tag],
    /// Whether the tag picker is open over the modal.
    pub(crate) picker_open: bool,
    /// The picker's search field, created when it first opens.
    pub(crate) search: Option<&'a Entity<InputState>>,
    /// Text typed into the picker, used to filter the catalog.
    pub(crate) query: &'a str,
}

/// The typed-name delete confirmation the project modal reads.
#[derive(Clone, Copy)]
pub(crate) struct DeleteEditor<'a> {
    /// Exact text the user must type.
    pub(crate) confirm_name: &'a str,
    /// The confirmation input.
    pub(crate) input: &'a Entity<InputState>,
    /// Whether the typed text currently matches.
    pub(crate) matched: bool,
}

/// Builds the project detail modal, calling `on_close` on a backdrop click.
///
/// `tags` carries the catalog the badges and the picker resolve ids against,
/// shared with the grid so the badges read the same in both places.
#[allow(clippy::too_many_arguments)]
pub(crate) fn project(
    project: &Project,
    tags: TagEditor<'_>,
    delete: Option<DeleteEditor<'_>>,
    collaborators: &[(String, String, Option<String>)],
    owner_avatar: Option<&str>,
    image_cache: &Entity<gpui::RetainAllImageCache>,
    viewer: Option<&str>,
    title_edit: Option<&Entity<InputState>>,
    authors: AuthorsEditor<'_>,
    versions: VersionsState<'_>,
    model_viewer: &Entity<ModelViewer>,
    cross_viewer: &Entity<ModelViewer>,
    saved_view: Option<ViewState>,
    viewer_opacity: f32,
    exiting: bool,
    on_close: CloseHandler,
    window: &mut Window,
    cx: &mut gpui::App,
) -> impl IntoElement {
    let dialog_open = authors.picker_open || tags.picker_open || delete.is_some();
    Modal::new("project-modal")
        .fill(EDGE_GAP)
        .dashed(project.is_draft())
        .on_close(on_close)
        .content({
            let tiles = window.use_keyed_state(ElementId::from("project-tiles"), cx, |_, _| {
                TileLayout::default()
            });
            let details =
                window.use_keyed_state(ElementId::from("project-details-collapsed"), cx, |_, _| {
                    false
                });
            let is_collapsed = *details.read(cx);
            let widget_scroll = window
                .use_keyed_state(ElementId::from("project-widgets-scroll"), cx, |_, _| {
                    gpui::ScrollHandle::new()
                })
                .read(cx)
                .clone();
            let editable = project.is_draft() && viewer.is_some_and(|id| id == project.author_id);
            let no_versions = versions.known_empty();
            div()
                .flex()
                .flex_col()
                .w_full()
                .h_full()
                .child(mode_bar(
                    project,
                    viewer,
                    no_versions,
                    is_collapsed,
                    window,
                    cx,
                ))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_1()
                        .min_h(px(0.0))
                        .w_full()
                        .child(viewer_pane(
                            &tiles,
                            project,
                            versions.items,
                            versions.selected,
                            versions.version_rename,
                            versions.version_label_edit,
                            versions.loading,
                            dialog_open,
                            model_viewer,
                            cross_viewer,
                            saved_view,
                            viewer_opacity,
                            exiting,
                            editable,
                            window,
                            cx,
                        ))
                        .child(pane_divider(details, is_collapsed, window, cx))
                        .children((!is_collapsed).then(|| {
                            // The widget column scrolls on its own so a short window
                            // keeps every card reachable instead of clipping the last
                            // ones off the modal's bottom edge. A scrollbar rides over
                            // the column's right edge so the user can see it scrolls.
                            div()
                                .relative()
                                .w(px(RIGHT_COLUMN_WIDTH))
                                .flex_shrink_0()
                                .h_full()
                                .min_h(px(0.0))
                                .child(
                                    div()
                                        .id("project-widgets-scroll")
                                        .flex()
                                        .flex_col()
                                        .size_full()
                                        .overflow_y_scroll()
                                        .track_scroll(&widget_scroll)
                                        .gap(px(CARD_GAP))
                                        .child(title_card(
                                            project, editable, title_edit, window, cx,
                                        ))
                                        .child(action_card(project, viewer, window, cx))
                                        .child(authors_card(
                                            project,
                                            collaborators,
                                            owner_avatar,
                                            image_cache,
                                            authors,
                                            window,
                                            cx,
                                        ))
                                        .children(tags_card(
                                            project,
                                            tags.catalog,
                                            editable,
                                            window,
                                            cx,
                                        ))
                                        .child(versions_card(versions, window, cx)),
                                )
                                .child(
                                    Scrollbar::vertical(&widget_scroll)
                                        .mode(ScrollbarMode::Hover)
                                        .styles(|styles| {
                                            styles
                                                .thumb(|thumb| thumb.bg(theme::SECONDARY))
                                                .thumb_hover(|thumb| thumb.bg(theme::SECONDARY))
                                                .thumb_active(|thumb| thumb.bg(theme::SECONDARY))
                                        }),
                                )
                        })),
                )
                .children(
                    authors
                        .search
                        .filter(|_| authors.picker_open)
                        .map(|search| {
                            let on_close: CloseHandler = Box::new(|_, window, cx| {
                                let Some(Some(root)) = window.root::<RootView>() else {
                                    return;
                                };
                                root.update(cx, RootView::close_authors_picker);
                            });
                            author_picker(
                                project,
                                authors.query,
                                authors.candidates,
                                search,
                                image_cache,
                                on_close,
                                window,
                                cx,
                            )
                        }),
                )
                .children(tags.search.filter(|_| tags.picker_open).map(|search| {
                    let on_close: CloseHandler = Box::new(|_, window, cx| {
                        let Some(Some(root)) = window.root::<RootView>() else {
                            return;
                        };
                        root.update(cx, RootView::close_tag_picker);
                    });
                    tag_picker(
                        project,
                        tags.catalog,
                        tags.query,
                        search,
                        on_close,
                        window,
                        cx,
                    )
                }))
                .children(delete.map(|delete| {
                    let on_close: CloseHandler = Box::new(|_, window, cx| {
                        let Some(Some(root)) = window.root::<RootView>() else {
                            return;
                        };
                        root.update(cx, RootView::cancel_project_delete);
                    });
                    project_delete(
                        delete.confirm_name,
                        delete.input,
                        delete.matched,
                        on_close,
                        window,
                        cx,
                    )
                }))
        })
}
/// The title row at the top of the right column.
///
/// Mirrors the profile BIO row: owners get a hover-tinted, click-to-edit box,
/// and editing swaps in a focused input with a counter and Save/Cancel. The
/// affordance only exists while the project is a draft, so a published project
/// is as inert as one viewed by somebody else. A draft with no title keeps its
/// resting border in the error colour, flagging the missing title before it is
/// published.
fn title_card(
    project: &Project,
    editable: bool,
    title_edit: Option<&Entity<InputState>>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let needs_title = project.is_draft() && project.title.is_empty();
    let rest_border = if needs_title {
        theme::ERROR
    } else {
        theme::RULE.opacity(0.3)
    };

    if let Some(input) = title_edit {
        let count = input.read(cx).value().chars().count();
        let out_of_range = count == 0 || count >= shared::validation::MAX_TITLE_LENGTH;
        let border = if out_of_range {
            theme::ERROR
        } else {
            theme::RULE.opacity(0.3)
        };
        return card()
            .id(ElementId::Name("project-title-box-edit".into()))
            .border_color(border)
            .child(title_edit_content(input, window, cx));
    }

    let group: SharedString = "project-title-row".into();
    let box_id = ElementId::Name("project-title-box".into());
    let mut box_ = card()
        .id(box_id.clone())
        .border_color(rest_border)
        .group(group.clone())
        .child(title_text(project, group, editable));

    if editable {
        let project_id = project.id.clone();
        let title = project.title.clone();
        box_ = box_
            .cursor(CursorStyle::PointingHand)
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                let Some(Some(root)) = window.root::<RootView>() else {
                    return;
                };
                root.update(cx, |root, cx| {
                    root.start_title_edit(project_id.clone(), title.clone(), window, cx);
                });
            });
        box_ = Hover::new(box_id)
            .border(rest_border, theme::PRIMARY)
            .apply(box_, window, cx);
    }

    box_
}

/// The read-only title, with the hover veil and pencil the profile bio uses.
fn title_text(project: &Project, group: SharedString, editable: bool) -> Div {
    div()
        .relative()
        .w_full()
        .min_w(px(0.0))
        .text_size(px(TITLE_SIZE))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::PRIMARY)
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .truncate()
                .when(editable, |text| {
                    text.group_hover(group.clone(), |style| style.opacity(HOVER_VEIL))
                })
                .child(project.title.clone()),
        )
        .when(editable, |content| {
            content.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(0.0)
                    .group_hover(group, |style| style.opacity(1.0))
                    .child(pencil().size(px(20.0)).text_color(theme::PRIMARY)),
            )
        })
}

/// The inline title editor: a single-line input, a character counter, and plain
/// Save/Cancel actions.
fn title_edit_content(input: &Entity<InputState>, window: &mut Window, cx: &mut gpui::App) -> Div {
    let count = input.read(cx).value().chars().count();
    let counter_color = if count >= shared::validation::MAX_TITLE_LENGTH {
        theme::ERROR
    } else {
        theme::TERTIARY
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .text_size(px(TITLE_SIZE))
        .text_color(theme::PRIMARY)
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .h(px(TITLE_INPUT_HEIGHT))
                .font_weight(FontWeight::BOLD)
                .child(gpui_base::Input::new(input)),
        )
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(11.0))
                .child(div().text_color(counter_color).child(format!(
                    "({count}/{})",
                    shared::validation::MAX_TITLE_LENGTH
                )))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(text_action(
                            "project-title-cancel",
                            "Cancel",
                            theme::TERTIARY,
                            theme::ERROR,
                            RootView::cancel_title_edit,
                            window,
                            cx,
                        ))
                        .child(text_action(
                            "project-title-save",
                            "Save",
                            theme::PRIMARY,
                            theme::SUCCESS,
                            RootView::save_title,
                            window,
                            cx,
                        )),
                ),
        )
}

/// The action row: downloads, favorites, and the last update, mirroring the
/// metrics strip on a project card.
///
/// Each metric carries the same hover tooltip as its card counterpart, the
/// favorite chip toggles the same way, and the download chip saves the newest
/// IFC version when the project has one.
fn action_card(
    project: &Project,
    viewer: Option<&str>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Div {
    let favorites = u64::try_from(project.favorites.len()).unwrap_or(0);
    let timestamp = crate::data::project::timestamp_parsed(project);
    let id = ElementId::from("project-modal-metrics");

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
    let download_project_id = project.id.clone();

    let downloads = tooltip_metric(
        download_id,
        format!("{} download(s)", format_number_full(project.downloads)),
        Some(download_hovered),
        cx,
    )
    .child(download_arrow().size(px(14.0)).text_color(download_color))
    .child(
        div()
            .text_color(download_color)
            .child(format_number(project.downloads)),
    )
    .cursor(CursorStyle::PointingHand)
    .on_click(move |_, window, cx| {
        cx.stop_propagation();
        let Some(Some(root)) = window.root::<RootView>() else {
            return;
        };
        let project_id = download_project_id.clone();
        root.update(cx, |root, cx| root.download_latest_version(project_id, cx));
    });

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
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(16.0))
                .child(downloads)
                .child(favorite)
                .child(updated),
        )
}

/// The toolbar above the panes: the tile-drag hint, the publication switch,
/// and the escape hint.
///
/// The hint is centred over the viewer pane's column, so it lines up with the
/// tiles rather than the whole modal. The switch only appears for the project's
/// author, while the keycap reminds everyone that Escape closes the modal.
fn mode_bar(
    project: &Project,
    viewer: Option<&str>,
    no_versions: bool,
    details_open: bool,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Div {
    let editable = viewer.is_some_and(|id| id == project.author_id);
    let details_width = if details_open {
        RIGHT_COLUMN_WIDTH + DIVIDER_WIDTH
    } else {
        0.0
    };

    div()
        .relative()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(8.0))
        .w_full()
        .flex_shrink_0()
        .pb(px(8.0))
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .right(px(details_width))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(theme::TERTIARY)
                        .child("Drag the tile headers to dock · drag the edges to resize"),
                ),
        )
        .children(editable.then(|| status_switch(project, no_versions, window, cx)))
        .children(
            (editable && project.is_draft()).then(|| delete_project_button(project, window, cx)),
        )
        .child(Kbd::new("project-esc", "esc"))
}

/// The draft-only project delete action in the toolbar.
///
/// Clicking opens the typed-name confirmation instead of deleting immediately.
/// An untitled draft has no name to type, so it asks for `delete` instead.
fn delete_project_button(
    project: &Project,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let project_id = project.id.clone();
    let confirm_name = if project.title.is_empty() {
        "delete".to_owned()
    } else {
        project.title.clone()
    };
    let id = ElementId::Name("project-delete".into());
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
        theme::ERROR.into(),
        window,
        cx,
    );

    let button = div()
        .id(id)
        .flex_shrink_0()
        .p(px(4.0))
        .cursor(CursorStyle::PointingHand)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            let project_id = project_id.clone();
            let confirm_name = confirm_name.clone();
            root.update(cx, move |root, cx| {
                root.start_project_delete(project_id, confirm_name, window, cx);
            });
        })
        .child(trash().size(px(14.0)).text_color(color));

    with_tooltip(
        button,
        "Delete project",
        Position::Bottom,
        Some(hovered),
        cx,
    )
}

/// The draft/published switch in the toolbar.
///
/// Checked means published. The label lives in the hover tooltip. While a
/// required field is flagged the switch dims, but stays clickable so pressing
/// it can explain why. A draft needs a title and at least one IFC version
/// before it can be published.
fn status_switch(
    project: &Project,
    no_versions: bool,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let mode = project.mode();
    let project_id = project.id.clone();
    let tooltip = mode.display_name();
    let missing_title = project.is_draft() && project.title.is_empty();
    let missing_version = project.is_draft() && no_versions;
    let valid = !missing_title && !missing_version;

    let switch = Switch::new("project-status-switch")
        .checked(!mode.is_draft())
        .tooltip(tooltip, Position::Top)
        .on_change(move |published, window, cx| {
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            if !valid {
                root.update(cx, |root, cx| {
                    let message = if missing_title {
                        "Complete the required fields marked in red"
                    } else {
                        "Upload an IFC model before publishing the project"
                    };
                    root.show_toast(message, cx);
                });
                return;
            }
            let target = if published {
                ProjectMode::Published
            } else {
                ProjectMode::Draft
            };
            let project_id = project_id.clone();
            root.update(cx, |root, cx| {
                root.set_project_mode(project_id, target, cx);
            });
        });
    let icon_color = if mode.is_draft() {
        theme::BASE
    } else {
        theme::SECONDARY
    };
    let switch = switch.icon(pencil().size(px(10.0)).text_color(icon_color));
    let switch = switch.build(window, cx);

    if valid { switch } else { switch.opacity(0.5) }
}

/// The authors card: the owner's avatar, then one per collaborator.
///
/// The owner is always known from the row; collaborators arrive as an account
/// id, a display name, and an optional avatar, so each falls back to a letter
/// placeholder taken from its id until accounts load. Owners can hover the card
/// to reveal a pencil and click it to enter edit mode, where collaborators gain
/// a remove overlay and a dashed add tile opens the people picker.
fn authors_card(
    project: &Project,
    collaborators: &[(String, String, Option<String>)],
    owner_avatar: Option<&str>,
    image_cache: &Entity<gpui::RetainAllImageCache>,
    authors: AuthorsEditor<'_>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let group: SharedString = "project-authors-row".into();
    let editing = authors.editable && authors.editing;
    let can_edit = authors.editable && !authors.editing;

    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .child(section_label("Authors"))
        .children(editing.then(|| {
            text_action(
                "project-authors-done",
                "Done",
                theme::PRIMARY,
                theme::SUCCESS,
                RootView::end_authors_edit,
                window,
                cx,
            )
        }));

    let owner = if editing {
        author_avatar(
            &project.author,
            owner_avatar,
            true,
            AUTHOR_AVATAR_SIZE,
            image_cache,
        )
    } else {
        author_link(
            &project.author_username,
            &project.author,
            &project.author_id,
            owner_avatar,
            ElementId::Name("project-author-owner".into()),
            true,
            image_cache,
            window,
            cx,
        )
        .into_any_element()
    };

    let avatars = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .when(can_edit, |row| {
            row.group_hover(group.clone(), |style| style.opacity(HOVER_VEIL))
        })
        .child(owner)
        .children(
            collaborators
                .iter()
                .enumerate()
                .map(|(index, (account_id, name, url))| {
                    if editing {
                        collaborator_remove_tile(
                            index,
                            &project.id,
                            account_id,
                            name,
                            url.as_deref(),
                            image_cache,
                            cx,
                        )
                        .into_any_element()
                    } else {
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
                        .into_any_element()
                    }
                }),
        )
        .children(editing.then(|| add_author_tile(window, cx)));

    let row = div().w_full().child(avatars);

    let card_id = ElementId::Name("project-authors-card".into());
    let mut card = card()
        .id(card_id.clone())
        .flex()
        .flex_col()
        .gap(px(10.0))
        .group(group.clone())
        .relative()
        .when(can_edit, |card| {
            card.cursor(CursorStyle::PointingHand)
                .on_click(|_, window, cx| {
                    cx.stop_propagation();
                    let Some(Some(root)) = window.root::<RootView>() else {
                        return;
                    };
                    root.update(cx, RootView::begin_authors_edit);
                })
        })
        .child(header)
        .child(row);

    if can_edit {
        card = card.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.0)
                .group_hover(group, |style| style.opacity(1.0))
                .child(pencil().size(px(20.0)).text_color(theme::PRIMARY)),
        );
    }

    if can_edit {
        Hover::new(card_id)
            .border(theme::RULE.opacity(0.3), theme::PRIMARY)
            .apply(card, window, cx)
    } else {
        card
    }
}

/// One collaborator tile in edit mode: the avatar, with a red minus overlay on
/// hover that removes the credit when clicked.
#[allow(clippy::too_many_arguments)]
fn collaborator_remove_tile(
    index: usize,
    project_id: &str,
    account_id: &str,
    label: &str,
    avatar_url: Option<&str>,
    image_cache: &Entity<gpui::RetainAllImageCache>,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let group: SharedString = format!("project-collaborator-remove-{index}").into();
    let id = ElementId::Name(format!("project-collaborator-tile-{index}").into());
    let project_id = project_id.to_owned();
    let account_id = account_id.to_owned();
    let label = label.to_owned();

    let tile = div()
        .id(id)
        .group(group.clone())
        .relative()
        .cursor(CursorStyle::PointingHand)
        .child(author_avatar(
            label.as_str(),
            avatar_url,
            false,
            AUTHOR_AVATAR_SIZE,
            image_cache,
        ))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::ERROR)
                .opacity(0.0)
                .group_hover(group, |style| style.opacity(1.0))
                .child(minus().size(px(20.0)).text_color(theme::BLACK)),
        )
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            let project_id = project_id.clone();
            let account_id = account_id.clone();
            root.update(cx, |root, cx| {
                root.remove_collaborator(project_id, &account_id, cx);
            });
        });

    with_tooltip(tile, label, Position::Bottom, None, cx)
}

/// The dashed add tile at the end of the authors row in edit mode.
///
/// Hovering fills it green and tints the border and plus with the primary
/// colour, mirroring the provider tiles in the profile modal.
fn add_author_tile(window: &mut Window, cx: &mut gpui::App) -> Stateful<Div> {
    let group: SharedString = "project-author-add".into();
    let id = ElementId::Name("project-author-add".into());

    let tile = div()
        .id(id.clone())
        .group(group.clone())
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .size(px(AUTHOR_AVATAR_SIZE))
        .border_1()
        .border_dashed()
        .border_color(theme::RULE.opacity(0.3))
        .cursor(CursorStyle::PointingHand)
        .child(plus().size(px(18.0)).text_color(theme::TERTIARY))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::SUCCESS)
                .opacity(0.0)
                .group_hover(group, |style| style.opacity(1.0))
                .child(plus().size(px(18.0)).text_color(theme::PRIMARY)),
        )
        .on_click(|_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            root.update(cx, |root, cx| root.open_authors_picker(window, cx));
        });

    Hover::new(id)
        .border(theme::RULE.opacity(0.3), theme::PRIMARY)
        .apply(tile, window, cx)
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
    image_cache: &Entity<gpui::RetainAllImageCache>,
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
        .child(author_avatar(
            label,
            avatar_url,
            owner,
            AUTHOR_AVATAR_SIZE,
            image_cache,
        ));

    with_tooltip(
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
pub(crate) fn author_avatar(
    label: &str,
    avatar_url: Option<&str>,
    owner: bool,
    size: f32,
    image_cache: &Entity<gpui::RetainAllImageCache>,
) -> gpui::AnyElement {
    let shadow = size / 9.0;

    if let Some(url) = avatar_url {
        return gpui::img(url.to_owned())
            .image_cache(image_cache)
            .w(px(size))
            .h(px(size))
            .object_fit(gpui::ObjectFit::Cover)
            .shadow(vec![gpui::BoxShadow::new(
                px(shadow),
                px(shadow),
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
        .w(px(size))
        .h(px(size))
        .border_1()
        .border_color(gpui::transparent_black())
        .bg(background)
        .shadow(vec![gpui::BoxShadow::new(
            px(shadow),
            px(shadow),
            gpui::hsla(0.0, 0.0, 0.0, 0.8),
        )])
        .text_size(px(size * 0.44))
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
///
/// Returns `None` when the project has no tags and the viewer cannot edit
/// them. Draft owners always see the card: hovering reveals a pencil and
/// clicking opens the tag picker, matching the authors card.
fn tags_card(
    project: &Project,
    catalog: &[Tag],
    editable: bool,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Option<Stateful<Div>> {
    let items: Vec<OverflowItem> = project
        .tags
        .iter()
        .map(|tag_id| tag_badge(tag_id, catalog))
        .collect();

    if items.is_empty() && !editable {
        return None;
    }

    let group: SharedString = "project-tags-card".into();
    let card_id = ElementId::Name("project-tags-card".into());
    let header = div()
        .flex()
        .items_center()
        .w_full()
        .child(section_label("Tags"));

    let mut card = card()
        .id(card_id.clone())
        .flex()
        .flex_col()
        .gap(px(8.0))
        .group(group.clone())
        .relative()
        .child(header)
        .when(items.is_empty(), |card| {
            card.child(
                div()
                    .text_size(px(BODY_SIZE))
                    .text_color(theme::TERTIARY)
                    .child("No tags yet."),
            )
        })
        .when(!items.is_empty(), |card| {
            let on_tag: Option<TagHandler> = (!project.is_draft()).then(|| {
                let handler: TagHandler =
                    Rc::new(|id: &str, window: &mut Window, cx: &mut gpui::App| {
                        let Some(Some(root)) = window.root::<RootView>() else {
                            return;
                        };
                        root.update(cx, |root, cx| {
                            root.filter_by_tag_and_close(id, cx);
                        });
                    });
                handler
            });
            card.child(tag_row(
                ElementId::from("project-tags"),
                &items,
                on_tag.as_ref(),
                window,
                cx,
            ))
        });

    if editable {
        card = card
            .cursor(CursorStyle::PointingHand)
            .on_click(|_, window, cx| {
                cx.stop_propagation();
                let Some(Some(root)) = window.root::<RootView>() else {
                    return;
                };
                root.update(cx, |root, cx| root.open_tag_picker(window, cx));
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(0.0)
                    .group_hover(group, |style| style.opacity(1.0))
                    .child(pencil().size(px(20.0)).text_color(theme::PRIMARY)),
            );

        card = Hover::new(card_id)
            .border(theme::RULE.opacity(0.3), theme::PRIMARY)
            .apply(card, window, cx);
    }

    Some(card)
}

/// A bordered card in the right column.
pub(crate) fn card() -> Div {
    div()
        .w_full()
        .p(px(CARD_PADDING))
        .border_1()
        .border_color(theme::RULE.opacity(0.3))
}

/// A small uppercase section heading.
pub(crate) fn section_label(text: &str) -> Div {
    div()
        .text_size(px(11.0))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::TERTIARY)
        .child(text.to_owned())
}
