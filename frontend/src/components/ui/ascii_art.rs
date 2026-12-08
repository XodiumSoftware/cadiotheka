//! ASCII wordmark for the opening band.

use gpui::{Div, ParentElement, Styled, div};

/// The Cadiotheka lettering as an ASCII block.
pub(crate) fn ascii_art() -> Div {
    div().font_family("Lilex").child(
        r"
 _____       _ _     _   _       _
|     |___ _| |_|___| |_| |_ ___| |_ ___
|   --| .'| . | | . |  _|   | -_| '_| .'|
|_____|__,|___|_|___|_| |_|_|___|_,_|__,|
",
    )
}
