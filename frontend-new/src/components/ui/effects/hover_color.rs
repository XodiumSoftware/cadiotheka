//! Eased colour driven by whether a pointer is over a region.

use gpui::prelude::FluentBuilder;
use gpui::{
    App, CursorStyle, Div, ElementId, Hsla, InteractiveElement, MouseMoveEvent, Pixels, Point,
    Stateful, StatefulInteractiveElement, Styled, Window,
};
use gpui_base::motion::{Transition, transition};

use crate::components::ui::effects::easing;

/// A colour that changes when a region is hovered.
#[derive(Clone, Copy)]
pub(crate) struct HoverTint {
    /// Colour while the region is at rest.
    pub(crate) rest: Hsla,
    /// Colour while the region is hovered.
    pub(crate) tint: Hsla,
}

impl HoverTint {
    /// A tint that leaves the property alone.
    pub(crate) fn none() -> Self {
        Self {
            rest: gpui::transparent_black(),
            tint: gpui::transparent_black(),
        }
    }

    /// Fades between two colours as the region is entered.
    pub(crate) fn new(rest: impl Into<Hsla>, tint: impl Into<Hsla>) -> Self {
        Self {
            rest: rest.into(),
            tint: tint.into(),
        }
    }
}

/// Pointer state of the region an effect belongs to.
#[derive(Clone, Copy)]
struct Hovered {
    /// Set by the region's hover handler.
    flag: bool,
    /// Last pointer position inside the region, in window coordinates.
    pointer: Option<Point<Pixels>>,
}

/// What a hovered region reports back to its builder.
pub(crate) struct HoverRegion {
    /// Colour the region's border is easing toward this frame.
    pub(crate) color: Hsla,
    /// Colour the region's background is easing toward this frame.
    pub(crate) background: Hsla,
    /// Whether the pointer is currently over the region.
    pub(crate) hovered: bool,
    /// Last pointer position inside the region, in window coordinates.
    pub(crate) pointer: Option<Point<Pixels>>,
    /// The region, with its cursor and hover handler attached.
    pub(crate) region: Stateful<Div>,
}

/// Wires hover state onto `region` and samples the colours it eases toward.
///
/// The returned colours are sampled for this frame; the caller decides what to paint
/// them on, so a surface can tint its border, its fill, both, or neither. `hovered` is
/// passed on so nested content can share the same flag.
pub(crate) fn hover_color(
    id: impl Into<ElementId>,
    region: Stateful<Div>,
    pointer: Option<CursorStyle>,
    border: HoverTint,
    background: HoverTint,
    window: &mut Window,
    cx: &mut App,
) -> HoverRegion {
    let id = id.into();

    let hovered = window.use_keyed_state(
        ElementId::NamedChild(id.clone().into(), "hovered".into()),
        cx,
        |_, _| Hovered {
            flag: false,
            pointer: None,
        },
    );

    let state = *hovered.read(cx);
    let is_hovered = state.flag;
    let curve = if is_hovered {
        easing::ease_out()
    } else {
        easing::ease_in()
    };

    let color: Hsla = transition(
        ElementId::NamedChild(id.clone().into(), "tint".into()),
        if is_hovered { border.tint } else { border.rest },
        Transition::new(easing::ease_out_duration()).easing(curve.clone()),
        window,
        cx,
    );
    let background: Hsla = transition(
        ElementId::NamedChild(id.into(), "background".into()),
        if is_hovered {
            background.tint
        } else {
            background.rest
        },
        Transition::new(easing::ease_out_duration()).easing(curve),
        window,
        cx,
    );

    let region = region
        .when_some(pointer, Styled::cursor)
        .on_hover({
            let hovered = hovered.clone();
            move |state, _, cx| {
                hovered.update(cx, |hovered, cx| {
                    hovered.flag = *state;
                    cx.notify();
                });
            }
        })
        .on_mouse_move(move |event: &MouseMoveEvent, _, cx| {
            hovered.update(cx, |hovered, cx| {
                hovered.pointer = Some(event.position);
                cx.notify();
            });
        });

    HoverRegion {
        color,
        background,
        hovered: is_hovered,
        pointer: state.pointer,
        region,
    }
}
