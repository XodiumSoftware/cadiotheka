//! Sign-in modal: choose an identity provider or a passkey.
//!
//! Lays out the heading, the provider buttons, and the privacy note on the
//! shared [`Modal`](super::super::modal::Modal) shell. GitHub and Google start
//! the OAuth handoff; passkey stays inert until its WebAuthn flow lands (4.5),
//! and the `Alt+1`–`Alt+3` shortcuts are drawn but not yet bound.

use gpui::{
    Div, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::{
    components::ui::{
        icon::Icon,
        icons::misc::{github_mark, google_mark, passkey},
        kbd::Kbd,
        modal::{CloseHandler, Modal},
    },
    data::auth_api::{Provider, start_oauth},
    theme,
};

/// Width the sign-in box grows to, in pixels.
const WIDTH: f32 = 440.0;

/// Font size of the heading row.
const HEADING_SIZE: f32 = 16.0;

/// Font size of body copy.
const BODY_SIZE: f32 = 13.0;

/// Vertical gap between the modal's rows.
const ROW_GAP: f32 = 16.0;

/// Padding inside a provider button.
const PROVIDER_PADDING: f32 = 12.0;

/// Gap between a provider's icon and its name.
const PROVIDER_GAP: f32 = 12.0;

/// Size of a provider's icon.
const PROVIDER_ICON: f32 = 18.0;

/// Builds the sign-in modal, calling `on_close` when the backdrop is clicked.
pub(crate) fn login(on_close: CloseHandler) -> impl IntoElement {
    Modal::new("login-modal")
        .max_width(WIDTH)
        .on_close(on_close)
        .content(
            div()
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .child(heading())
                .child(
                    div()
                        .text_size(px(BODY_SIZE))
                        .text_color(theme::SECONDARY)
                        .child("Sign in with your GitHub, Google, or passkey to create and manage projects."),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(provider(
                            "login-github",
                            github_mark(),
                            "GitHub",
                            "Alt + 1",
                            Some(Provider::GitHub),
                        ))
                        .child(provider(
                            "login-google",
                            google_mark(),
                            "Google",
                            "Alt + 2",
                            Some(Provider::Google),
                        ))
                        .child(provider("login-passkey", passkey(), "Passkey", "Alt + 3", None)),
                )
                .child(
                    div()
                        .text_size(px(BODY_SIZE))
                        .text_color(theme::TERTIARY)
                        .child("We only request public profile and email information."),
                ),
        )
}

/// The title row: the heading on the left, an `esc` hint on the right.
fn heading() -> Div {
    div()
        .flex()
        .w_full()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(HEADING_SIZE))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::PRIMARY)
                .child("Log in to Cadiotheka"),
        )
        .child(Kbd::new("login-esc", "esc"))
}

/// One provider button: icon and name on the left, its shortcut on the right.
///
/// `provider` starts the matching OAuth flow on click; `None` leaves the button
/// inert, which is where passkey sits until its WebAuthn flow lands (4.5).
fn provider(
    id: &'static str,
    icon: Icon,
    name: &'static str,
    shortcut: &'static str,
    provider: Option<Provider>,
) -> gpui::Stateful<Div> {
    let mut row = div()
        .id(id)
        .flex()
        .w_full()
        .items_center()
        .gap(px(PROVIDER_GAP))
        .p(px(PROVIDER_PADDING))
        .border_1()
        .border_color(theme::SECONDARY)
        .hover(|style| style.border_color(theme::PRIMARY))
        .text_size(px(BODY_SIZE))
        .text_color(theme::SECONDARY);

    if let Some(provider) = provider {
        row = row
            .cursor(gpui::CursorStyle::PointingHand)
            .on_click(move |_, _, cx| {
                cx.spawn(async move |_| {
                    if let Err(error) = start_oauth(provider).await {
                        web_sys::console::error_1(
                            &format!("failed to start {provider:?} sign-in: {error}").into(),
                        );
                    }
                })
                .detach();
            });
    }

    row.child(icon.size(px(PROVIDER_ICON)).text_color(theme::SECONDARY))
        .child(div().font_weight(FontWeight::BOLD).child(name))
        .child(div().flex_1())
        .child(Kbd::new(
            ElementId::NamedChild(ElementId::from(id).into(), "kbd".into()),
            shortcut,
        ))
}
