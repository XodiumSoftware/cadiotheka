//! Tag picker for the project editor.
//!
//! Laid over the project modal: a search field, the tags already attached
//! (click to remove), the rest of the catalog (click to attach), and a
//! `Create "..."` row when the typed name has no catalog entry yet.

use gpui::{
    App, CursorStyle, Div, ElementId, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_base::input::{Input, InputState};
use shared::tags::{MAX_TAGS_PER_PROJECT, slug_from_label};

use crate::{
    components::ui::{
        icons::action::{minus, plus},
        kbd::Kbd,
        modal::{CloseHandler, Modal},
        overflow_row::tag_text_color,
    },
    data::project::Project,
    data::tag::Tag,
    hover::Hover,
    theme,
};

use super::project::section_label;

/// Height of the search field, in pixels.
const SEARCH_HEIGHT: f32 = 28.0;

/// Font size of the empty-state line.
const EMPTY_TEXT_SIZE: f32 = 13.0;

/// Font size of a row's action label.
const ROW_TEXT_SIZE: f32 = 12.0;

/// Font size of a badge chip.
const CHIP_TEXT_SIZE: f32 = 11.0;

/// Builds the tag picker, calling `on_close` on a backdrop click.
pub(crate) fn tag_picker(
    project: &Project,
    catalog: &[Tag],
    query: &str,
    search: &Entity<InputState>,
    on_close: CloseHandler,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let needle = query.trim().to_lowercase();
    let query_slug = slug_from_label(query.trim());
    let attached: Vec<&Tag> = project
        .tags
        .iter()
        .filter_map(|id| catalog.iter().find(|tag| &tag.id == id))
        .collect();
    let available: Vec<&Tag> = catalog
        .iter()
        .filter(|tag| !project.tags.iter().any(|id| id == &tag.id))
        .filter(|tag| matches_query(tag, &needle, query_slug.as_deref()))
        .collect();
    let at_capacity = project.tags.len() >= MAX_TAGS_PER_PROJECT;
    let create_slug = create_candidate(query, catalog);
    let empty = attached.is_empty() && available.is_empty() && create_slug.is_none();

    let list = div()
        .id("project-tags-picker-list")
        .flex()
        .flex_col()
        .gap(px(2.0))
        .max_h(px(320.0))
        .overflow_y_scroll()
        .children((!attached.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(section_label("Attached"))
                .children(
                    attached
                        .iter()
                        .map(|tag| attached_row(tag, &project.id, window, cx)),
                )
        }))
        .children((!available.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(section_label("Available"))
                .children(
                    available
                        .iter()
                        .map(|tag| available_row(tag, &project.id, window, cx)),
                )
        }))
        .children(
            create_slug
                .filter(|_| !at_capacity)
                .map(|_| create_row(query.trim(), &project.id, window, cx)),
        )
        .children(at_capacity.then(|| {
            div()
                .w_full()
                .flex()
                .justify_center()
                .py(px(12.0))
                .text_size(px(EMPTY_TEXT_SIZE))
                .text_color(theme::TERTIARY)
                .child(format!(
                    "This project already has the maximum of {MAX_TAGS_PER_PROJECT} tags."
                ))
        }))
        .children(empty.then(|| {
            let text = if query.trim().is_empty() {
                "No tags yet. Type a name to create one."
            } else {
                "No tags match your search."
            };
            div()
                .w_full()
                .flex()
                .justify_center()
                .py(px(16.0))
                .text_size(px(EMPTY_TEXT_SIZE))
                .text_color(theme::TERTIARY)
                .child(text)
        }));

    Modal::new("project-tags-picker")
        .max_width(480.0)
        .max_height(520.0)
        .on_close(on_close)
        .content(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .w_full()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .h(px(SEARCH_HEIGHT))
                                .child(Input::new(search)),
                        )
                        .child(Kbd::new("tag-picker-esc", "esc")),
                )
                .child(div().w_full().h(px(1.0)).bg(theme::RULE.opacity(0.3)))
                .child(list),
        )
}

/// Whether a tag's label or id matches `needle`.
///
/// `needle` is expected to be trimmed and lower-case. `slug` is the normalized
/// form of the typed name, so `3D-Printing` still finds the stored
/// `3d_printing` tag.
fn matches_query(tag: &Tag, needle: &str, slug: Option<&str>) -> bool {
    needle.is_empty()
        || tag.label.to_lowercase().contains(needle)
        || tag.id.contains(needle)
        || slug.is_some_and(|slug| tag.id == slug)
}

/// Returns the slug a typed name would create when the catalog lacks it.
fn create_candidate(query: &str, catalog: &[Tag]) -> Option<String> {
    let id = slug_from_label(query.trim())?;
    (!catalog.iter().any(|tag| tag.id == id)).then_some(id)
}

