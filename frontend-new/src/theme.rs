//! Site-wide palette, adapted from the daisyUI "halloween" theme.
//!
//! Components reference these rather than hardcoded hex values, so a palette change
//! is a single edit here.

use gpui::{Hsla, Rgba};

/// Page background and default surface.
pub(crate) const BASE: Rgba = Rgba {
    r: 0x1bu8 as f32 / 255.0,
    g: 0x18u8 as f32 / 255.0,
    b: 0x16u8 as f32 / 255.0,
    a: 1.0,
};

/// Hairline rule between bands and inside the page frame.
pub(crate) const RULE: Rgba = Rgba {
    r: 0x62u8 as f32 / 255.0,
    g: 0x60u8 as f32 / 255.0,
    b: 0x5fu8 as f32 / 255.0,
    a: 1.0,
};

/// Highlight colour for calls to action.
pub(crate) const PRIMARY: Rgba = Rgba {
    r: 0xffu8 as f32 / 255.0,
    g: 0x8fu8 as f32 / 255.0,
    b: 0x00u8 as f32 / 255.0,
    a: 1.0,
};

/// Default body text.
pub(crate) const SECONDARY: Rgba = Rgba {
    r: 0xcdu8 as f32 / 255.0,
    g: 0xcdu8 as f32 / 255.0,
    b: 0xcdu8 as f32 / 255.0,
    a: 1.0,
};

/// Supporting text, dimmed from [`SECONDARY`].
pub(crate) const TERTIARY: Rgba = Rgba {
    r: 0x8au8 as f32 / 255.0,
    g: 0x89u8 as f32 / 255.0,
    b: 0x88u8 as f32 / 255.0,
    a: 1.0,
};

/// Pure black, for glyphs drawn solid over a light surface.
pub(crate) const BLACK: Rgba = Rgba {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// Pure white, for outlines drawn over the dark page.
pub(crate) const WHITE: Rgba = Rgba {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

/// Luminance above which a surface is considered light.
const LIGHT_LUMINANCE: f32 = 0.6;

/// Picks [`BASE`] or [`BLACK`], whichever reads better over `surface`.
///
/// Tag colours come from a fixed palette that ranges from deep indigo to pale
/// yellow, so the text colour has to follow the background rather than the
/// theme. `Hsla::l` is already a perceptual lightness, which is enough here.
pub(crate) fn contrasting(surface: Hsla) -> Hsla {
    if surface.l > LIGHT_LUMINANCE {
        BLACK.into()
    } else {
        BASE.into()
    }
}
