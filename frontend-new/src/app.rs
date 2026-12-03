//! Root view.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AppContext, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, ScrollEvent, ScrollHandle, StatefulInteractiveElement, Styled,
    Window, div, ease_out_quint, point, px,
};
use gpui_base::motion::{Easing, Transition, transition};

use crate::{
    components::layout::footer::footer,
    components::layout::header::header,
    components::layout::hero::hero,
    components::ui::tooltip::{ActiveTooltip, Tooltip, TooltipGlobal},
    theme,
};

/// Time a wheel scroll takes to settle on its new offset.
const SCROLL_DURATION: Duration = Duration::from_millis(180);

/// How long one leg of a hover tint runs for, entering or leaving.
pub(crate) const EASE_DURATION: Duration = Duration::from_millis(90);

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
    /// Tooltip state shared with the buttons on the page.
    tooltip: Option<Entity<ActiveTooltip>>,
}

impl App {
    /// Creates the root view.
    pub(crate) fn new() -> Self {
        Self {
            target: px(0.0),
            scroll_handle: ScrollHandle::new(),
            tooltip: None,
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

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.target = clamp_offset(self.target, self.max_offset());

        let tooltip = self.tooltip.get_or_insert_with(|| {
            let tooltip = cx.new(|_| ActiveTooltip::default());
            cx.observe(&tooltip, |_, _, cx| cx.notify()).detach();
            cx.set_global(TooltipGlobal(tooltip.clone()));
            tooltip
        });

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
                    .left(inset)
                    .right(inset)
                    .track_scroll(&scroll_handle)
                    .border_color(theme::RULE)
                    .child(header(window, cx))
                    .child(hero())
                    .child(footer(window, cx))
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
            .child(tooltip_overlay(tooltip, window, cx))
    }
}

/// Delay before the tooltip starts to appear once hovered.
const TOOLTIP_SHOW_DELAY: Duration = Duration::from_millis(300);

/// How long the tooltip takes to fade in or out.
const TOOLTIP_FADE_DURATION: Duration = Duration::from_millis(120);

/// Paints the tooltip requested by the currently hovered trigger, fading it in and out.
fn tooltip_overlay(
    tooltip: &Entity<ActiveTooltip>,
    window: &mut Window,
    cx: &mut Context<App>,
) -> impl IntoElement {
    let active = tooltip.read(cx).clone();

    let opacity = match &active.label {
        Some(_) if active.hovered => transition(
            "tooltip-opacity",
            1.0,
            Transition::new(TOOLTIP_FADE_DURATION)
                .delay(TOOLTIP_SHOW_DELAY)
                .easing(Easing::EaseOut),
            window,
            cx,
        ),
        Some(_) => transition(
            "tooltip-opacity",
            0.0,
            Transition::new(TOOLTIP_FADE_DURATION).easing(Easing::EaseIn),
            window,
            cx,
        ),
        None => 0.0,
    };

    if !active.hovered && opacity <= 0.0 && active.label.is_some() {
        tooltip.update(cx, |tooltip, cx| {
            tooltip.label = None;
            tooltip.bounds = None;
            cx.notify();
        });
    }

    let positioned = active
        .label
        .zip(active.bounds)
        .filter(|_| opacity > 0.0)
        .map(|(label, bounds)| {
            div()
                .absolute()
                .left(bounds.origin.x)
                .top(bounds.origin.y + bounds.size.height + px(6.0))
                .child(Tooltip::new("active-tooltip").label(label).build())
        });

    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .children(positioned)
        .opacity(opacity)
}
