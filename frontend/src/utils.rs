//! Small helpers shared across the UI.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, Div, ElementId, Entity, Hsla, InteractiveElement, Pixels, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_base::ElementExt;
use gpui_base::motion::{Easing, Transition, transition};

use crate::app::EASE_DURATION;
use crate::components::ui::tooltip::{Position, TooltipGlobal};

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

/// Reports a hover state and, while hovered, the label and bounds a tooltip
/// shows.
///
/// Split out of [`with_tooltip`] because render paths without an `App` (such as
/// a value-based `IntoElement` impl) can only reach `cx` from inside a hover
/// callback, where this is legal to call.
pub(crate) fn report_hover(
    cx: &mut App,
    hovered: bool,
    make: impl FnOnce() -> (String, Option<Bounds<Pixels>>, Position),
) {
    let Some(slot) = cx
        .try_global::<TooltipGlobal>()
        .map(|global| global.0.clone())
    else {
        return;
    };
    slot.update(cx, |slot, cx| {
        slot.hovered = hovered;
        if hovered {
            let (label, bounds, position) = make();
            slot.label = Some(label);
            slot.bounds = bounds;
            slot.position = position;
        }
        cx.notify();
    });
}

/// Wraps `content` so hovering it reports `label` to the shared tooltip slot.
///
/// When `hover_flag` is given, the element's hover state is also written into
/// it, so parts of the content can recolour while hovered without wiring a
/// second `on_hover`. The element is returned unchanged when the slot global
/// is absent, which keeps render cheap in tests that never install one.
pub(crate) fn with_tooltip(
    content: Stateful<Div>,
    label: impl Into<String>,
    position: Position,
    hover_flag: Option<Entity<bool>>,
    cx: &mut App,
) -> Stateful<Div> {
    let label = label.into();
    if cx.try_global::<TooltipGlobal>().is_none() {
        return content;
    }

    let bounds = Rc::new(Cell::new(None::<Bounds<Pixels>>));
    let writer = bounds.clone();

    content
        .on_prepaint(move |rect, _, _| writer.set(Some(rect)))
        .on_hover(move |hovered, _, cx| {
            let label = label.clone();
            let bounds = bounds.clone();
            report_hover(cx, *hovered, || (label, bounds.get(), position));
            if let Some(flag) = &hover_flag {
                flag.update(cx, |flag, cx| {
                    *flag = *hovered;
                    cx.notify();
                });
            }
        })
}

/// Builds a metric chip and wires a top tooltip onto it.
///
/// When `hover_flag` is given, the chip's hover state is also written into it,
/// so elements inside can recolour while hovered.
pub(crate) fn tooltip_metric(
    id: ElementId,
    label: String,
    hover_flag: Option<Entity<bool>>,
    cx: &mut App,
) -> Stateful<Div> {
    let chip = div().id(id).flex().items_center().gap(px(4.0));
    with_tooltip(chip, label, Position::Top, hover_flag, cx)
}

/// The favorite count a chip previews while hovered.
///
/// Hovering shows what a click would leave behind: a favorited project would
/// lose one, and an unfavorited one would gain one. The real count is used at
/// rest, and a removal never dips below zero.
pub(crate) fn preview_favorite_count(count: u64, favorited: bool, hovered: bool) -> u64 {
    match (favorited, hovered) {
        (true, true) => count.saturating_sub(1),
        (false, true) => count.saturating_add(1),
        _ => count,
    }
}
