//! The page's opening band.

use gpui::{App, Div, ParentElement, Styled, Window, div, px};

use crate::components::ui::ascii_art::ascii_art;
use crate::components::ui::button::Button;
use crate::components::ui::icons::cadiotheka::cadiotheka;
use crate::components::ui::icons::misc::search;
use crate::components::ui::kbd::Key;
use crate::components::ui::tooltip::Position;

use crate::theme;

/// The page's opening band: the brand on the left, the source link on the right.
pub(crate) fn header(_window: &mut Window, _cx: &mut App) -> Div {
    div()
        .flex()
        .w_full()
        .items_center()
        .justify_between()
        .gap(px(32.0))
        .h(px(72.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    cadiotheka()
                        .size(px(48.0))
                        .text_color(theme::PRIMARY)
                        .flex_shrink_0(),
                )
                .child(
                    ascii_art()
                        .text_size(px(10.0))
                        .line_height(px(11.5))
                        .text_color(theme::PRIMARY),
                ),
        )
        .child(
            Button::new("header-search")
                .icon(search().size(px(16.0)).text_color(theme::BASE))
                .tooltip("Search", Position::Bottom)
                .on_action(&[Key::ALT, Key::char('s')], |_, cx| cx.open_url(""))
                .on_click(|_, _, cx| cx.open_url("")),
        )
}
