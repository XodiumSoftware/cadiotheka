//! Sign-in modal: choose an identity provider or a passkey.
//!
//! Initial scaffolding on the shared [`Modal`](super::super::modal::Modal)
//! shell. The provider list and passkey flow land with 3.8; this is where the
//! `mail` and `passkey` icons are first used.

use gpui::{IntoElement, ParentElement, Styled, div, px};

use crate::{
    components::ui::modal::{CloseHandler, Modal},
    theme,
};

/// Width the sign-in box grows to, in pixels.
const WIDTH: f32 = 400.0;

/// Builds the sign-in modal, calling `on_close` when the backdrop is clicked.
pub(crate) fn login(on_close: CloseHandler) -> impl IntoElement {
    Modal::new("login-modal")
        .max_width(WIDTH)
        .on_close(on_close)
        .content(
            div()
                .text_size(px(16.0))
                .text_color(theme::PRIMARY)
                .child("Sign in"),
        )
}
