//! Glow that follows the pointer inside a hovered region.
//!
//! The style API has no radial gradient, so the falloff is painted by hand as a
//! stack of concentric circles on a canvas. Each ring carries a share of the
//! glow's alpha, and the rings together sum to a smooth fade from the pointer
//! outwards.

use gpui::{
    Bounds, Div, Hsla, ParentElement, Pixels, Point, Styled, Window, canvas, div, fill, point, px,
    size,
};

use crate::theme;

/// Radius the glow fades out over.
const RADIUS: f32 = 160.0;

/// Number of rings the falloff is painted from.
///
/// More rings soften the banding; 24 is smooth at this radius.
const RINGS: u32 = 24;

/// Alpha of the glow at the pointer.
const PEAK_ALPHA: f32 = 0.14;

/// The glow layer, stacked under a region's content.
///
/// `pointer` is relative to the region the browser reported, which is the same space
/// the layer paints in. Nothing is painted when the region is not hovered.
pub(crate) fn spotlight(pointer: Option<Point<Pixels>>, hovered: bool) -> Div {
    div().absolute().top_0().left_0().size_full().child(
        canvas(
            |bounds, _, _| bounds,
            move |_, _, window: &mut Window, cx| {
                if !hovered || cx.reduce_motion() {
                    return;
                }
                let Some(pointer) = pointer else {
                    return;
                };
                paint_rings(pointer, window);
            },
        )
        .size_full(),
    )
}

/// Paints the rings that make up the glow, outermost first.
fn paint_rings(center: Point<Pixels>, window: &mut Window) {
    let rings = f32::from(u16::try_from(RINGS).expect("ring count fits u16"));
    let step = RADIUS / rings;
    let ring_alpha = PEAK_ALPHA / rings;

    for ring in (0..RINGS).rev() {
        let radius = step * f32::from(u16::try_from(ring + 1).expect("ring index fits u16"));
        let color = Hsla {
            a: ring_alpha,
            ..theme::SECONDARY.into()
        };
        let ring_bounds = Bounds {
            origin: point(center.x - px(radius), center.y - px(radius)),
            size: size(px(radius * 2.0), px(radius * 2.0)),
        };
        window.paint_quad(fill(ring_bounds, color).corner_radii(px(radius)));
    }
}
