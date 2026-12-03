//! Hover state driven onto a region.

use gpui::prelude::FluentBuilder;
use gpui::{
    App, CursorStyle, Div, ElementId, InteractiveElement, MouseMoveEvent, Pixels, Point, Stateful,
    StatefulInteractiveElement, Styled, Window,
};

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
    /// Whether the pointer is currently over the region.
    pub(crate) hovered: bool,
    /// The region, with its cursor and hover handler attached.
    pub(crate) region: Stateful<Div>,
}

/// Wires hover state onto `region`.
///
/// `hovered` is passed on so nested content can share the same flag.
pub(crate) fn hover_color(
    id: impl Into<ElementId>,
    region: Stateful<Div>,
    pointer: Option<CursorStyle>,
    window: &mut Window,
    cx: &mut App,
) -> HoverRegion {
    let id = id.into();

    let hovered = window.use_keyed_state(
        ElementId::NamedChild(id.into(), "hovered".into()),
        cx,
        |_, _| Hovered {
            flag: false,
            pointer: None,
        },
    );

    let state = *hovered.read(cx);
    let is_hovered = state.flag;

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
        hovered: is_hovered,
        region,
    }
}
