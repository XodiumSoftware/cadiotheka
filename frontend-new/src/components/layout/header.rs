//! The page's opening band.

use gpui::{App, Div, ParentElement, Stateful, Styled, Window, div, px};

use crate::components::ui::button::Button;
use crate::components::ui::icons::ascii_art::ascii_art;
use crate::components::ui::icons::cadiotheka::cadiotheka;

use crate::theme;

/// Size of the ASCII wordmark, in pixels.
const MARK_SIZE: f32 = 10.0;

/// Size of the logo mark beside the wordmark, in pixels.
const LOGO_SIZE: f32 = 48.0;

/// Height of the navigation bar, in pixels.
const BAR_HEIGHT: f32 = 72.0;

/// Source repository the mark links to.
const SOURCE_HREF: &str = "https://github.com/XodiumSoftware/cadiotheka";

/// The page's opening band: the brand on the left, the source link on the right.
pub(crate) fn header(_window: &mut Window, _cx: &mut App) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(32.0))
        .h(px(BAR_HEIGHT))
        .child(brand())
        .child(source_link())
}

/// ASCII wordmark with the logo mark in front of it.
fn brand() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(
            cadiotheka(LOGO_SIZE, theme::PRIMARY)
                .w(px(LOGO_SIZE))
                .h(px(LOGO_SIZE))
                .flex_shrink_0(),
        )
        .child(ascii_art(MARK_SIZE))
}

/// Icon link opening the project's source repository.
fn source_link() -> Stateful<Div> {
    Button::new("header-source")
        .label("SOURCE")
        .on_click(|_, _, cx| cx.open_url(SOURCE_HREF))
        .build()
}
