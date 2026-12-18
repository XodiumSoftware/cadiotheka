//! Eased hover colours for interactive regions.

use gpui::{App, Div, ElementId, Hsla, Stateful, StatefulInteractiveElement, Styled, Window};
use gpui_base::motion::{Easing, Transition, transition};

use crate::{app::EASE_DURATION, motion};

/// Samples a colour as `hovered` eases, from `rest` toward `tint`.
pub(crate) fn eased_hover_color(
    id: impl Into<ElementId>,
    hovered: bool,
    rest: Hsla,
    tint: Hsla,
    window: &mut Window,
    cx: &mut App,
) -> Hsla {
    let curve = if hovered {
        Easing::EaseOut
    } else {
        Easing::EaseIn
    };
    transition(
        ElementId::NamedChild(id.into().into(), "color".into()),
        if hovered { tint } else { rest },
        Transition::new(motion::duration(EASE_DURATION)).easing(curve),
        window,
        cx,
    )
}

/// Eased hover colours for a region.
///
/// Each property on the builder shares one hover state while easing on its own
/// transition; call [`Hover::apply`] to wire it onto a stateful region.
pub(crate) struct Hover {
    /// Element id the hover state and transitions are keyed to.
    id: ElementId,
    /// Resting and hovered border colours.
    border: Option<(Hsla, Hsla)>,
    /// Resting and hovered background colours.
    background: Option<(Hsla, Hsla)>,
    /// Resting and hovered text colours.
    text: Option<(Hsla, Hsla)>,
}

impl Hover {
    /// Starts a hover style keyed to `id`.
    pub(crate) fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            border: None,
            background: None,
            text: None,
        }
    }

    /// Eases the border from `rest` toward `tint` while hovered.
    pub(crate) fn border(mut self, rest: impl Into<Hsla>, tint: impl Into<Hsla>) -> Self {
        self.border = Some((rest.into(), tint.into()));
        self
    }

    /// Eases the background from `rest` toward `tint` while hovered.
    pub(crate) fn background(mut self, rest: impl Into<Hsla>, tint: impl Into<Hsla>) -> Self {
        self.background = Some((rest.into(), tint.into()));
        self
    }

    /// Eases the text colour from `rest` toward `tint` while hovered.
    pub(crate) fn text(mut self, rest: impl Into<Hsla>, tint: impl Into<Hsla>) -> Self {
        self.text = Some((rest.into(), tint.into()));
        self
    }

    /// Wires the hover state onto `region` and applies the eased colours.
    ///
    /// The region gets its one hover listener here, so a tooltip on the same
    /// element must reuse this state through
    /// [`with_tooltip`](crate::components::ui::tooltip::with_tooltip)'s
    /// `hover_flag` instead of being stacked on top.
    pub(crate) fn apply(
        self,
        region: Stateful<Div>,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let Self {
            id,
            border,
            background,
            text,
        } = self;
        let hovered = window.use_keyed_state(
            ElementId::NamedChild(id.clone().into(), "hovered".into()),
            cx,
            |_, _| false,
        );
        let is_hovered = *hovered.read(cx);

        let mut region = region;
        if let Some((rest, tint)) = border {
            let color = eased_hover_color(
                ElementId::NamedChild(id.clone().into(), "border".into()),
                is_hovered,
                rest,
                tint,
                window,
                cx,
            );
            region = region.border_color(color);
        }
        if let Some((rest, tint)) = background {
            let color = eased_hover_color(
                ElementId::NamedChild(id.clone().into(), "background".into()),
                is_hovered,
                rest,
                tint,
                window,
                cx,
            );
            region = region.bg(color);
        }
        if let Some((rest, tint)) = text {
            let color = eased_hover_color(
                ElementId::NamedChild(id.into(), "text".into()),
                is_hovered,
                rest,
                tint,
                window,
                cx,
            );
            region = region.text_color(color);
        }

        region.on_hover({
            let hovered = hovered.clone();
            move |state, _, cx| {
                hovered.update(cx, |flag, cx| {
                    *flag = *state;
                    cx.notify();
                });
            }
        })
    }
}
