//! Small helpers shared across the UI.

use gpui::{App, ElementId, Hsla, Window};
use gpui_base::motion::{Easing, Transition, transition};

use crate::app::EASE_DURATION;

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
        Transition::new(EASE_DURATION).easing(curve),
        window,
        cx,
    )
}
