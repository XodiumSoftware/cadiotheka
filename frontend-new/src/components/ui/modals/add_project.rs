//! Create-project modal: the form for publishing a new project.
//!
//! Initial scaffolding on the shared [`Modal`](super::super::modal::Modal)
//! shell. The form fields land with 3.9; this is opened from the header and by
//! `Alt+N`.

use gpui::{IntoElement, ParentElement, Styled, div, px};

use crate::{
    components::ui::modal::{CloseHandler, Modal},
    theme,
};

/// Width the create-project box grows to, in pixels.
const WIDTH: f32 = 560.0;

/// Builds the create-project modal, calling `on_close` on a backdrop click.
pub(crate) fn add_project(on_close: CloseHandler) -> impl IntoElement {
    Modal::new("add-project-modal")
        .max_width(WIDTH)
        .on_close(on_close)
        .content(
            div()
                .text_size(px(16.0))
                .text_color(theme::PRIMARY)
                .child("New project"),
        )
}
