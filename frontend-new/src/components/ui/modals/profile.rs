//! Profile modal: another account's details.
//!
//! Initial scaffolding on the shared [`Modal`](super::super::modal::Modal)
//! shell. The account fields land with 3.8; this is opened from an author name
//! on a card.

use gpui::{
    Entity, IntoElement, ObjectFit, ParentElement, RetainAllImageCache, Styled, StyledImage, div,
    img, px,
};

use crate::{
    components::ui::{
        kbd::Kbd,
        modal::{CloseHandler, Modal},
    },
    store::Accounts,
    theme,
};

/// Width the profile box grows to, in pixels.
const WIDTH: f32 = 480.0;

/// Size of the avatar above the rule, in pixels.
const AVATAR_SIZE: f32 = 64.0;

/// Builds the profile modal, calling `on_close` when the backdrop is clicked.
///
/// `owner` is the account id the profile shows; its avatar image comes from the
/// `accounts` cache, which the host populates when it opens the profile.
pub(crate) fn profile(
    accounts: &Accounts,
    owner: Option<&str>,
    image_cache: &Entity<RetainAllImageCache>,
    on_close: CloseHandler,
) -> impl IntoElement {
    let avatar_url = owner
        .and_then(|id| accounts.get(id))
        .and_then(|account| account.avatar_url.clone());

    let avatar = match avatar_url {
        Some(url) => img(url)
            .image_cache(image_cache)
            .size(px(AVATAR_SIZE))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => div()
            .size(px(AVATAR_SIZE))
            .bg(theme::RULE.opacity(0.15))
            .into_any_element(),
    };

    Modal::new("profile-modal")
        .max_width(WIDTH)
        .on_close(on_close)
        .content(
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .child(avatar)
                        .child(Kbd::new("profile-esc", "esc")),
                )
                .child(div().w_full().h(px(1.0)).bg(theme::RULE.opacity(0.3))),
        )
}
