//! Square-shouldered buttons that lift off their shadow.

use gpui::{
    BoxShadow, Div, ElementId, FontWeight, InteractiveElement, ParentElement, Stateful, Styled,
    div, hsla, px,
};

use crate::theme;

/// Thickness of a button's border, in pixels.
const BORDER: f32 = 2.0;

/// Offset of a button's resting shadow, in pixels.
const LIFT_REST: f32 = 4.0;

/// Offset of a button's hovered shadow, in pixels.
const LIFT_HOVER: f32 = 6.0;

/// Size of the shortcuts printed inside a button, in pixels.
const KEYCAP_SIZE: f32 = 10.0;

/// A square-shouldered button that lifts off its shadow while hovered.
pub(crate) fn lift_button(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(6.0))
        .rounded_none()
        .border(px(BORDER))
        .border_color(theme::PRIMARY)
        .bg(theme::PRIMARY)
        .text_color(theme::BASE)
        .text_size(px(12.0))
        .font_weight(FontWeight::BOLD)
        .shadow(lift_shadow(LIFT_REST))
        .hover(|style| {
            style
                .border_color(theme::RULE)
                .shadow(lift_shadow(LIFT_HOVER))
        })
}

/// A keycap printed beside a button label.
pub(crate) fn keycap(label: &'static str) -> Div {
    div()
        .px(px(4.0))
        .py(px(1.0))
        .rounded_sm()
        .border(px(1.0))
        .border_color(theme::SECONDARY)
        .text_size(px(KEYCAP_SIZE))
        .child(label)
}

/// The offset shadow the lift effect casts.
fn lift_shadow(offset: f32) -> Vec<BoxShadow> {
    vec![BoxShadow::new(
        px(offset),
        px(offset),
        hsla(0.0, 0.0, 0.0, 0.8),
    )]
}
