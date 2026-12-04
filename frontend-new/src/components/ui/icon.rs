//! Icons that tint on hover.

use std::time::Duration;

use gpui::{
    App, Div, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, Radians,
    StyleRefinement, Styled, TimedTransformation, Transformation, Window, div, px, svg,
};

use crate::utils::eased_hover_color;

/// Square size applied to every icon so it never lays out at zero.
///
/// A `Svg` with no explicit size takes its size from layout, and as a flex
/// child it can be shrunk to zero for a frame, which gpui cannot rasterise and
/// logs as "can't render at a zero size". A default square plus a non-shrinking
/// wrapper keeps the box intact; callers override it with `.size(..)`.
const DEFAULT_SIZE: f32 = 16.0;

/// An icon that can ease to a colour while its region is hovered.
///
/// Wraps an icon payload so callers chain the usual `Styled` setters, such as
/// `.size(..)` and `.text_color(..)`, followed by `.on_hover_color(..)`.
pub(crate) struct Icon {
    /// The underlying icon element.
    element: gpui::Stateful<gpui::Svg>,
    /// Eased colour sampled from the hover state, when set.
    hover: Option<Hsla>,
}

impl Icon {
    /// Wraps a raw SVG payload as an icon registered under `id`.
    pub(crate) fn new(id: &'static str, data: &'static str) -> Self {
        Self {
            element: svg().data(data.as_bytes()).size(px(DEFAULT_SIZE)).id(id),
            hover: None,
        }
    }

    /// Wraps a payload that turns once every `period`, for use as a spinner.
    ///
    /// The rotation is applied to the payload before it is keyed, and is a
    /// paint-time transformation, so later frames turn the sprite rather than
    /// re-rendering the view.
    pub(crate) fn spinning(id: &'static str, data: &'static str, period: Duration) -> Self {
        let from = Transformation::rotate(Radians(0.0));
        Self {
            element: svg()
                .data(data.as_bytes())
                .size(px(DEFAULT_SIZE))
                .with_timed_transformation(TimedTransformation::rotation(period, from))
                .id(id),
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
    type Element = Div;

    fn into_element(self) -> Self::Element {
        let colored = match self.hover {
            Some(color) => self.element.text_color(color),
            None => self.element,
        };
        div().flex_shrink_0().child(colored)
    }
}
