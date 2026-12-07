//! Project detail modal: a project's full description, tags, and stats.
//!
//! Initial scaffolding on the shared [`Modal`](super::super::modal::Modal)
//! shell. The description and stats land with 3.9; this is opened from a
//! project card.

use gpui::{IntoElement, ParentElement, Styled, div, px};

use crate::{
    components::ui::modal::{CloseHandler, Modal},
    theme,
};

/// Width the project box grows to, in pixels.
const WIDTH: f32 = 640.0;

/// Builds the project detail modal, calling `on_close` on a backdrop click.
pub(crate) fn project(on_close: CloseHandler) -> impl IntoElement {
    Modal::new("project-modal")
        .max_width(WIDTH)
        .on_close(on_close)
        .content(
            div()
                .text_size(px(16.0))
                .text_color(theme::PRIMARY)
                .child("Project"),
        )
}
