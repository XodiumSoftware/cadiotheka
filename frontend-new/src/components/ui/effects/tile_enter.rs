//! Staggered fade-and-rise played once when a group of tiles first renders.

use std::time::Duration;

use gpui::{App, Div, Pixels, Styled, Window, px};
use gpui_base::motion::{Keyframe, Keyframes, Stagger, StaggerOrigin, Timing, animate_keyframes};

use crate::components::ui::effects::easing;

/// How long one item takes to settle.
const DURATION: Duration = Duration::from_millis(400);

/// Pause before the first item moves.
const HOLD: Duration = Duration::from_millis(700);

/// Gap between neighbouring items' entrances.
const STAGGER: Duration = Duration::from_millis(90);

/// Distance an item rises as it enters.
const LIFT: f32 = 8.0;

/// Fades `cell` in and lifts it into place, keyed by `kind` and its position.
pub(crate) fn enter(
    kind: &'static str,
    index: usize,
    count: usize,
    cell: Div,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let frames = Keyframes::try_new([Keyframe::new(0.0, 0.0), Keyframe::new(1.0, 1.0)])
        .expect("static keyframes are valid");
    let value = animate_keyframes(
        (kind, format!("tile-{index}")),
        &frames,
        Timing::new(DURATION)
            .delay((HOLD + Stagger::new(STAGGER, StaggerOrigin::First).delay(index, count)).into())
            .ease(easing::ease_out()),
        window,
        cx,
    )
    .value;

    let lift: Pixels = px(LIFT);
    cell.relative().top(lift * (1.0 - value)).opacity(value)
}
