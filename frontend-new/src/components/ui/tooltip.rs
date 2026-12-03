//! Small labels that sit above their target.

use gpui::{
    BoxShadow, Div, ElementId, FontWeight, InteractiveElement, ParentElement, Stateful, Styled,
    div, hsla, px,
};

use crate::theme;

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
            .absolute()
            .top_full()
            .left_0()
            .mt(px(6.0))
            .whitespace_nowrap()
            .px(px(6.0))
            .py(px(3.0))
            .rounded_sm()
            .bg(theme::BASE)
            .text_color(theme::PRIMARY)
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
