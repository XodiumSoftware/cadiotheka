//! Site-wide palette, adapted from the daisyUI "halloween" theme.
//!
//! Components reference these rather than hardcoded hex values, so a palette change
//! is a single edit here.

use gpui::Rgba;

/// Monospaced font family used across the app, matching the embedded Lilex
/// files.
pub(crate) const FONT_MONO: &str = "Lilex";

/// Page background and default surface.
pub(crate) const BASE: Rgba = Rgba {
    r: 0x1bu8 as f32 / 255.0,
    g: 0x18u8 as f32 / 255.0,
    b: 0x16u8 as f32 / 255.0,
    a: 1.0,
};

/// Formats a palette token as a CSS `#rrggbb` colour string.
pub(crate) fn css_hex(color: Rgba) -> String {
    format!("#{:06x}", u32::from(color) >> 8)
}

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

/// Failure text and other error states, from the daisyUI theme.
pub(crate) const ERROR: Rgba = Rgba {
    r: 0xffu8 as f32 / 255.0,
    g: 0x6eu8 as f32 / 255.0,
    b: 0x6eu8 as f32 / 255.0,
    a: 1.0,
};

/// Confirmation text and other success states, from the same theme.
pub(crate) const SUCCESS: Rgba = Rgba {
    r: 0x16u8 as f32 / 255.0,
    g: 0xa3u8 as f32 / 255.0,
    b: 0x4au8 as f32 / 255.0,
    a: 1.0,
};

/// Heart tint for favorites: lit when a project is favorited or its heart is
/// hovered.
pub(crate) const HEART: Rgba = Rgba {
    r: 0xdcu8 as f32 / 255.0,
    g: 0x26u8 as f32 / 255.0,
    b: 0x26u8 as f32 / 255.0,
    a: 1.0,
};
