//! Versions card in the project modal.
//!
//! The listing and detail payloads omit a project's IFC versions, so the card
//! renders the slice the app fetches when the modal opens. Clicking a row
//! selects the version the Model tile renders; each row also downloads its
//! version through the public asset redirect.

use gpui::{
    AnyElement, CursorStyle, Div, ElementId, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_base::input::{Input, InputState};

use crate::app::App as RootView;
use crate::components::ui::icons::action::{download_arrow, plus, trash};
use crate::components::ui::icons::navigation::{chevron_down, chevron_up};
use crate::components::ui::tooltip::{Position, with_tooltip};
use crate::data::project::{ProjectVersion, version_label};
use crate::hover::{Hover, eased_hover_color};
use crate::theme;
use crate::utils::{format_file_size, format_number, format_time_full, parse_rfc3339};

use super::profile::text_action;
use super::project::{card, section_label};

/// Font size of the body copy.
const TEXT_SIZE: f32 = 13.0;

/// Font size of the version badge.
const BADGE_SIZE: f32 = 11.0;

/// The versions the card renders for the open project.
#[derive(Clone, Copy)]
pub(crate) struct VersionsState<'a> {
    /// The project the card belongs to.
    pub(crate) project_id: &'a str,
    /// Versions, newest first.
    pub(crate) items: &'a [ProjectVersion],
    /// Version the card highlights as selected and the viewer renders.
    pub(crate) selected: Option<&'a str>,
    /// Whether the list is being fetched.
    pub(crate) loading: bool,
    /// The last fetch failure, if any.
    pub(crate) error: Option<&'a str>,
    /// Whether the viewer may add versions, which reveals the add-file row.
    pub(crate) editable: bool,
    /// Whether the project is still a draft.
    pub(crate) draft: bool,
    /// The version-number field while a new upload is being named.
    pub(crate) version_edit: Option<&'a Entity<InputState>>,
    /// The filename field while a version is being renamed, keyed to its row.
    pub(crate) version_rename: Option<(&'a str, &'a Entity<InputState>)>,
    /// The version-number field while a version is being relabeled, keyed to
    /// its row.
    pub(crate) version_label_edit: Option<(&'a str, &'a Entity<InputState>)>,
    /// Version id awaiting a second click before deletion.
    pub(crate) delete_pending: Option<&'a str>,
}

impl VersionsState<'_> {
    /// Whether the project is known to have no versions yet.
    ///
    /// A running or failed fetch leaves the answer unknown, so callers treat
    /// the project as versioned and let the backend enforce the rule.
    pub(crate) fn known_empty(self) -> bool {
        self.items.is_empty() && !self.loading && self.error.is_none()
    }
}

/// Resolves the version the card marks as selected.
///
/// The remembered pick wins while it is still in the list; otherwise the
/// newest version is selected, so a deleted pick leaves no dangling row.
pub(crate) fn selected_version<'a>(
    picked: Option<&str>,
    items: &'a [ProjectVersion],
) -> Option<&'a str> {
    items
        .iter()
        .find(|version| picked == Some(version.id.as_str()))
        .or_else(|| items.first())
        .map(|version| version.id.as_str())
}

/// Builds the versions card.
///
/// A draft with no versions keeps its resting border in the error colour,
/// flagging the missing model before the project is published.
pub(crate) fn versions_card(
    state: VersionsState<'_>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Div {
    let count = state.items.len();
    let oldest_first = window.use_keyed_state(
        ElementId::Name("project-versions-order".into()),
        cx,
        |_, _| false,
    );
    let mut title = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .child(section_label("Versions"));
    if count > 1 {
        title = title.child(order_toggle(&oldest_first, window, cx));
    }
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .child(title)
        .children((count > 0).then(|| {
            div()
                .text_size(px(BADGE_SIZE))
                .text_color(theme::TERTIARY)
                .child(count.to_string())
        }));

    let add_row = state.editable.then(|| match state.version_edit {
        Some(input) => version_name_row(input, window, cx),
        None => add_file_row(state.project_id, window, cx),
    });
    let body: AnyElement = if state.loading && state.items.is_empty() {
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .children(add_row)
            .child(status_line("Loading versions...", theme::TERTIARY))
            .into_any_element()
    } else if let Some(error) = state.error.filter(|_| state.items.is_empty()) {
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .children(add_row)
            .child(error_line(error))
            .into_any_element()
    } else if state.items.is_empty() {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .children(add_row)
            .child(status_line("No versions uploaded yet.", theme::TERTIARY))
            .into_any_element()
    } else {
        let latest_id = state.items.first().map(|version| version.id.as_str());
        let versions: Box<dyn Iterator<Item = &ProjectVersion> + '_> = if *oldest_first.read(cx) {
            Box::new(state.items.iter().rev())
        } else {
            Box::new(state.items.iter())
        };
        div()
            .id("project-versions-list")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .gap(px(6.0))
            .overflow_y_scroll()
            .children(add_row)
            .children(versions.map(|version| {
                version_row(
                    state,
                    latest_id == Some(version.id.as_str()),
                    state.selected == Some(version.id.as_str()),
                    version,
                    window,
                    cx,
                )
            }))
            .into_any_element()
    };

    card()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(8.0))
        .border_color(if state.draft && state.known_empty() {
            theme::ERROR
        } else {
            theme::RULE.opacity(0.3)
        })
        .child(header)
        .child(body)
}

