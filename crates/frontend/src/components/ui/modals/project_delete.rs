//! Typed-name confirmation before deleting a project.
//!
//! Mirrors GitHub's repository deletion dialog: the destructive action stays
//! disabled until the project's name is typed exactly.

use gpui::{App, Entity, FontWeight, IntoElement, ParentElement, Styled, Window, div, px};
use gpui_base::input::{Input, InputState};

use crate::{
    app::App as RootView,
    components::ui::modal::{CloseHandler, Modal},
    theme,
};

use super::profile::text_action;

/// Font size of the warning copy.
const BODY_SIZE: f32 = 13.0;

/// Builds the delete-project confirmation dialog.
pub(crate) fn project_delete(
    confirm_name: &str,
    input: &Entity<InputState>,
    matched: bool,
    on_close: CloseHandler,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let mut actions = div()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(12.0))
        .w_full()
        .child(text_action(
            "project-delete-cancel",
            "Cancel",
            theme::TERTIARY,
            theme::PRIMARY,
            RootView::cancel_project_delete,
            window,
            cx,
        ));

    if matched {
        actions = actions.child(text_action(
            "project-delete-confirm",
            "Delete",
            theme::ERROR,
            theme::HEART,
            RootView::confirm_project_delete,
            window,
            cx,
        ));
    } else {
        actions = actions.child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::TERTIARY)
                .child("Delete"),
        );
    }

    Modal::new("project-delete-modal")
        .max_width(440.0)
        .on_close(on_close)
        .content(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .w_full()
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::ERROR)
                        .child("Delete this project?"),
                )
                .child(
                    div()
                        .text_size(px(BODY_SIZE))
                        .text_color(theme::SECONDARY)
                        .child("This permanently deletes the project and all its versions."),
                )
                .child(
                    div()
                        .text_size(px(BODY_SIZE))
                        .text_color(theme::SECONDARY)
                        .child(format!("Type \"{confirm_name}\" to confirm.")),
                )
                .child(div().w_full().h(px(28.0)).child(Input::new(input)))
                .child(actions),
        )
}
