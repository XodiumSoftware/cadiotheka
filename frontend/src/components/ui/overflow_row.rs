//! A row of badges that collapses its overflow into a `+N` label.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, Div, ElementId, FontWeight, Hsla, InteractiveElement, ParentElement, Pixels,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_base::ElementExt;

use crate::components::ui::tooltip::{Position, TooltipGlobal};
use crate::theme;

/// One badge shown by [`OverflowRow`].
#[derive(Clone)]
pub(crate) struct OverflowItem {
    /// Text printed inside the badge, typically a tag label.
    label: String,
    /// Background colour of the badge.
    background: Hsla,
    /// Text colour drawn over the background.
    foreground: Hsla,
}

impl OverflowItem {
    /// Creates a badge from a label and its background colour.
    ///
    /// Tag text is always [`theme::SECONDARY`] rather than a computed contrast
    /// pick, so every badge reads at the same weight across the palette.
    pub(crate) fn new(label: impl Into<String>, background: impl Into<Hsla>) -> Self {
        Self {
            label: label.into(),
            background: background.into(),
            foreground: theme::SECONDARY.into(),
        }
    }
}

/// Builds the badge for a project's stored tag id.
///
/// Falls back to the raw id and the rule colour when the catalog does not
/// know it, so a tag removed from the catalog stays visible on the projects
/// that still reference it.
pub(crate) fn tag_badge(id: &str, catalog: &[shared::tags::Tag]) -> OverflowItem {
    match catalog.iter().find(|tag| tag.id == id) {
        Some(tag) => OverflowItem::new(tag.label.clone(), gpui::rgb(tag.color)),
        None => OverflowItem::new(id.to_owned(), theme::RULE),
    }
}

/// Number of badges shown directly before the rest collapse into `+N`.
const MAX_VISIBLE: usize = 2;

/// Font size of a badge label.
const BADGE_TEXT_SIZE: f32 = 9.0;

/// Renders a single non-wrapping row of badges.
///
/// Items beyond [`MAX_VISIBLE`] are dropped and summarised by a `+N` badge,
/// which lists the hidden labels in a tooltip.
pub(crate) fn overflow_row(
    id: impl Into<ElementId>,
    items: &[OverflowItem],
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
        row = row.child(
            badge(ElementId::NamedChild(
                id.clone().into(),
                SharedString::from(index.to_string()),
            ))
            .bg(item.background)
            .text_color(item.foreground)
            .child(item.label.clone()),
        );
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
}