/// The sort-direction toggle beside the versions title.
///
/// The chevron points down while the list shows newest first and up while it
/// shows oldest first; clicking flips the stored order.
fn order_toggle(
    oldest_first: &Entity<bool>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let id = ElementId::Name("project-versions-order-toggle".into());
    let hovered = window.use_keyed_state(
        ElementId::NamedChild(id.clone().into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let is_hovered = *hovered.read(cx);

    let toggle = div()
        .id(id.clone())
        .flex()
        .items_center()
        .cursor(CursorStyle::PointingHand)
        .on_click({
            let oldest_first = oldest_first.clone();
            move |_, _, cx| {
                oldest_first.update(cx, |oldest_first, cx| {
                    *oldest_first = !*oldest_first;
                    cx.notify();
                });
            }
        })
        .on_hover({
            let hovered = hovered.clone();
            move |state, _, cx| {
                hovered.update(cx, |flag, cx| {
                    *flag = *state;
                    cx.notify();
                });
            }
        });

    let glyph = if *oldest_first.read(cx) {
        chevron_up()
    } else {
        chevron_down()
    };

    toggle.child(glyph.size(px(14.0)).on_hover_color(
        ElementId::NamedChild(id.into(), "tint".into()),
        is_hovered,
        theme::TERTIARY.into(),
        theme::PRIMARY.into(),
        window,
        cx,
    ))
}

/// The dashed add-file row shown above the versions list in edit mode.
///
/// Mirrors the authors card's add tile: a dashed outline that fills green with
/// a primary plus on hover. Clicking opens the inline version-number field, and
/// the file picker follows once that number is confirmed.
fn add_file_row(project_id: &str, window: &mut Window, cx: &mut gpui::App) -> Stateful<Div> {
    let group: SharedString = "project-version-add".into();
    let id = ElementId::Name("project-version-add".into());
    let project_id = project_id.to_owned();

    let row = div()
        .id(id.clone())
        .group(group.clone())
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .gap(px(8.0))
        .w_full()
        .py(px(8.0))
        .border_1()
        .border_dashed()
        .border_color(theme::RULE.opacity(0.3))
        .cursor(CursorStyle::PointingHand)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            let project_id = project_id.clone();
            root.update(cx, move |root, cx| {
                root.start_version_input(&project_id, window, cx);
            });
        })
        .child(plus().size(px(18.0)).text_color(theme::TERTIARY))
        .child(
            div()
                .text_size(px(BADGE_SIZE))
                .text_color(theme::TERTIARY)
                .child("Add file"),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .bg(theme::SUCCESS)
                .opacity(0.0)
                .group_hover(group, |style| style.opacity(1.0))
                .child(plus().size(px(18.0)).text_color(theme::PRIMARY))
                .child(
                    div()
                        .text_size(px(BADGE_SIZE))
                        .text_color(theme::PRIMARY)
                        .child("Add file"),
                ),
        );

    Hover::new(id)
        .border(theme::RULE.opacity(0.3), theme::PRIMARY)
        .apply(row, window, cx)
}

