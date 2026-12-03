//! Eased tint an icon takes from its region's hover state.

use gpui::{ElementId, Hsla, Window};
use gpui_base::motion::{Transition, transition};

use crate::components::ui::effects::easing;

/// Samples an icon's colour and opacity as `hovered` eases.
///
/// `Svg` inherits neither property from its parent, so the caller paints both on
/// the icon itself.
pub(crate) fn icon_tint(
    id: impl Into<ElementId>,
    hovered: bool,
    rest: Hsla,
    rest_opacity: f32,
    tint: Hsla,
    window: &mut Window,
    cx: &mut gpui::App,
) -> (Hsla, f32) {
    let id = id.into();
    let target = if hovered {
        (tint, 1.0)
    } else {
        (rest, rest_opacity)
    };
    let curve = if hovered {
        easing::ease_out()
    } else {
        easing::ease_in()
    };

    let color: Hsla = transition(
        ElementId::NamedChild(id.clone().into(), "color".into()),
        target.0,
        Transition::new(easing::ease_out_duration()).easing(curve.clone()),
        window,
        cx,
    );
    let opacity: f32 = transition(
        ElementId::NamedChild(id.into(), "opacity".into()),
        target.1,
        Transition::new(easing::ease_out_duration()).easing(curve),
        window,
        cx,
    );

    (color, opacity)
}