/// One tag already attached to the project; clicking removes it.
fn attached_row(tag: &Tag, project_id: &str, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let id = ElementId::Name(format!("tag-attached-{}", tag.id).into());
    let project_id = project_id.to_owned();
    let tag_id = tag.id.clone();

    let row = div()
        .id(id.clone())
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .p(px(6.0))
        .cursor(CursorStyle::PointingHand)
        .child(tag_chip(tag))
        .child(minus().size(px(14.0)).text_color(theme::TERTIARY))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<crate::app::App>() else {
                return;
            };
            let project_id = project_id.clone();
            let tag_id = tag_id.clone();
            root.update(cx, |root, cx| root.remove_tag(project_id, &tag_id, cx));
        });

    Hover::new(id)
        .background(gpui::transparent_black(), theme::RULE.opacity(0.18))
        .apply(row, window, cx)
}

/// One catalog tag not attached to the project; clicking adds it.
fn available_row(tag: &Tag, project_id: &str, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let id = ElementId::Name(format!("tag-available-{}", tag.id).into());
    let project_id = project_id.to_owned();
    let tag_id = tag.id.clone();

    let row = div()
        .id(id.clone())
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .p(px(6.0))
        .cursor(CursorStyle::PointingHand)
        .child(tag_chip(tag))
        .child(plus().size(px(14.0)).text_color(theme::TERTIARY))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<crate::app::App>() else {
                return;
            };
            let project_id = project_id.clone();
            let tag_id = tag_id.clone();
            root.update(cx, |root, cx| root.add_tag(project_id, tag_id, cx));
        });

    Hover::new(id)
        .background(gpui::transparent_black(), theme::RULE.opacity(0.18))
        .apply(row, window, cx)
}

/// The row that creates a tag from the typed name.
fn create_row(label: &str, project_id: &str, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let id = ElementId::Name("tag-create-row".into());
    let label = label.to_owned();
    let project_id = project_id.to_owned();
    let preview = slug_from_label(&label).unwrap_or_default();

    let row = div()
        .id(id.clone())
        .flex()
        .items_center()
        .gap(px(8.0))
        .p(px(6.0))
        .cursor(CursorStyle::PointingHand)
        .child(plus().size(px(14.0)).text_color(theme::PRIMARY))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w(px(0.0))
                .child(
                    div()
                        .text_size(px(ROW_TEXT_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::PRIMARY)
                        .truncate()
                        .child(format!("Create \"{label}\"")),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(theme::TERTIARY)
                        .truncate()
                        .child(format!("id: {preview}")),
                ),
        )
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<crate::app::App>() else {
                return;
            };
            let project_id = project_id.clone();
            let label = label.clone();
            root.update(cx, |_, cx| {
                crate::app::App::create_and_add_tag(project_id, label, cx);
            });
        });

    Hover::new(id)
        .background(gpui::transparent_black(), theme::RULE.opacity(0.18))
        .apply(row, window, cx)
}

/// A coloured label chip matching the project's badges.
fn tag_chip(tag: &Tag) -> Div {
    div()
        .px(px(6.0))
        .py(px(1.0))
        .border_1()
        .border_color(theme::RULE.opacity(0.3))
        .bg(gpui::rgb(tag.color))
        .text_size(px(CHIP_TEXT_SIZE))
        .font_weight(FontWeight::BOLD)
        .whitespace_nowrap()
        .text_color(tag_text_color(tag.color))
        .child(tag.label.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(id: &str, label: &str) -> Tag {
        Tag::new(id, label, 0x001d_4ed8)
    }

    #[test]
    fn the_search_matches_labels_and_ids() {
        let tag = tag("game_asset", "Game Asset");

        assert!(matches_query(&tag, "", None));
        assert!(matches_query(&tag, "game", None));
        assert!(matches_query(&tag, "asset", None));
        assert!(matches_query(&tag, "game_asset", None));
        assert!(!matches_query(&tag, "vehicle", None));
    }

    #[test]
    fn the_search_matches_a_normalized_name() {
        let tag = tag("3d_printing", "3D Printing");

        assert!(matches_query(&tag, "3d-printing", Some("3d_printing")));
        assert!(matches_query(&tag, "3d printing", None));
    }

    #[test]
    fn a_new_name_offers_a_create_row() {
        let catalog = [tag("vehicle", "Vehicle")];
        assert_eq!(
            create_candidate("3D Printing", &catalog),
            Some("3d_printing".to_owned())
        );
    }

    #[test]
    fn an_existing_name_does_not_offer_a_create_row() {
        let catalog = [tag("3d_printing", "3D Printing")];
        assert_eq!(create_candidate("3d printing", &catalog), None);
        assert_eq!(create_candidate("3D-Printing", &catalog), None);
    }

    #[test]
    fn punctuation_only_names_do_not_offer_a_create_row() {
        let catalog = [];
        assert_eq!(create_candidate("---", &catalog), None);
    }
}
