//! Profile modal: another account's details.
//!
//! Initial scaffolding on the shared [`Modal`](super::super::modal::Modal)
//! shell. The account fields land with 3.8; this is opened from an author name
//! on a card.

use gpui::{IntoElement, ParentElement, Styled, div, px};

use crate::{
    components::ui::modal::{CloseHandler, Modal},
    theme,
};

/// Width the profile box grows to, in pixels.
const WIDTH: f32 = 480.0;

/// Builds the profile modal, calling `on_close` when the backdrop is clicked.
pub(crate) fn profile(on_close: CloseHandler) -> impl IntoElement {
    Modal::new("profile-modal")
        .max_width(WIDTH)
        .on_close(on_close)
        .content(
            div()
                .text_size(px(16.0))
                .text_color(theme::PRIMARY)
                .child("Profile"),
        )
}
