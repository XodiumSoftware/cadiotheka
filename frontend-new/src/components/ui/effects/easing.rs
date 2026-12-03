//! Motion tokens shared by the hover and entrance effects.

use std::time::Duration;

use gpui_base::motion::Easing;

/// How long one leg of a hover tint runs for, entering or leaving.
pub(crate) const EASE_OUT_MS: u64 = 180;

/// Curve for a hover tint arriving at its target.
///
/// Entering decelerates, so the change lands softly.
pub(crate) fn ease_out() -> Easing {
    Easing::EaseOut
}

/// Curve for a hover tint leaving its target.
///
/// Leaving accelerates instead, so a return reads at the same length as the way in
/// rather than snapping out of the enter curve's flat tail.
pub(crate) fn ease_in() -> Easing {
    Easing::EaseIn
}

/// How long one leg of a hover tint runs for.
pub(crate) fn ease_out_duration() -> Duration {
    Duration::from_millis(EASE_OUT_MS)
}
