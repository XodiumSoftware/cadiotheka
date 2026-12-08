//! Small labels that sit above their target.

use gpui::{
    Bounds, BoxShadow, Div, ElementId, Entity, Font, FontWeight, Global, InteractiveElement,
    ParentElement, Pixels, SharedString, Stateful, Styled, TextRun, Window, div, hsla, px,
};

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
