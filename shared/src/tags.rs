//! Hardcoded content tags for Cadiotheka.
//!
//! Project rows store tag wire ids as JSON arrays, so both crates resolve a
//! stored id through [`Tag::from_id`] and render it with [`Tag::label`] and
//! [`Tag::color_rgb`].

use strum::{EnumIter, IntoEnumIterator};

/// Content tag variants with stable wire ids, labels, and colours.
///
/// Tags are also `PartialOrd` / `Ord` so a stored set can be normalized back
/// into display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, EnumIter)]
pub enum Tag {
    /// Three-dimensional models and assets.
    ThreeDModel,
    /// Two-dimensional drawings and diagrams.
    TwoDDrawing,
    /// Parametric or algorithmically defined designs.
    Parametric,
    /// Designs intended for fabrication or manufacturing.
    Fabrication,
    /// Robotics parts, assemblies, and accessories.
    Robotics,
    /// Furniture designs.
    Furniture,
    /// Vehicles and vehicle parts.
    Vehicle,
    /// Architectural models and elements.
    Architecture,
    /// Electronics enclosures and components.
    Electronics,
    /// Tools, jigs, and workshop helpers.
    Tooling,
    /// Lighting fixtures and designs.
    Lighting,
    /// Do-it-yourself projects and hacks.
    Diy,
    /// Interior design objects and layouts.
    Interior,
    /// General engineering models.
    Engineering,
    /// Aerospace parts and assemblies.
    Aerospace,
    /// Decorative objects.
    Decor,
    /// Medical devices and helpers.
    Medical,
    /// Assets for games and real-time rendering.
    GameAsset,
    /// Artistic or sculptical models.
    Art,
    /// Educational models and demonstrations.
    Educational,
    /// Work-in-progress designs.
    Wip,
}

impl Tag {
    /// Stable wire id stored on project rows.
    #[must_use]
    pub fn id(&self) -> &'static str {
        match self {
            Tag::ThreeDModel => "3d_model",
            Tag::TwoDDrawing => "2d_drawing",
            Tag::Parametric => "parametric",
            Tag::Fabrication => "fabrication",
            Tag::Robotics => "robotics",
            Tag::Furniture => "furniture",
            Tag::Vehicle => "vehicle",
            Tag::Architecture => "architecture",
            Tag::Electronics => "electronics",
            Tag::Tooling => "tooling",
            Tag::Lighting => "lighting",
            Tag::Diy => "diy",
            Tag::Interior => "interior",
            Tag::Engineering => "engineering",
            Tag::Aerospace => "aerospace",
            Tag::Decor => "decor",
            Tag::Medical => "medical",
            Tag::GameAsset => "game_asset",
            Tag::Art => "art",
            Tag::Educational => "educational",
            Tag::Wip => "wip",
        }
    }

    /// User-facing label.
    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Tag::ThreeDModel => "3D Model",
            Tag::TwoDDrawing => "2D Drawing",
            Tag::Parametric => "Parametric",
            Tag::Fabrication => "Fabrication",
            Tag::Robotics => "Robotics",
            Tag::Furniture => "Furniture",
            Tag::Vehicle => "Vehicle",
            Tag::Architecture => "Architecture",
            Tag::Electronics => "Electronics",
            Tag::Tooling => "Tooling",
            Tag::Lighting => "Lighting",
            Tag::Diy => "DIY",
            Tag::Interior => "Interior",
            Tag::Engineering => "Engineering",
            Tag::Aerospace => "Aerospace",
            Tag::Decor => "Decor",
            Tag::Medical => "Medical",
            Tag::GameAsset => "Game Asset",
            Tag::Art => "Art",
            Tag::Educational => "Educational",
            Tag::Wip => "WIP",
        }
    }

    /// Badge background as `0xRRGGBB`.
    ///
    /// Each colour is a Tailwind 700-level swatch, which stays legible under
    /// white label text.
    #[must_use]
    pub const fn color_rgb(&self) -> u32 {
        match self {
            Tag::ThreeDModel => 0x001d_4ed8,
            Tag::TwoDDrawing => 0x000e_7490,
            Tag::Parametric => 0x007e_22ce,
            Tag::Fabrication => 0x00c2_410c,
            Tag::Robotics => 0x00b9_1c1c,
            Tag::Furniture => 0x0092_400e,
            Tag::Vehicle => 0x0015_803d,
            Tag::Architecture => 0x0037_4151,
            Tag::Electronics => 0x00ca_8a04,
            Tag::Tooling => 0x0047_5569,
            Tag::Lighting => 0x00d9_7706,
            Tag::Diy => 0x00ea_580c,
            Tag::Interior => 0x00be_123c,
            Tag::Engineering => 0x0033_4155,
            Tag::Aerospace => 0x0003_69a1,
            Tag::Decor => 0x00e1_1d48,
            Tag::Medical => 0x0004_7857,
            Tag::GameAsset => 0x00be_185d,
            Tag::Art => 0x00a2_1caf,
            Tag::Educational => 0x000f_766e,
            Tag::Wip => 0x004d_7c0f,
        }
    }

    /// All defined tags in display order.
    #[must_use]
    pub fn all() -> Vec<Tag> {
        Tag::iter().collect()
    }

    /// Resolves a tag from its wire id, or `None` if the id is unknown.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Tag> {
        Tag::iter().find(|tag| tag.id() == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_fields_match_expected_values() {
        let tag = Tag::ThreeDModel;
        assert_eq!(tag.id(), "3d_model");
        assert_eq!(tag.label(), "3D Model");
        assert_eq!(tag.color_rgb(), 0x001d_4ed8);
    }

    #[test]
    fn tag_from_id_resolves_known_tags() {
        assert_eq!(Tag::from_id("vehicle"), Some(Tag::Vehicle));
        assert_eq!(Tag::from_id("unknown"), None);
    }

    #[test]
    fn tag_all_includes_every_variant() {
        let all = Tag::all();
        assert_eq!(all.len(), Tag::iter().count());
        assert!(all.contains(&Tag::Diy));
    }

    #[test]
    fn every_tag_has_a_distinct_colour() {
        let mut colours: Vec<u32> = Tag::all().iter().map(Tag::color_rgb).collect();
        colours.sort_unstable();
        let count = colours.len();
        colours.dedup();
        assert_eq!(colours.len(), count);
    }
}
