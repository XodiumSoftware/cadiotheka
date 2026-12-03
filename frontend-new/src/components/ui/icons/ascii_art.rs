//! ASCII wordmark for the opening band.

use gpui::{Div, ParentElement, Styled, div, px};

use crate::theme;

/// ASCII glyph block spelling "Cadiotheka".
pub(crate) const CADIOTHEKA_ASCII_ART: &str = " _____       _ _     _   _       _
|     |___ _| |_|___| |_| |_ ___| |_ ___
|   --| .'| . | | . |  _|   | -_| '_| .'|
|_____|__,|___|_|___|_| |_|_|___|_,_|__,|";

/// The Cadiotheka lettering as an ASCII block.
pub(crate) fn ascii_art(size: f32) -> Div {
    div()
        .font_family("Lilex")
        .text_size(px(size))
        .line_height(px(size * 1.15))
        .text_color(theme::PRIMARY)
        .child(CADIOTHEKA_ASCII_ART)
}
