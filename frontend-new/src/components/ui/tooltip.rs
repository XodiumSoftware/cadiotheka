//! Small labels that sit above their target.

use gpui::{
    Bounds, BoxShadow, Div, ElementId, Entity, FontWeight, Global, InteractiveElement,
    ParentElement, Pixels, Stateful, Styled, div, hsla, px,
};

use crate::theme;

/// Store of the tooltip a hovered trigger asked to show, as an app-wide global.
#[derive(Clone)]
pub(crate) struct TooltipGlobal(pub(crate) Entity<ActiveTooltip>);

impl Global for TooltipGlobal {}

/// Per-window store of the tooltip a hovered trigger asked to show.
#[derive(Clone, Default)]
pub(crate) struct ActiveTooltip {
    /// Text to print, kept while the tooltip fades out.
    pub(crate) label: Option<String>,
    /// Screen bounds of the trigger that requested it.
    pub(crate) bounds: Option<Bounds<Pixels>>,
    /// Whether the trigger is currently hovered; drives the fade target.
    pub(crate) hovered: bool,
}

/// A small label that hovers above its target.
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

    /// Builds the tooltip element.
    pub(crate) fn build(self) -> Stateful<Div> {
        div()
            .id(self.id)
            .whitespace_nowrap()
            .px(px(6.0))
            .py(px(3.0))
            .rounded_sm()
            .bg(theme::BASE)
            .text_color(theme::SECONDARY)
            .text_size(px(10.0))
            .font_weight(FontWeight::BOLD)
            .shadow(vec![BoxShadow::new(
                px(2.0),
                px(2.0),
                hsla(0.0, 0.0, 0.0, 0.8),
            )])
            .child(self.label)
    }
}
