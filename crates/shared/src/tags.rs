//! User-created content tags.
//!
//! Tags live in the D1 `tags` table. Project rows store tag ids as JSON arrays,
//! so a project can reference a tag the catalog no longer knows; callers
//! resolve ids to labels and colours at render time. The helpers here keep the
//! frontend and backend normalizing names identically.

use serde::{Deserialize, Serialize};

/// Maximum length of a tag's display label, in characters.
pub const MAX_TAG_NAME_LENGTH: usize = 50;

/// Maximum length of a tag's wire id, in characters.
pub const MAX_TAG_LENGTH: usize = 50;

/// Maximum number of tags a project may carry.
pub const MAX_TAGS_PER_PROJECT: usize = 20;

/// Badge background colours new tags draw from.
///
/// Every entry is a Tailwind 700-level swatch, which keeps white label text
/// legible. This is the palette the retired hardcoded tags used.
pub const PALETTE: [u32; 21] = [
    0x001d_4ed8,
    0x000e_7490,
    0x007e_22ce,
    0x00c2_410c,
    0x00b9_1c1c,
    0x0092_400e,
    0x0015_803d,
    0x0037_4151,
    0x00ca_8a04,
    0x0047_5569,
    0x00d9_7706,
    0x00ea_580c,
    0x00be_123c,
    0x0033_4155,
    0x0003_69a1,
    0x00e1_1d48,
    0x0004_7857,
    0x00be_185d,
    0x00a2_1caf,
    0x000f_766e,
    0x004d_7c0f,
];

/// A tag as served by the tag endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    /// Stable wire id stored on project rows.
    pub id: String,
    /// User-facing label shown inside the badge.
    pub label: String,
    /// Badge background as `0xRRGGBB`.
    pub color: u32,
}

impl Tag {
    /// Creates a tag from its stored fields.
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>, color: u32) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            color,
        }
    }
}

/// Normalizes `label` into a canonical tag wire id.
///
/// Letters are lowercased, runs of separators (spaces, punctuation, hyphens,
/// and underscores) collapse to one `_`, and the result is trimmed to start and
/// end with a letter or digit. Returns `None` when the label has no letters or
/// digits or when the resulting id would exceed [`MAX_TAG_LENGTH`].
#[must_use]
pub fn slug_from_label(label: &str) -> Option<String> {
    let mut slug = String::with_capacity(label.len().min(MAX_TAG_LENGTH));
    let mut separator_pending = false;

    for ch in label.chars() {
        let ch = ch.to_ascii_lowercase();
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            if separator_pending && !slug.is_empty() {
                slug.push('_');
            }
            separator_pending = false;
            slug.push(ch);
            if slug.len() > MAX_TAG_LENGTH {
                return None;
            }
        } else if !slug.is_empty() {
            separator_pending = true;
        }
    }

    (!slug.is_empty()).then_some(slug)
}

/// Whether `id` is a canonical tag wire id.
#[must_use]
pub fn is_valid_tag_id(id: &str) -> bool {
    if id.is_empty() || id.len() > MAX_TAG_LENGTH {
        return false;
    }

    let bytes = id.as_bytes();
    let (Some(first), Some(last)) = (bytes.first(), bytes.last()) else {
        return false;
    };
    if !is_id_alphanumeric(*first) || !is_id_alphanumeric(*last) {
        return false;
    }

    let mut previous_separator = false;
    for byte in bytes {
        match byte {
            b'a'..=b'z' | b'0'..=b'9' => previous_separator = false,
            b'_' if !previous_separator => previous_separator = true,
            _ => return false,
        }
    }

    true
}

/// Returns `true` for a lowercase ASCII letter or digit.
const fn is_id_alphanumeric(byte: u8) -> bool {
    matches!(byte, b'a'..=b'z' | b'0'..=b'9')
}

/// Returns the palette colour deterministically assigned to `id`.
#[must_use]
pub fn palette_color(id: &str) -> u32 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }

    let slots = u64::try_from(PALETTE.len()).unwrap_or(1);
    let index = usize::try_from(hash % slots).unwrap_or(0);
    PALETTE[index]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_lowercases_and_separates_words() {
        assert_eq!(
            slug_from_label("3D Printing"),
            Some("3d_printing".to_owned())
        );
        assert_eq!(
            slug_from_label("  Game   Asset  "),
            Some("game_asset".to_owned())
        );
    }

    #[test]
    fn hyphens_and_underscores_collapse_with_spaces() {
        assert_eq!(slug_from_label("3d-model"), Some("3d_model".to_owned()));
        assert_eq!(slug_from_label("3d_model"), Some("3d_model".to_owned()));
        assert_eq!(slug_from_label("3d --- model"), Some("3d_model".to_owned()));
    }

    #[test]
    fn labels_without_letters_or_digits_have_no_slug() {
        assert_eq!(slug_from_label(""), None);
        assert_eq!(slug_from_label("   "), None);
        assert_eq!(slug_from_label("---"), None);
        assert_eq!(slug_from_label("!!!"), None);
    }

    #[test]
    fn non_ascii_labels_keep_their_ascii_letters() {
        assert_eq!(slug_from_label("Bücher"), Some("b_cher".to_owned()));
    }

    #[test]
    fn slugs_over_the_length_limit_are_rejected() {
        let long = "a".repeat(MAX_TAG_LENGTH + 1);
        assert_eq!(slug_from_label(&long), None);
        let at_limit = "a".repeat(MAX_TAG_LENGTH);
        assert_eq!(slug_from_label(&at_limit), Some(at_limit));
    }

    #[test]
    fn canonical_ids_validate() {
        assert!(is_valid_tag_id("3d_model"));
        assert!(is_valid_tag_id("vehicle"));
        assert!(is_valid_tag_id("a1"));
        assert!(!is_valid_tag_id(""));
        assert!(!is_valid_tag_id("_leading"));
        assert!(!is_valid_tag_id("trailing_"));
        assert!(!is_valid_tag_id("double__separator"));
        assert!(!is_valid_tag_id("Uppercase"));
        assert!(!is_valid_tag_id("with space"));
        assert!(!is_valid_tag_id("with-hyphen"));
    }

    #[test]
    fn every_generated_slug_is_a_valid_id() {
        for label in ["3D Model", "Game Asset", "DIY", "Parametric", "Bücher"] {
            let slug = slug_from_label(label);
            assert!(slug.is_some(), "{label}");
            if let Some(slug) = slug {
                assert!(is_valid_tag_id(&slug), "{slug}");
            }
        }
    }

    #[test]
    fn palette_assignments_are_stable() {
        assert_eq!(palette_color("parametric"), palette_color("parametric"));
        for id in ["parametric", "vehicle", "game_asset", "a"] {
            assert!(PALETTE.contains(&palette_color(id)));
        }
    }

    #[test]
    fn tag_roundtrips_through_json() -> Result<(), serde_json::Error> {
        let tag = Tag::new("3d_model", "3D Model", 0x001d_4ed8);
        let decoded: Tag = serde_json::from_str(&serde_json::to_string(&tag)?)?;
        assert_eq!(decoded, tag);
        Ok(())
    }
}
