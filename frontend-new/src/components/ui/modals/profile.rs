//! Profile modal: another account's details.
//!
//! Initial scaffolding on the shared [`Modal`](super::super::modal::Modal)
//! shell. The account fields land with 3.8; this is opened from an author name
//! on a card.

use gpui::{
    Div, Entity, FontWeight, IntoElement, ObjectFit, ParentElement, RetainAllImageCache, Styled,
    StyledImage, div, img, px,
};

use crate::{
    components::ui::{
        icons::misc::{clock, mail},
        kbd::Kbd,
        modal::{CloseHandler, Modal},
    },
    data::account::Role,
    format::{format_time_full, parse_rfc3339},
    store::Accounts,
    theme,
};

/// Width the profile box grows to, in pixels.
const WIDTH: f32 = 480.0;

/// Size of the avatar beside the details, in pixels.
const AVATAR_SIZE: f32 = 96.0;

/// Font size of the display name.
const NAME_SIZE: f32 = 20.0;

/// Font size of the lines under the name.
const DETAIL_SIZE: f32 = 12.0;

/// Size of the glyphs beside the email and the join date.
const DETAIL_ICON: f32 = 14.0;

/// Gap between the avatar and the details column.
const COLUMN_GAP: f32 = 16.0;

/// Builds the profile modal, calling `on_close` when the backdrop is clicked.
///
/// `self_account` is the signed-in account, used instead of the cache whenever
/// the profile shows its owner: the public payloads omit the email, so only the
/// session copy carries it.
pub(crate) fn profile(
    accounts: &Accounts,
    owner: Option<&str>,
    self_account: Option<&crate::data::account::Account>,
    image_cache: &Entity<RetainAllImageCache>,
    on_close: CloseHandler,
) -> impl IntoElement {
    let public = owner.and_then(|id| accounts.get(id));
    let mine = self_account.filter(|account| owner == Some(account.id.as_str()));

    let avatar_url = mine
        .and_then(|account| account.avatar_url.clone())
        .or_else(|| public.and_then(|account| account.avatar_url.clone()));
    let name = mine
        .map(|account| account.display_name.clone())
        .or_else(|| public.map(|account| account.display_name.clone()))
        .unwrap_or_default();
    let role = mine
        .map(|account| account.role)
        .or_else(|| public.map(|account| account.role));
    let email = mine.map_or_else(String::new, |account| account.email.clone());
    let created_at = mine
        .map(|account| account.created_at.to_string())
        .or_else(|| public.map(|account| account.created_at.clone()));
    let joined =
        created_at.map_or_else(String::new, |stamp| format_time_full(parse_rfc3339(&stamp)));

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
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(COLUMN_GAP))
                                .child(avatar)
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(
                                                    div()
                                                        .text_size(px(NAME_SIZE))
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_color(theme::PRIMARY)
                                                        .child(name),
                                                )
                                                .children(role.map(role_badge)),
                                        )
                                        .children((!email.is_empty()).then(|| {
                                            detail_line(
                                                mail()
                                                    .size(px(DETAIL_ICON))
                                                    .text_color(theme::SECONDARY),
                                                email,
                                            )
                                        }))
                                        .child(detail_line(
                                            clock()
                                                .size(px(DETAIL_ICON))
                                                .text_color(theme::SECONDARY),
                                            joined,
                                        )),
                                ),
                        )
                        .child(Kbd::new("profile-esc", "esc")),
                )
                .child(div().w_full().h(px(1.0)).bg(theme::RULE.opacity(0.3))),
        )
}

/// One line of secondary detail, led by an icon.
fn detail_line(icon: impl IntoElement, text: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .text_size(px(DETAIL_SIZE))
        .text_color(theme::SECONDARY)
        .child(icon)
        .child(text)
}

/// The role pill drawn beside the display name.
fn role_badge(role: Role) -> Div {
    let label = match role {
        Role::Creator => "creator",
        Role::Admin => "admin",
    };
    div()
        .px(px(6.0))
        .py(px(1.0))
        .border_1()
        .border_color(theme::RULE.opacity(0.3))
        .text_size(px(10.0))
        .text_color(theme::TERTIARY)
        .child(label)
}
