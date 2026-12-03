//! Root view.

use gpui::{Context, Div, IntoElement, ParentElement, Render, Styled, Window, div, px, rgb, text};

/// Root view hosting the page.
pub(crate) struct App;

impl App {
    /// Creates the root view.
    pub(crate) fn new() -> Self {
        Self
    }
}

impl Render for App {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .size_full()
            .bg(rgb(0x30_3030))
            .text_color(rgb(0xe8_e8e8))
            .text_xl()
            .child(text!("Cadiotheka — GPUI scaffold"))
            .child(div().h(px(8.0)))
            .child(text!("Waiting for parity with the Leptos frontend").text_base())
    }
}
