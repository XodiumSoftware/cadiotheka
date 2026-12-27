//! A row of badges that collapses its overflow into a `+N` label.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, CursorStyle, Div, ElementId, FontWeight, Hsla, InteractiveElement, ParentElement,
    Pixels, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_base::ElementExt;

use crate::components::ui::tooltip::{Position, TooltipGlobal};
use crate::theme;

/// Called with a tag's wire id when its badge is clicked as a filter trigger.
pub(crate) type TagClickHandler = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// One badge shown by [`OverflowRow`].
#[derive(Clone)]
pub(crate) struct OverflowItem {
    /// Text printed inside the badge, typically a tag label.
    label: String,
    /// Background colour of the badge.
    background: Hsla,
    /// Text colour drawn over the background.
    foreground: Hsla,
    /// Tag wire id, when the badge represents a tag.
    id: Option<String>,
}

impl OverflowItem {
    /// Creates a badge from a label and its background colour.
    ///
    /// The label uses [`theme::SECONDARY`] by default; tag badges should use
    /// [`Self::tag`] so the label colour follows the background's contrast.
    pub(crate) fn new(label: impl Into<String>, background: impl Into<Hsla>) -> Self {
        Self {
            label: label.into(),
            background: background.into(),
            foreground: theme::SECONDARY.into(),
            id: None,
        }
    }

    /// Creates a tag badge whose label colour is chosen for contrast.
    pub(crate) fn tag(label: impl Into<String>, background: u32) -> Self {
        Self {
            label: label.into(),
            background: gpui::rgb(background).into(),
            foreground: tag_text_color(background),
            id: None,
        }
    }

    /// Attaches the tag wire id so the badge can act as a filter trigger.
    fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
}

/// Background luminance above which dark label text reads better than light.
///
/// The value is the WCAG threshold for choosing black over white text at a
/// 4.5:1 contrast ratio.
const DARK_TEXT_THRESHOLD: f32 = 0.179;

/// Returns the label colour that reads best on `background`.
///
/// Light badges get the page's dark ink; dark badges keep the regular light
/// body text.
pub(crate) fn tag_text_color(background: u32) -> Hsla {
    if relative_luminance(background) > DARK_TEXT_THRESHOLD {
        theme::BLACK.into()
    } else {
        theme::SECONDARY.into()
    }
}

/// Returns the WCAG relative luminance of a `0xRRGGBB` colour.
fn relative_luminance(color: u32) -> f32 {
    let channel = |shift: u32| {
        let value = u8::try_from((color >> shift) & 0xFF).unwrap_or(0);
        let value = f32::from(value) / 255.0;
        if value <= 0.039_28 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };

    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

/// Builds the badge for a project's stored tag id.
///
/// Falls back to the raw id and the rule colour when the catalog does not
/// know it, so a tag removed from the catalog stays visible on the projects
/// that still reference it.
pub(crate) fn tag_badge(id: &str, catalog: &[shared::tags::Tag]) -> OverflowItem {
    match catalog.iter().find(|tag| tag.id == id) {
        Some(tag) => OverflowItem::tag(tag.label.clone(), tag.color).with_id(id),
        None => OverflowItem::new(id.to_owned(), theme::RULE).with_id(id),
    }
}

/// Number of badges shown directly before the rest collapse into `+N`.
const MAX_VISIBLE: usize = 2;

/// Font size of a badge label.
const BADGE_TEXT_SIZE: f32 = 9.0;

/// Renders a row of tag badges, each clickable when `on_click` is set.
///
/// Items beyond [`MAX_VISIBLE`] collapse into a `+N` badge. A badge whose tag
/// id is known and whose handler is set behaves as a filter trigger: it shows a
/// pointing hand and calls the handler without letting the click reach the
/// surface behind it.
pub(crate) fn tag_row(
    id: impl Into<ElementId>,
    items: &[OverflowItem],
    on_click: Option<&TagClickHandler>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let id = id.into();
    let split = items.len().min(MAX_VISIBLE);
    let (visible, hidden) = items.split_at(split);

    let mut row = div()
        .flex()
        .flex_nowrap()
        .items_center()
        .gap(px(4.0))
        .overflow_hidden();

    for (index, item) in visible.iter().enumerate() {
        let mut chip = badge(ElementId::NamedChild(
            id.clone().into(),
            SharedString::from(index.to_string()),
        ))
        .bg(item.background)
        .text_color(item.foreground)
        .child(item.label.clone());

        if let (Some(handler), Some(tag_id)) = (on_click, item.id.as_ref()) {
            let handler = handler.clone();
            let tag_id = tag_id.clone();
            chip = chip
                .cursor(CursorStyle::PointingHand)
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    handler(&tag_id, window, cx);
                });
        }

        row = row.child(chip);
    }

    if hidden.is_empty() {
        return row;
    }

    let summary = hidden
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>()
        .join(" · ");

    row.child(overflow_badge(
        ElementId::NamedChild(id.into(), SharedString::from("overflow")),
        hidden.len(),
        summary,
        window,
        cx,
    ))
}

/// Builds the shared badge shell, before its body and colours are set.
fn badge(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(5.0))
        .py(px(1.0))
        .border_1()
        .border_color(theme::RULE.opacity(0.3))
        .text_size(px(BADGE_TEXT_SIZE))
        .font_weight(FontWeight::BOLD)
        .whitespace_nowrap()
}

/// Builds the `+N` badge and wires its tooltip.
fn overflow_badge(
    id: ElementId,
    count: usize,
    summary: String,
    _window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let trigger = badge(id)
        .text_color(theme::SECONDARY)
        .border_color(theme::RULE.opacity(0.5))
        .child(format!("+{count}"));

    let Some(slot) = cx
        .try_global::<TooltipGlobal>()
        .map(|global| global.0.clone())
    else {
        return trigger;
    };

    let bounds = Rc::new(Cell::new(None::<Bounds<Pixels>>));
    let writer = bounds.clone();

    trigger
        .on_prepaint(move |rect, _, _| writer.set(Some(rect)))
        .on_hover(move |hovered, _, cx| {
            slot.update(cx, |slot, cx| {
                slot.hovered = *hovered;
                if *hovered {
                    slot.label = Some(summary.clone());
                    slot.bounds = bounds.get();
                    slot.position = Position::Bottom;
                }
                cx.notify();
            });
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::tags::Tag;

    #[test]
    fn a_known_tag_uses_its_catalog_label() {
        let catalog = [Tag::new("vehicle", "Vehicle", 0x0015_803d)];
        assert_eq!(tag_badge("vehicle", &catalog).label, "Vehicle");
    }

    #[test]
    fn an_unknown_tag_falls_back_to_its_id() {
        let catalog = [Tag::new("vehicle", "Vehicle", 0x0015_803d)];
        assert_eq!(tag_badge("retired", &catalog).label, "retired");
    }

    #[test]
    fn light_tag_backgrounds_get_dark_text() {
        for color in [0x00ca_8a04, 0x00d9_7706, 0x00ea_580c] {
            assert!(
                relative_luminance(color) > DARK_TEXT_THRESHOLD,
                "{color:#08x}"
            );
        }
    }

    #[test]
    fn dark_tag_backgrounds_keep_light_text() {
        for color in [0x001d_4ed8, 0x0037_4151, 0x0015_803d] {
            assert!(
                relative_luminance(color) < DARK_TEXT_THRESHOLD,
                "{color:#08x}"
            );
        }
    }
}
