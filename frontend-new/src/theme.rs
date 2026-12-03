//! Site-wide palette, adapted from the daisyUI "halloween" theme.
//!
//! Components reference these rather than hardcoded hex values, so a palette change
//! is a single edit here.

use gpui::Rgba;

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

/// Hatch lines painted behind a hero half.
pub(crate) const HATCH: Rgba = Rgba {
    r: 0x48u8 as f32 / 255.0,
    g: 0x45u8 as f32 / 255.0,
    b: 0x44u8 as f32 / 255.0,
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

/// Fill a surface takes while it is hovered.
pub(crate) const HOVER_FILL: Rgba = Rgba {
    r: 0xcdu8 as f32 / 255.0,
    g: 0xcdu8 as f32 / 255.0,
    b: 0xcdu8 as f32 / 255.0,
    a: 0.05,
};
