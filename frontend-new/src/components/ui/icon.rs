//! Icons that tint on hover.

use gpui::{
    App, ElementId, Hsla, InteractiveElement, IntoElement, Stateful, StyleRefinement, Styled,
    Window, svg,
};

use crate::utils::eased_hover_color;

/// An icon that can ease to a colour while its region is hovered.
///
/// Wraps an icon payload so callers chain the usual `Styled` setters, such as
/// `.size(..)` and `.text_color(..)`, followed by `.on_hover_color(..)`.
pub(crate) struct Icon {
    /// The underlying icon element.
    element: Stateful<gpui::Svg>,
    /// Eased colour sampled from the hover state, when set.
    hover: Option<Hsla>,
}

impl Icon {
    /// Wraps a raw SVG payload as an icon registered under `id`.
    pub(crate) fn new(id: &'static str, data: &'static str) -> Self {
        Self {
            element: svg().data(data.as_bytes()).id(id),
            hover: None,
        }
    }

    /// Eases the icon from `rest` toward `tint` as `hovered` changes.
    pub(crate) fn on_hover_color(
        mut self,
        id: impl Into<ElementId>,
        hovered: bool,
        rest: Hsla,
        tint: Hsla,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        self.hover = Some(eased_hover_color(id, hovered, rest, tint, window, cx));
        self
    }
}

impl Styled for Icon {
    fn style(&mut self) -> &mut StyleRefinement {
        self.element.style()
    }
}

impl IntoElement for Icon {
    type Element = Stateful<gpui::Svg>;

    fn into_element(self) -> Self::Element {
        match self.hover {
            Some(color) => self.element.text_color(color),
            None => self.element,
        }
    }
}
