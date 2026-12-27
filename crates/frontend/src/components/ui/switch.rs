//! Sliding switches for binary settings.
//!
//! The builder mirrors [`Button`](super::button::Button): start with
//! [`Switch::new`], chain the setters, and call [`Switch::build`] where a
//! window is available, because the thumb and track animate through keyed
//! transitions.

use std::{rc::Rc, time::Duration};

use gpui::{
    AnyElement, App, BoxShadow, CursorStyle, Div, ElementId, Hsla, InteractiveElement, IntoElement,
    ParentElement, Pixels, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_base::motion::{Easing, Transition, transition};

use crate::components::ui::tooltip::{Position, with_tooltip};
use crate::{motion, theme};

/// How long the thumb takes to slide between sides, and the track to recolour.
const EASE_DURATION: Duration = Duration::from_millis(150);

/// Width of the track, in pixels.
const TRACK_WIDTH: f32 = 36.0;

/// Height of the track, in pixels.
const TRACK_HEIGHT: f32 = 20.0;

/// Distance the thumb keeps from the track's edge, in pixels.
const THUMB_INSET: f32 = 2.0;

/// Diameter of the thumb, in pixels.
const THUMB_SIZE: f32 = TRACK_HEIGHT - THUMB_INSET * 2.0;

/// How far the thumb travels from its off to its on position, in pixels.
const THUMB_TRAVEL: f32 = TRACK_WIDTH - THUMB_SIZE - THUMB_INSET * 2.0;

/// Handler run with the value the switch asks its owner to store.
type ChangeHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Ring drawn while the switch is keyboard-focused.
fn focus_shadow() -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.0), px(0.0), theme::SECONDARY.into()).spread_radius(px(2.0))]
}

/// A sliding on/off switch.
///
/// The switch owns no state: `checked` says where the thumb rests, and
/// [`Switch::on_change`] receives the value the owner should store.
pub(crate) struct Switch {
    /// Element id the switch and its transitions key to.
    id: ElementId,
    /// Whether the switch reads as on.
    checked: bool,
    /// Icon drawn inside the thumb.
    icon: Option<AnyElement>,
    /// Text shown in a tooltip beside the switch.
    tooltip: Option<(String, Position)>,
    /// Handler run with the requested value.
    on_change: Option<ChangeHandler>,
}

impl Switch {
    /// Starts a switch with the given id.
    pub(crate) fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            checked: false,
            icon: None,
            tooltip: None,
            on_change: None,
        }
    }

    /// Sets whether the switch reads as on.
    pub(crate) fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Sets an icon drawn inside the thumb.
    pub(crate) fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }

    /// Sets the text shown in a tooltip, placed at `position`.
    pub(crate) fn tooltip(mut self, label: impl Into<String>, position: Position) -> Self {
        self.tooltip = Some((label.into(), position));
        self
    }

    /// Sets the handler run with the value the owner should store.
    pub(crate) fn on_change(
        mut self,
        handler: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    /// Builds the switch element.
    ///
    /// Takes the window and app so the track colour, thumb colour, and thumb
    /// position can ease toward the new state through keyed transitions.
    pub(crate) fn build(self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let Self {
            id,
            checked,
            icon,
            tooltip,
            on_change,
        } = self;

        let ease = motion::duration(EASE_DURATION);

        let track_color: Hsla = transition(
            ElementId::NamedChild(id.clone().into(), "track-color".into()),
            if checked {
                theme::PRIMARY.into()
            } else {
                theme::RULE.opacity(0.35).into()
            },
            Transition::new(ease).easing(Easing::EaseOut),
            window,
            cx,
        );
        let thumb_color: Hsla = transition(
            ElementId::NamedChild(id.clone().into(), "thumb-color".into()),
            if checked {
                theme::BASE.into()
            } else {
                theme::SECONDARY.into()
            },
            Transition::new(ease).easing(Easing::EaseOut),
            window,
            cx,
        );
        let thumb_offset: Pixels = transition(
            ElementId::NamedChild(id.clone().into(), "thumb-offset".into()),
            px(if checked { THUMB_TRAVEL } else { 0.0 }),
            Transition::new(ease).easing(Easing::EaseOut),
            window,
            cx,
        );

        let thumb = div()
            .absolute()
            .top(px(THUMB_INSET))
            .left(px(THUMB_INSET) + thumb_offset)
            .flex()
            .items_center()
            .justify_center()
            .size(px(THUMB_SIZE))
            .rounded_full()
            .bg(thumb_color);
        let thumb = match icon {
            Some(icon) => thumb.child(icon),
            None => thumb,
        };

        let track = div()
            .relative()
            .w(px(TRACK_WIDTH))
            .h(px(TRACK_HEIGHT))
            .flex_shrink_0()
            .rounded_full()
            .bg(track_color)
            .child(thumb);

        let mut switch = div()
            .id(id)
            .focusable()
            .tab_stop(true)
            .focus_visible(|style| style.shadow(focus_shadow()))
            .cursor(CursorStyle::PointingHand)
            .child(track);

        if let Some(handler) = on_change {
            let requested = !checked;
            switch = switch
                .on_click({
                    let handler = handler.clone();
                    move |_, window, cx| {
                        cx.stop_propagation();
                        handler(requested, window, cx);
                    }
                })
                .on_key_down(move |event, window, cx| {
                    let toggles = !event.is_held
                        && event.keystroke.modifiers == gpui::Modifiers::default()
                        && matches!(event.keystroke.key.as_str(), "space" | "enter");
                    if toggles {
                        cx.stop_propagation();
                        handler(requested, window, cx);
                    }
                });
        }

        if let Some((label, position)) = tooltip {
            with_tooltip(switch, label, position, None, cx)
        } else {
            switch
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn the_thumb_rests_inside_the_track_at_both_ends() {
        assert_close(
            THUMB_INSET + THUMB_SIZE + THUMB_TRAVEL,
            TRACK_WIDTH - THUMB_INSET,
        );
    }

    #[test]
    fn the_thumb_fits_the_track_height() {
        assert_close(THUMB_SIZE, 16.0);
    }
}
