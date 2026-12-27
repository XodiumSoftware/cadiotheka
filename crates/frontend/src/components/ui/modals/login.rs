//! Sign-in modal: choose an identity provider or a passkey.
//!
//! Lays out the heading, the provider buttons, and the privacy note on the
//! shared [`Modal`](super::super::modal::Modal) shell. Each button starts its
//! sign-in on click and on its `Alt+1`–`Alt+3` shortcut: GitHub and Google send
//! the browser through the OAuth handoff, and Passkey runs the WebAuthn
//! assertion.

use gpui::{
    App, Div, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::{
    components::{
        shortcuts,
        ui::{
            icon::Icon,
            icons::{
                brand::{github_mark, google_mark},
                detail::passkey,
                status::loader,
            },
            kbd::{Kbd, KeyCombo},
            modal::{CloseHandler, Modal},
        },
    },
    data::auth_api::Provider,
    hover::Hover,
    motion, theme,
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

/// Size of the spinner shown while a sign-in is in flight.
const SPINNER_SIZE: f32 = 20.0;

/// How long one full turn of the sign-in spinner takes.
const SPINNER_PERIOD: std::time::Duration = std::time::Duration::from_millis(900);

/// Builds the sign-in modal, calling `on_close` when the backdrop is clicked.
///
/// `pending` names the action already in flight: its button shows a spinner
/// instead of its content and keeps the primary border while it runs.
pub(crate) fn login(
    pending: Option<LoginAction>,
    on_close: CloseHandler,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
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
                            pending,
                            window,
                            cx,
                        ))
                        .child(provider(
                            "login-google",
                            google_mark(),
                            "Google",
                            &["alt", "2"],
                            LoginAction::OAuth(Provider::Google),
                            pending,
                            window,
                            cx,
                        ))
                        .child(provider(
                            "login-passkey",
                            passkey(),
                            "Passkey",
                            &["alt", "3"],
                            LoginAction::Passkey,
                            pending,
                            window,
                            cx,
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
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoginAction {
    /// Start the OAuth handoff for the provider.
    OAuth(Provider),
    /// Start a usernameless passkey sign-in.
    Passkey,
}

/// One provider button: icon and name on the left, its shortcut on the right.
///
/// The button starts its action on click and on its shortcut. While its action
/// is in flight it shows a centred spinner and a primary border instead.
#[allow(clippy::too_many_arguments)]
fn provider(
    id: &'static str,
    icon: Icon,
    name: &'static str,
    tokens: &[&str],
    action: LoginAction,
    pending: Option<LoginAction>,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Stateful<Div> {
    let combo = KeyCombo::from_tokens(tokens);
    let busy = pending == Some(action);
    let mut row = div()
        .id(id)
        .flex()
        .w_full()
        .items_center()
        .gap(px(PROVIDER_GAP))
        .p(px(PROVIDER_PADDING))
        .border_1()
        .border_color(if busy {
            theme::PRIMARY
        } else {
            theme::SECONDARY
        })
        .text_size(px(BODY_SIZE))
        .text_color(theme::SECONDARY);

    if !busy {
        row = row
            .cursor(gpui::CursorStyle::PointingHand)
            .on_click(move |_, window, cx| run_action(action, window, cx));
        row = Hover::new(id)
            .border(theme::SECONDARY, theme::PRIMARY)
            .apply(row, window, cx);
    }

    shortcuts::report(
        combo.clone(),
        std::rc::Rc::new(move |window, cx| run_action(action, window, cx)),
    );

    if busy {
        if motion::reduced_motion() {
            return row.justify_center().child("Signing in…");
        }
        return row.justify_center().child(
            loader(SPINNER_PERIOD)
                .size(px(SPINNER_SIZE))
                .text_color(theme::PRIMARY),
        );
    }

    row.child(icon.size(px(PROVIDER_ICON)).text_color(theme::SECONDARY))
        .child(div().font_weight(FontWeight::BOLD).child(name))
        .child(div().flex_1())
        .child(Kbd::combo(
            ElementId::NamedChild(ElementId::from(id).into(), "kbd".into()),
            &combo,
        ))
}

/// Routes the action through the root view, which owns the in-flight state.
fn run_action(action: LoginAction, window: &mut Window, cx: &mut App) {
    let Some(Some(root)) = window.root::<crate::app::App>() else {
        return;
    };
    root.update(cx, |root, cx| root.start_login(action, cx));
}
