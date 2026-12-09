//! People picker for crediting project collaborators.
//!
//! Laid over the project modal: a search field, a hairline rule, and every
//! public account not yet credited on the project. Clicking a row credits that
//! account and leaves the picker open for more picks.

use gpui::prelude::FluentBuilder;
use gpui::{
    App, CursorStyle, Div, ElementId, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, RetainAllImageCache, Stateful, StatefulInteractiveElement, Styled, Window, div,
    px,
};
use gpui_base::input::{Input, InputState};

use crate::{
    components::ui::{
        kbd::Kbd,
        modal::{CloseHandler, Modal},
    },
    data::account_api::PublicAccount,
    data::project::Project,
    hover::Hover,
    theme,
};

use super::project::author_avatar;

/// Size of an avatar in the picker's rows, in pixels.
const CANDIDATE_AVATAR_SIZE: f32 = 28.0;

/// Height of the search field, in pixels.
const SEARCH_HEIGHT: f32 = 28.0;

/// Font size of the empty-state line.
const EMPTY_TEXT_SIZE: f32 = 13.0;

/// Builds the author picker modal, calling `on_close` on a backdrop click.
#[allow(clippy::too_many_arguments)]
pub(crate) fn author_picker(
    project: &Project,
    query: &str,
    candidates: &[PublicAccount],
    search: &Entity<InputState>,
    image_cache: &Entity<RetainAllImageCache>,
    on_close: CloseHandler,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let needle = query.trim().to_lowercase();
    let rows: Vec<&PublicAccount> = candidates
        .iter()
        .filter(|account| account.id != project.author_id)
        .filter(|account| !project.collaborator_ids.contains(&account.id))
        .filter(|account| matches_query(account, &needle))
        .collect();

    let empty = rows.is_empty();
    let empty_text = if query.trim().is_empty() {
        "No other people are available."
    } else {
        "No people match your search."
    };
    let project_id = project.id.clone();
    let list = div()
        .id("project-authors-list")
        .flex()
        .flex_col()
        .gap(px(2.0))
        .max_h(px(320.0))
        .overflow_y_scroll()
        .when(empty, |list| {
            list.child(
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .py(px(16.0))
                    .text_size(px(EMPTY_TEXT_SIZE))
                    .text_color(theme::TERTIARY)
                    .child(empty_text),
            )
        })
        .children(
            rows.into_iter()
                .map(|account| candidate_row(account, &project_id, image_cache, window, cx)),
        );

    Modal::new("project-authors-picker")
        .max_width(420.0)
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
                        .child(Kbd::new("author-picker-esc", "esc")),
                )
                .child(div().w_full().h(px(1.0)).bg(theme::RULE.opacity(0.3)))
                .child(list),
        )
}

/// Whether an account's display name or username contains `needle`.
///
/// `needle` is expected to be trimmed and lower-case.
fn matches_query(account: &PublicAccount, needle: &str) -> bool {
    needle.is_empty()
        || account.display_name.to_lowercase().contains(needle)
        || account.username.to_lowercase().contains(needle)
}

/// One account row in the picker: avatar, display name, and username.
fn candidate_row(
    account: &PublicAccount,
    project_id: &str,
    image_cache: &Entity<RetainAllImageCache>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id = ElementId::Name(format!("author-candidate-{}", account.id).into());
    let project_id = project_id.to_owned();
    let account_id = account.id.clone();

    let row = div()
        .id(id.clone())
        .flex()
        .items_center()
        .gap(px(10.0))
        .p(px(6.0))
        .cursor(CursorStyle::PointingHand)
        .child(author_avatar(
            &account.display_name,
            account.avatar_url.as_deref(),
            false,
            CANDIDATE_AVATAR_SIZE,
            image_cache,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w(px(0.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::SECONDARY)
                        .truncate()
                        .child(account.display_name.clone()),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(theme::TERTIARY)
                        .truncate()
                        .child(format!("@{}", account.username)),
                ),
        )
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<crate::app::App>() else {
                return;
            };
            let project_id = project_id.clone();
            let account_id = account_id.clone();
            root.update(cx, |root, cx| {
                root.add_collaborator(project_id, account_id, cx);
            });
        });

    Hover::new(id)
        .background(gpui::transparent_black(), theme::RULE.opacity(0.18))
        .apply(row, window, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(display_name: &str, username: &str) -> PublicAccount {
        PublicAccount {
            id: username.to_owned(),
            username: username.to_owned(),
            display_name: display_name.to_owned(),
            bio: String::new(),
            avatar_url: None,
            role: crate::data::account::Role::Creator,
            created_at: String::new(),
        }
    }

    #[test]
    fn the_people_search_matches_names_and_usernames() {
        let account = person("Zen Flow", "zenflow");

        assert!(matches_query(&account, ""));
        assert!(matches_query(&account, "zen"));
        assert!(matches_query(&account, "flow"));
        assert!(!matches_query(&account, "maker"));
    }
}
