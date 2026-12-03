//! Fixed sizing for icons laid out beside text.

use gpui::{Styled, px};

/// Sizes `icon` to a square of `width`, without touching its colour or opacity.
///
/// Pins both axes: `Svg` paints at its laid-out size, and a zero in either axis
/// makes the renderer drop the icon.
pub(crate) fn sized_icon<S: Styled>(icon: S, width: f32) -> S {
    icon.w(px(width)).h(px(width)).flex_shrink_0()
}
