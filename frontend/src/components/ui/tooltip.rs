//! Small labels that sit above their target.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, BoxShadow, Div, ElementId, Entity, Font, FontWeight, Global, InteractiveElement,
    MouseButton, ParentElement, Pixels, SharedString, Stateful, StatefulInteractiveElement, Styled,
    TextRun, Window, div, hsla, px,
};
use gpui_base::ElementExt;

use crate::theme;

/// Font size of a tooltip label.
const LABEL_SIZE: f32 = 12.0;

/// Horizontal padding inside a tooltip.
const HORIZONTAL_PADDING: f32 = 6.0;

/// Vertical padding inside a tooltip.
const VERTICAL_PADDING: f32 = 3.0;

/// Store of the tooltip a hovered trigger asked to show, as an app-wide global.
#[derive(Clone)]
pub(crate) struct TooltipGlobal(pub(crate) Entity<ActiveTooltip>);

impl Global for TooltipGlobal {}

/// Edge of the trigger a tooltip is attached to.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Position {
    /// Above the trigger, outside its bounds.
    #[default]
    Top,
    /// Below the trigger, outside its bounds.
    Bottom,
    /// Level with the trigger's top edge, to its left.
    Left,
    /// Level with the trigger's top edge, to its right.
    Right,
}

/// Per-window store of the tooltip a hovered trigger asked to show.
#[derive(Clone, Default)]
pub(crate) struct ActiveTooltip {
    /// Text to print, kept while the tooltip fades out.
    pub(crate) label: Option<String>,
    /// Screen bounds of the trigger that requested it.
    pub(crate) bounds: Option<Bounds<Pixels>>,
    /// Edge of the trigger the tooltip attaches to.
    pub(crate) position: Position,
    /// Whether the trigger is currently hovered; drives the fade target.
    pub(crate) hovered: bool,
}

/// A small label that hovers beside its target.
pub(crate) struct Tooltip {
    /// Element id the tooltip is keyed to.
    id: ElementId,
    /// Text printed inside the tooltip.
    label: String,
}

impl Tooltip {
    /// Starts a tooltip with the given id.
    pub(crate) fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: String::new(),
        }
    }

    /// Sets the text printed inside the tooltip.
    pub(crate) fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Height the tooltip occupies, used to place it above or below a trigger.
    ///
    /// Every tooltip is a single nowrap line, so the height is fixed by the
    /// font size and vertical padding rather than measured after layout.
    pub(crate) const fn reserved_height() -> f32 {
        LABEL_SIZE + VERTICAL_PADDING * 2.0
    }

    /// Width the rendered label occupies, including its horizontal padding.
    ///
    /// The overlay needs this to centre a tooltip on its trigger, since a
    /// layout box is positioned by its left edge.
    pub(crate) fn measure(label: &str, window: &Window) -> Pixels {
        let font = Font {
            weight: FontWeight::BOLD,
            ..Font::default()
        };
        let run = TextRun {
            len: label.len(),
            font,
            color: theme::SECONDARY.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };

        window
            .text_system()
            .shape_line(SharedString::from(label), px(LABEL_SIZE), &[run], None)
            .width()
            + px(HORIZONTAL_PADDING * 2.0)
    }

    /// Builds the tooltip element.
    pub(crate) fn build(self) -> Stateful<Div> {
        div()
            .id(self.id)
            .whitespace_nowrap()
            .px(px(HORIZONTAL_PADDING))
            .py(px(VERTICAL_PADDING))
            .rounded_sm()
            .bg(theme::BASE)
            .text_color(theme::SECONDARY)
            .text_size(px(LABEL_SIZE))
            .font_weight(FontWeight::BOLD)
            .shadow(vec![BoxShadow::new(
                px(2.0),
                px(2.0),
                hsla(0.0, 0.0, 0.0, 0.8),
            )])
            .child(self.label)
    }
}

/// Reports a hover state and, while hovered, the label and bounds a tooltip
/// shows.
///
/// Split out of [`with_tooltip`] because render paths without an `App` (such as
/// a value-based `IntoElement` impl) can only reach `cx` from inside a hover
/// callback, where this is legal to call.
pub(crate) fn report_hover(
    cx: &mut App,
    hovered: bool,
    make: impl FnOnce() -> (String, Option<Bounds<Pixels>>, Position),
) {
    let Some(slot) = cx
        .try_global::<TooltipGlobal>()
        .map(|global| global.0.clone())
    else {
        return;
    };
    slot.update(cx, |slot, cx| {
        slot.hovered = hovered;
        if hovered {
            let (label, bounds, position) = make();
            slot.label = Some(label);
            slot.bounds = bounds;
            slot.position = position;
        }
        cx.notify();
    });
}

/// Hides the active tooltip, such as when its trigger is clicked.
pub(crate) fn dismiss_tooltip(cx: &mut App) {
    let Some(slot) = cx
        .try_global::<TooltipGlobal>()
        .map(|global| global.0.clone())
    else {
        return;
    };
    slot.update(cx, |slot, cx| {
        slot.hovered = false;
        cx.notify();
    });
}

/// Wraps `content` so hovering it reports `label` to the shared tooltip slot.
///
/// When `hover_flag` is given, the element's hover state is also written into
/// it, so parts of the content can recolour while hovered without wiring a
/// second `on_hover`. The element is returned unchanged when the slot global
/// is absent, which keeps render cheap in tests that never install one.
pub(crate) fn with_tooltip(
    content: Stateful<Div>,
    label: impl Into<String>,
    position: Position,
    hover_flag: Option<Entity<bool>>,
    cx: &mut App,
) -> Stateful<Div> {
    let label = label.into();
    if cx.try_global::<TooltipGlobal>().is_none() {
        return content;
    }

    let bounds = Rc::new(Cell::new(None::<Bounds<Pixels>>));
    let writer = bounds.clone();

    content
        .on_prepaint(move |rect, _, _| writer.set(Some(rect)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| dismiss_tooltip(cx))
        .on_hover(move |hovered, _, cx| {
            let label = label.clone();
            let bounds = bounds.clone();
            report_hover(cx, *hovered, || (label, bounds.get(), position));
            if let Some(flag) = &hover_flag {
                flag.update(cx, |flag, cx| {
                    *flag = *hovered;
                    cx.notify();
                });
            }
        })
}

/// Builds a metric chip and wires a top tooltip onto it.
///
/// When `hover_flag` is given, the chip's hover state is also written into it,
/// so elements inside can recolour while hovered.
pub(crate) fn tooltip_metric(
    id: ElementId,
    label: String,
    hover_flag: Option<Entity<bool>>,
    cx: &mut App,
) -> Stateful<Div> {
    let chip = div().id(id).flex().items_center().gap(px(4.0));
    with_tooltip(chip, label, Position::Top, hover_flag, cx)
}
