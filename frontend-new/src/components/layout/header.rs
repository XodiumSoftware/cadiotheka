//! The page's opening band.

use gpui::{
    App, BoxShadow, Div, ElementId, FontWeight, InteractiveElement, ParentElement, Stateful,
    Styled, Window, div, hsla, px,
};

use crate::components::ui::effects::hover_color::hover_color;
use crate::components::ui::icon::sized_icon;
use crate::components::ui::icons::ascii_art::ascii_art;
use crate::components::ui::icons::cadiotheka::cadiotheka;
use crate::components::ui::navigation::{link_cursor, navigate};

use crate::theme;

/// Size of the ASCII wordmark, in pixels.
const MARK_SIZE: f32 = 10.0;

/// Size of the logo mark beside the wordmark, in pixels.
const LOGO_SIZE: f32 = 48.0;

/// Height of the navigation bar, in pixels.
const BAR_HEIGHT: f32 = 72.0;

/// Thickness of the lift button's border, in pixels.
const BUTTON_BORDER: f32 = 2.0;

/// Offset of the lift button's resting shadow, in pixels.
const LIFT_REST: f32 = 4.0;

/// Offset of the lift button's hovered shadow, in pixels.
const LIFT_HOVER: f32 = 6.0;

/// Size of the shortcuts printed inside a button, in pixels.
const KEYCAP_SIZE: f32 = 10.0;

/// Source repository the mark links to.
const SOURCE_HREF: &str = "https://github.com/XodiumSoftware/cadiotheka";

/// The page's opening band: the brand on the left, the source link on the right.
pub(crate) fn header(window: &mut Window, cx: &mut App) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(32.0))
        .h(px(BAR_HEIGHT))
        .child(brand())
        .child(source_link(window, cx))
}

/// ASCII wordmark with the logo mark in front of it.
fn brand() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(sized_icon(cadiotheka(LOGO_SIZE, theme::PRIMARY), LOGO_SIZE))
        .child(ascii_art(MARK_SIZE))
}

/// Icon link opening the project's source repository.
fn source_link(window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let button = navigate(lift_button("header-source"), SOURCE_HREF);

    let hover = hover_color("header-source", button, link_cursor(true), window, cx);

    hover.region.child(
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child("SOURCE")
            .child(keycap("GitHub")),
    )
}

/// A square-shouldered button that lifts off its shadow while hovered.
fn lift_button(id: impl Into<ElementId>) -> Stateful<Div> {
    let shadow = lift_shadow(LIFT_REST);

    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(6.0))
        .rounded_none()
        .border(px(BUTTON_BORDER))
        .border_color(theme::PRIMARY)
        .bg(theme::PRIMARY)
        .text_color(theme::BASE)
        .text_size(px(12.0))
        .font_weight(FontWeight::BOLD)
        .shadow(shadow)
        .hover(|style| {
            style
                .border_color(theme::RULE)
                .shadow(lift_shadow(LIFT_HOVER))
        })
}

/// The offset shadow the lift effect casts.
fn lift_shadow(offset: f32) -> Vec<BoxShadow> {
    vec![BoxShadow::new(
        px(offset),
        px(offset),
        hsla(0.0, 0.0, 0.0, 0.8),
    )]
}

/// A keycap printed beside a button label.
fn keycap(label: &'static str) -> Div {
    div()
        .px(px(4.0))
        .py(px(1.0))
        .rounded_sm()
        .border(px(1.0))
        .border_color(theme::SECONDARY)
        .text_size(px(KEYCAP_SIZE))
        .child(label)
}
