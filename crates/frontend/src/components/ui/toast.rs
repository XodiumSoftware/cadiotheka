//! Transient toast banner shown near the top of the viewport.
//!
//! Purely presentational: the caller reads the toast state and passes the text
//! and visibility in, so this module holds no store or app state. The message is
//! kept while the banner fades out, which is why the text and visibility are
//! separate inputs.

use std::time::Duration;

use gpui::{App, Div, FontWeight, IntoElement, ParentElement, Styled, Window, div, px};
use gpui_base::motion::{Easing, Transition, transition};

use crate::{motion, theme};

/// Vertical inset of the banner from the top edge, in pixels.
const TOAST_TOP: f32 = 16.0;

/// How long the banner takes to fade in or out.
const TOAST_FADE_DURATION: Duration = Duration::from_millis(200);

/// Horizontal padding inside the banner, in pixels.
const PADDING_X: f32 = 16.0;

/// Vertical padding inside the banner, in pixels.
const PADDING_Y: f32 = 8.0;

/// Font size of the banner text.
const FONT_SIZE: f32 = 13.0;

/// Paints the toast banner near the top, fading with `visible`.
///
/// Returns nothing when `message` is empty or the banner has finished fading
/// out, so a hidden toast leaves no element behind. The banner is
/// pointer-transparent, so it never traps clicks meant for the page.
pub(crate) fn toast_overlay(
    message: String,
    visible: bool,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let opacity = transition(
        "toast-opacity",
        if visible { 1.0 } else { 0.0 },
        Transition::new(motion::duration(TOAST_FADE_DURATION)).easing(if visible {
            Easing::EaseOut
        } else {
            Easing::EaseIn
        }),
        window,
        cx,
    );

    if message.is_empty() || opacity <= 0.0 {
        return div();
    }

    div()
        .absolute()
        .top(px(TOAST_TOP))
        .left_0()
        .w_full()
        .flex()
        .justify_center()
        .child(banner(message, opacity))
}

/// The filled banner itself.
fn banner(message: String, opacity: f32) -> Div {
    div()
        .px(px(PADDING_X))
        .py(px(PADDING_Y))
        .bg(theme::PRIMARY)
        .text_color(theme::BLACK)
        .text_size(px(FONT_SIZE))
        .font_weight(FontWeight::BOLD)
        .border_1()
        .border_color(theme::PRIMARY)
        .opacity(opacity)
        .child(message)
}
