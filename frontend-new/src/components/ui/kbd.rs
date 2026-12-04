//! Keycap badges that name a keyboard shortcut beside an action.
//!
//! A keycap is a small monospaced box with a translucent fill, a hairline
//! border, and a hard shadow underneath, so it reads as a physical key. The
//! builder mirrors [`Button`](super::button::Button): start with [`Kbd::new`],
//! chain the setters, and let it drop into a layout as an element.

use gpui::{
    BoxShadow, Div, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    Styled, div, hsla, px,
};

use crate::theme;

/// A shortcut written as an ordered list of [`Key`]s.
///
/// The list is the single source of truth: it renders as the keycap label
/// (`Alt + 2`) and matches a real key event. A [`Key`] is either a modifier or
/// the key itself, in the order they were written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyCombo {
    /// The keys held in the order they were written.
    keys: Vec<Key>,
}

/// One element of a [`KeyCombo`]: either a modifier or the key itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Key {
    /// A modifier held for the shortcut.
    Modifier(Modifier),
    /// A non-modifier key, such as `S`, `2`, or `Enter`.
    Key(String),
}

impl Key {
    /// Ctrl.
    pub(crate) const CTRL: Self = Self::Modifier(Modifier::Ctrl);
    /// Alt or Option.
    pub(crate) const ALT: Self = Self::Modifier(Modifier::Alt);
    /// Shift.
    pub(crate) const SHIFT: Self = Self::Modifier(Modifier::Shift);
    /// Meta, Command, or the Windows key.
    pub(crate) const META: Self = Self::Modifier(Modifier::Meta);

    /// A printable key, capitalised for display: `Key::char('s')` shows `S`.
    pub(crate) fn char(key: char) -> Self {
        Self::Key(key.to_ascii_uppercase().to_string())
    }

    /// A named key kept verbatim, such as `Enter`, `Esc`, or `Tab`.
    pub(crate) fn named(key: impl Into<String>) -> Self {
        Self::Key(key.into())
    }
}

/// A modifier key, in the order it prints and matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Modifier {
    /// Control.
    Ctrl,
    /// Alt or Option.
    Alt,
    /// Shift.
    Shift,
    /// Meta, Command, or the Windows key.
    Meta,
}

impl Modifier {
    /// The label printed in a keycap.
    const fn label(self) -> &'static str {
        match self {
            Self::Ctrl => "Ctrl",
            Self::Alt => "Alt",
            Self::Shift => "Shift",
            Self::Meta => "Meta",
        }
    }
}

impl KeyCombo {
    /// Builds a combo from an ordered list of keys.
    pub(crate) fn new(keys: &[Key]) -> Self {
        Self {
            keys: keys.to_vec(),
        }
    }

    /// Builds a combo from string tokens, such as `&["alt", "s"]`.
    ///
    /// Each token is normalised by [`classify`], so a modifier in any case
    /// becomes a [`Modifier`] and a single character prints upper-case.
    pub(crate) fn from_tokens(tokens: &[&str]) -> Self {
        Self {
            keys: tokens.iter().map(|token| classify(token)).collect(),
        }
    }

    /// The non-modifier key, when the combo names one.
    pub(crate) fn key(&self) -> Option<&str> {
        self.keys.iter().find_map(|key| match key {
            Key::Key(key) => Some(key.as_str()),
            Key::Modifier(_) => None,
        })
    }

    /// Whether `keystroke` presses exactly the modifiers and key of this combo.
    ///
    /// Modifiers must match one-for-one: a combo naming `Alt` will not fire on
    /// `Ctrl + Alt`. The key text is compared case-insensitively, so `S`
    /// matches GPUI's lowercase `s`.
    pub(crate) fn matches(&self, keystroke: &gpui::Keystroke) -> bool {
        let mut modifiers = gpui::Modifiers::default();
        let mut key = None;
        for part in &self.keys {
            match part {
                Key::Modifier(Modifier::Ctrl) => modifiers.control = true,
                Key::Modifier(Modifier::Alt) => modifiers.alt = true,
                Key::Modifier(Modifier::Shift) => modifiers.shift = true,
                Key::Modifier(Modifier::Meta) => modifiers.platform = true,
                Key::Key(text) => key = Some(text),
            }
        }

        modifiers == keystroke.modifiers
            && key.is_some_and(|key| key.eq_ignore_ascii_case(&keystroke.key))
    }
}

