//! Root view.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, Context, Div, InteractiveElement, IntoElement, ParentElement, Pixels,
    Render, ScrollEvent, ScrollHandle, StatefulInteractiveElement, Styled, Window, div,
    ease_out_quint, point, px,
};

use crate::{components::layout::footer::footer, theme};

/// Time a wheel scroll takes to settle on its new offset.
const SCROLL_DURATION: Duration = Duration::from_millis(180);

/// Height assumed for one line of a keyboard-driven line scroll.
const SCROLL_LINE_HEIGHT: f32 = 16.0;

/// Widest the page column grows before it stops and centres.
const COLUMN_MAX_WIDTH: f32 = 1024.0;

/// Smallest gap kept between the page column and the viewport edge.
const FRAME_INSET: f32 = 18.0;

/// Root view hosting the page bands.
///
/// The page scrolls itself rather than relying on overflow scrolling: the wheel only
/// moves a target offset, and each frame eases toward it, so notched wheels glide
/// instead of jumping. The offset is applied to the page column's scroll handle, so
/// gliding shifts painted children without re-running layout.
pub(crate) struct App {
    /// Offset the wheel is asking for, as a distance from the top of the content.
    target: Pixels,
    /// Paint-time scroll offset of the page column.
    scroll_handle: ScrollHandle,
}

impl App {
    /// Creates the root view.
    pub(crate) fn new() -> Self {
        Self {
            target: px(0.0),
            scroll_handle: ScrollHandle::new(),
        }
    }

    /// Highest offset the content allows, in pixels from the top.
    fn max_offset(&self) -> Pixels {
        self.scroll_handle.max_offset().y
    }
}

fn clamp_offset(offset: Pixels, max_offset: Pixels) -> Pixels {
    offset.clamp(px(0.0), max_offset.max(px(0.0)))
}

/// Draws a rule above a band, separating it from the one before.
fn banded(band: impl IntoElement) -> Div {
    div()
        .border_t(px(1.0))
        .border_color(theme::RULE)
        .child(band)
}

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.target = clamp_offset(self.target, self.max_offset());

        let available = window.viewport_size().width;
        let inset = ((available - px(COLUMN_MAX_WIDTH)) / 2.0).max(px(FRAME_INSET));

        let from = -self.scroll_handle.offset().y;
        let target = self.target;
        let scroll_handle = self.scroll_handle.clone();

        div()
            .id("page")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme::BASE)
            .text_color(theme::SECONDARY)
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let delta = event.delta.pixel_delta(px(SCROLL_LINE_HEIGHT)).y;
                let max = this.max_offset();
                this.target = clamp_offset(this.target - delta, max);
                cx.notify();
            }))
            .child(
                div()
                    .id("page-column")
                    .flex()
                    .flex_col()
                    .absolute()
                    .top(px(0.0))
                    .bottom(px(0.0))
                    .left(inset)
                    .right(inset)
                    .track_scroll(&scroll_handle)
                    .border_l(px(1.0))
                    .border_r(px(1.0))
                    .border_color(theme::RULE)
                    .child(banded(footer(window, cx)))
                    .with_animation(
                        "page-scroll",
                        Animation::new(SCROLL_DURATION).with_easing(ease_out_quint()),
                        move |this, progress| {
                            scroll_handle
                                .set_offset(point(px(0.0), -(from + (target - from) * progress)));
                            this
                        },
                    ),
            )
    }
}