/// The inline version-number field shown before the file picker opens.
///
/// Mirrors the passkey name row: a focused input between Cancel and the action
/// that continues the flow.
fn version_name_row(
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    div()
        .id("project-version-name")
        .flex()
        .w_full()
        .items_center()
        .gap(px(8.0))
        .px(px(8.0))
        .py(px(6.0))
        .border_1()
        .border_color(theme::PRIMARY)
        .text_size(px(BADGE_SIZE))
        .child(div().flex_1().min_w(px(0.0)).child(Input::new(input)))
        .child(text_action(
            "project-version-cancel",
            "Cancel",
            theme::TERTIARY,
            theme::ERROR,
            RootView::cancel_version_upload,
            window,
            cx,
        ))
        .child(text_action(
            "project-version-upload",
            "Choose file",
            theme::PRIMARY,
            theme::SUCCESS,
            RootView::confirm_version_upload,
            window,
            cx,
        ))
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

/// One version: its label, filename, metadata, and actions.
///
/// Clicking the row selects it for the Model tile; the selected row keeps a
/// primary border. Draft owners also get a delete action beside the download
/// button.
fn version_row(
    state: VersionsState<'_>,
    latest: bool,
    selected: bool,
    version: &ProjectVersion,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let editable = state.editable;
    let confirming = state.delete_pending == Some(version.id.as_str());
    let id = ElementId::Name(format!("project-version-{}", version.id).into());
    let version_id = version.id.clone();
    let label = version_label(version);
    let badge = div()
        .id(ElementId::Name(
            format!("project-version-badge-{}", version.id).into(),
        ))
        .flex_shrink_0()
        .border_1()
        .border_color(if latest {
            theme::SUCCESS
        } else {
            theme::RULE.opacity(0.3)
        })
        .px(px(6.0))
        .py(px(2.0))
        .text_size(px(BADGE_SIZE))
        .text_color(theme::SECONDARY)
        .child(label);
    let badge = if latest {
        with_tooltip(badge, "Latest", Position::Bottom, None, cx)
    } else {
        badge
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

    let border = if selected {
        (theme::PRIMARY, theme::PRIMARY)
    } else {
        (theme::RULE.opacity(0.3), theme::RULE.opacity(0.5))
    };
    let row = div()
        .id(id.clone())
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(6.0))
        .py(px(6.0))
        .border_1()
        .cursor(CursorStyle::PointingHand)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            let version_id = (!latest).then(|| version_id.clone());
            root.update(cx, move |root, cx| root.select_version(version_id, cx));
        })
        .child(badge)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .child(title)
                .child(with_tooltip(
                    div()
                        .id(ElementId::Name(
                            format!("project-version-meta-{}", version.id).into(),
                        ))
                        .min_w(px(0.0))
                        .truncate()
                        .text_size(px(BADGE_SIZE))
                        .text_color(theme::TERTIARY)
                        .child(meta.clone()),
                    meta,
                    Position::Bottom,
                    None,
                    cx,
                )),
        )
        .child(download_button(version, window, cx))
        .children(editable.then(|| delete_button(version, confirming, window, cx)));

    Hover::new(id)
        .border(border.0, border.1)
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

/// The delete action on a version row, shown to project editors.
///
/// The first click arms the action and shows a red Confirm label; a second
/// click deletes the version.
fn delete_button(
    version: &ProjectVersion,
    confirming: bool,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let project_id = version.project_id.clone();
    let version_id = version.id.clone();
    let id = ElementId::Name(format!("project-version-delete-{}", version.id).into());
    let hovered = window.use_keyed_state(
        ElementId::NamedChild(id.clone().into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let is_hovered = *hovered.read(cx);
    let color = if confirming {
        theme::ERROR.into()
    } else {
        eased_hover_color(
            ElementId::NamedChild(id.clone().into(), "color".into()),
            is_hovered,
            theme::TERTIARY.into(),
            theme::ERROR.into(),
            window,
            cx,
        )
    };

    let mut button = div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(4.0))
        .p(px(4.0))
        .cursor(CursorStyle::PointingHand)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            let project_id = project_id.clone();
            let version_id = version_id.clone();
            root.update(cx, move |root, cx| {
                root.request_version_delete(project_id, version_id, cx);
            });
        })
        .child(trash().size(px(14.0)).text_color(color));

    if confirming {
        button = button.child(
            div()
                .text_size(px(BADGE_SIZE))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::ERROR)
                .child("Confirm"),
        );
    }

    let tooltip = if confirming {
        "Click again to delete"
    } else {
        "Delete version"
    };

    with_tooltip(button, tooltip, Position::Bottom, Some(hovered), cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(id: &str) -> ProjectVersion {
        ProjectVersion {
            id: id.to_owned(),
            project_id: "p1".to_owned(),
            filename: "a.ifc".to_owned(),
            ifc_key: String::new(),
            created_at: String::new(),
            file_size: 0,
            version: String::new(),
            downloads: 0,
        }
    }

    fn state<'a>(
        items: &'a [ProjectVersion],
        loading: bool,
        error: Option<&'a str>,
    ) -> VersionsState<'a> {
        VersionsState {
            project_id: "p1",
            items,
            selected: None,
            loading,
            error,
            editable: false,
            draft: false,
            version_edit: None,
            version_rename: None,
            version_label_edit: None,
            delete_pending: None,
        }
    }

    #[test]
    fn known_empty_requires_a_successful_fetch() {
        let items = [version("v1")];

        assert!(state(&[], false, None).known_empty());
        assert!(!state(&[], true, None).known_empty());
        assert!(!state(&[], false, Some("boom")).known_empty());
        assert!(!state(&items, false, None).known_empty());
    }

    #[test]
    fn selection_falls_back_to_the_newest_version() {
        let items = [version("v2"), version("v1")];

        assert_eq!(selected_version(None, &items), Some("v2"));
        assert_eq!(selected_version(Some("v1"), &items), Some("v1"));
        assert_eq!(selected_version(Some("deleted"), &items), Some("v2"));
        assert_eq!(selected_version(None, &[]), None);
    }
}