/// Maps a token to its modifier, or keeps it as a key.
///
/// Used to parse shortcuts written as strings, such as a URL query value, into
/// a [`KeyCombo`].
fn classify(token: &str) -> Key {
    match token.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Key::CTRL,
        "alt" | "option" => Key::ALT,
        "shift" => Key::SHIFT,
        "meta" | "cmd" | "command" | "super" | "win" => Key::META,
        _ if token.chars().count() == 1 => Key::char(token.chars().next().unwrap_or_default()),
        _ => Key::named(token),
    }
}

impl std::fmt::Display for KeyCombo {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut first = true;
        for key in &self.keys {
            if !first {
                formatter.write_str(" + ")?;
            }
            match key {
                Key::Modifier(modifier) => formatter.write_str(modifier.label())?,
                Key::Key(key) => formatter.write_str(key)?,
            }
            first = false;
        }
        Ok(())
    }
}

/// Height of a keycap, in pixels.
const HEIGHT: f32 = 20.0;

/// Smallest width of a keycap, so single glyphs such as `esc` stay square.
const MIN_WIDTH: f32 = 20.0;

/// Horizontal padding inside a keycap.
const PADDING_X: f32 = 6.0;

/// Font size of the shortcut label.
const FONT_SIZE: f32 = 11.0;

/// Corner radius of a keycap.
const RADIUS: f32 = 3.0;

/// Thickness of the hard shadow that makes the cap look raised.
const SHADOW_DEPTH: f32 = 2.0;

/// A single keycap badge naming a shortcut.
///
/// The label is the visible text, such as `Alt + S` or `esc`. Colours default to
/// the site palette and can be overridden when a cap sits on an inverted
/// surface, such as a filled button where the base background is the text.
pub(crate) struct Kbd {
    /// Element id the badge is keyed to.
    id: ElementId,
    /// Text printed inside the cap.
    label: String,
    /// Fill behind the label.
    background: Hsla,
    /// Cap border.
    border: Hsla,
    /// Label colour, or `None` to inherit the surrounding text colour.
    text: Option<Hsla>,
    /// Shadow drawn under the cap.
    shadow: Hsla,
}

impl Kbd {
    /// Starts a keycap showing `label`.
    pub(crate) fn new(id: impl Into<ElementId>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            background: hsla(0.0, 0.0, 0.0, 0.1),
            border: theme::RULE.opacity(0.3).into(),
            text: None,
            shadow: hsla(0.0, 0.0, 0.0, 0.3),
        }
    }

    /// Starts a keycap showing `combo`, rendered through its [`Display`].
    pub(crate) fn combo(id: impl Into<ElementId>, combo: &KeyCombo) -> Self {
        Self::new(id, combo.to_string())
    }

    /// Sets the fill behind the label.
    pub(crate) fn background(mut self, color: impl Into<Hsla>) -> Self {
        self.background = color.into();
        self
    }

    /// Sets the cap border colour.
    pub(crate) fn border_color(mut self, color: impl Into<Hsla>) -> Self {
        self.border = color.into();
        self
    }

    /// Sets the label colour, overriding the inherited one.
    pub(crate) fn text_color(mut self, color: impl Into<Hsla>) -> Self {
        self.text = Some(color.into());
        self
    }

    /// Sets the shadow drawn under the cap.
    pub(crate) fn shadow_color(mut self, color: impl Into<Hsla>) -> Self {
        self.shadow = color.into();
        self
    }

    /// Builds the keycap element.
    fn build(self) -> gpui::Stateful<Div> {
        let cap = div()
            .id(self.id)
            .flex()
            .items_center()
            .justify_center()
            .h(px(HEIGHT))
            .min_w(px(MIN_WIDTH))
            .px(px(PADDING_X))
            .rounded(px(RADIUS))
            .border_1()
            .border_color(self.border)
            .bg(self.background)
            .text_size(px(FONT_SIZE))
            .font_family("Lilex")
            .font_weight(FontWeight::SEMIBOLD)
            .line_height(px(HEIGHT))
            .shadow(vec![BoxShadow::new(px(0.0), px(SHADOW_DEPTH), self.shadow)]);

        match self.text {
            Some(color) => cap.text_color(color).child(self.label),
            None => cap.child(self.label),
        }
    }
}

