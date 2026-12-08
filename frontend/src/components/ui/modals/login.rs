//! Sign-in modal: choose an identity provider or a passkey.
//!
//! Lays out the heading, the provider buttons, and the privacy note on the
//! shared [`Modal`](super::super::modal::Modal) shell. Each button starts its
//! sign-in on click and on its `Alt+1`–`Alt+3` shortcut: GitHub and Google send
//! the browser through the OAuth handoff, and Passkey runs the WebAuthn
//! assertion.

use gpui::{
    Div, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::{
    components::{
        shortcuts,
        ui::{
            icon::Icon,
            icons::{
                brand::{github_mark, google_mark},
                detail::passkey,
            },
            kbd::{Kbd, KeyCombo},
            modal::{CloseHandler, Modal},
        },
    },
    data::auth_api::{Provider, login_with_passkey, start_oauth},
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
                            &["alt", "1"],
                            LoginAction::OAuth(Provider::GitHub),
                        ))
                        .child(provider(
                            "login-google",
                            google_mark(),
                            "Google",
                            &["alt", "2"],
                            LoginAction::OAuth(Provider::Google),
                        ))
                        .child(provider(
                            "login-passkey",
                            passkey(),
                            "Passkey",
                            &["alt", "3"],
                            LoginAction::Passkey,
                        )),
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

/// What a provider button does when clicked or its shortcut fires.
#[derive(Clone, Copy)]
enum LoginAction {
    /// Start the OAuth handoff for the provider.
    OAuth(Provider),
    /// Start a usernameless passkey sign-in.
    Passkey,
}

/// One provider button: icon and name on the left, its shortcut on the right.
///
/// The button starts its action on click and on its shortcut.
fn provider(
    id: &'static str,
    icon: Icon,
    name: &'static str,
    tokens: &[&str],
    action: LoginAction,
) -> gpui::Stateful<Div> {
    let combo = KeyCombo::from_tokens(tokens);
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
        .text_color(theme::SECONDARY)
        .cursor(gpui::CursorStyle::PointingHand)
        .on_click(move |_, window, cx| run_action(action, window, cx));

    row = row.child(icon.size(px(PROVIDER_ICON)).text_color(theme::SECONDARY));
    shortcuts::report(
        combo.clone(),
        std::rc::Rc::new(move |window, cx| run_action(action, window, cx)),
    );

    row.child(div().font_weight(FontWeight::BOLD).child(name))
        .child(div().flex_1())
        .child(Kbd::combo(
            ElementId::NamedChild(ElementId::from(id).into(), "kbd".into()),
            &combo,
        ))
}

/// Spawns the sign-in for `action`, surfacing a failure as a toast.
fn run_action(action: LoginAction, window: &mut gpui::Window, cx: &mut gpui::App) {
    let Some(Some(root)) = window.root::<crate::app::App>() else {
        return;
    };
    cx.spawn(async move |cx| {
        let outcome = match action {
            LoginAction::OAuth(provider) => start_oauth(provider).await,
            LoginAction::Passkey => login_with_passkey().await,
        };
        if let Err(error) = outcome {
            web_sys::console::error_1(&format!("failed to sign in: {error}").into());
            root.update(cx, |root, cx| {
                root.show_toast(format!("Sign-in failed: {error}"), cx);
            });
        }
    })
    .detach();
}