impl IntoElement for Kbd {
    type Element = gpui::Stateful<Div>;

    fn into_element(self) -> Self::Element {
        self.build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Keystroke;

    #[test]
    fn bare_key_renders_alone() {
        assert_eq!(KeyCombo::from_tokens(&["esc"]).to_string(), "esc");
    }

    #[test]
    fn alt_and_key_join_with_plus() {
        assert_eq!(KeyCombo::from_tokens(&["alt", "2"]).to_string(), "Alt + 2");
    }

    #[test]
    fn tokens_translate_to_labels() {
        assert_eq!(
            KeyCombo::from_tokens(&["ctrl", "shift", "s"]).to_string(),
            "Ctrl + Shift + S"
        );
        assert_eq!(KeyCombo::from_tokens(&["cmd", "k"]).to_string(), "Meta + K");
    }

    #[test]
    fn modifiers_are_recognised_in_any_case() {
        assert_eq!(
            KeyCombo::from_tokens(&["ALT", "2"]),
            KeyCombo::from_tokens(&["alt", "2"])
        );
    }

    #[test]
    fn key_is_separated_from_modifiers() {
        let combo = KeyCombo::from_tokens(&["alt", "2"]);
        assert_eq!(combo.key(), Some("2"));
    }

    #[test]
    fn a_word_key_stays_verbatim() {
        let combo = KeyCombo::from_tokens(&["shift", "Enter"]);
        assert_eq!(combo.to_string(), "Shift + Enter");
        assert_eq!(combo.key(), Some("Enter"));
    }

    #[test]
    fn typed_keys_and_tokens_agree() {
        let typed = KeyCombo::new(&[Key::ALT, Key::char('s')]);
        let tokens = KeyCombo::from_tokens(&["Alt", "S"]);
        assert_eq!(typed, tokens);
        assert_eq!(typed.to_string(), "Alt + S");
    }

    fn keystroke(modifiers: gpui::Modifiers, key: &str) -> Keystroke {
        Keystroke {
            modifiers,
            key: key.to_owned(),
            key_char: None,
        }
    }

    fn alt() -> gpui::Modifiers {
        gpui::Modifiers {
            alt: true,
            ..gpui::Modifiers::default()
        }
    }

    #[test]
    fn matches_the_exact_modifier_and_key() {
        let combo = KeyCombo::new(&[Key::ALT, Key::char('S')]);
        assert!(combo.matches(&keystroke(alt(), "s")));
    }

    #[test]
    fn does_not_match_extra_modifiers() {
        let combo = KeyCombo::new(&[Key::ALT, Key::char('S')]);
        let ctrl_alt = gpui::Modifiers {
            control: true,
            ..alt()
        };
        let alt_shift = gpui::Modifiers {
            shift: true,
            ..alt()
        };
        assert!(!combo.matches(&keystroke(ctrl_alt, "s")));
        assert!(!combo.matches(&keystroke(alt_shift, "s")));
    }

    #[test]
    fn does_not_match_a_different_key() {
        let combo = KeyCombo::new(&[Key::ALT, Key::char('S')]);
        assert!(!combo.matches(&keystroke(alt(), "t")));
    }

    #[test]
    fn a_bare_key_matches_with_no_modifiers() {
        let combo = KeyCombo::new(&[Key::named("esc")]);
        assert!(combo.matches(&keystroke(gpui::Modifiers::default(), "esc")));
        assert!(!combo.matches(&keystroke(alt(), "esc")));
    }
}
