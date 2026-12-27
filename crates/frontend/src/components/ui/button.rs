//! Square-shouldered buttons that lift off their shadow.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, BoxShadow, ClickEvent, CursorStyle, Div, ElementId, FontWeight,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, Window, div, hsla, px,
};
use gpui_base::ElementExt;

use crate::components::shortcuts::{self, ShortcutHandler};
use crate::components::ui::kbd::{self, Kbd, Key, KeyCombo};
use crate::components::ui::tooltip::{Position, dismiss_tooltip, report_hover};
use crate::theme;

/// Handler run when the button is clicked.
type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Shadow drawn while the button is keyboard-focused: the resting hard shadow
/// plus a light ring outside the bounds, so focusing never shifts layout.
fn focus_shadow() -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(4.0), px(4.0), hsla(0.0, 0.0, 0.0, 0.8)),
        BoxShadow::new(px(0.0), px(0.0), theme::SECONDARY.into()).spread_radius(px(2.0)),
    ]
}

/// A square-shouldered button.
pub(crate) struct Button {
    /// Element id the button and its hover state are keyed to.
    id: ElementId,
    /// Text printed inside the button.
    label: Option<String>,
    /// Icon drawn above the label.
    icon: Option<AnyElement>,
    /// Handler run when the button is clicked.
    on_click: Option<ClickHandler>,
    /// Text shown in a tooltip beside the button.
    tooltip: Option<(String, Position)>,
    /// Shortcut that both renders a keycap and triggers the button's action.
    shortcut: Option<Shortcut>,
}

/// A button's shortcut: the keys, drawn as a keycap and reported for dispatch.
struct Shortcut {
    /// Keys that fire the button's action.
    combo: KeyCombo,
    /// Action run when the keys are pressed.
    handler: ShortcutHandler,
}

impl Button {
    /// Starts a button with the given id.
    pub(crate) fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            icon: None,
            on_click: None,
            tooltip: None,
            shortcut: None,
        }
    }

    /// Sets the text printed inside the button.
    pub(crate) fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Sets the icon drawn above the label.
    pub(crate) fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }

    /// Sets the handler run when the button is clicked.
    pub(crate) fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    /// Sets the text shown in a tooltip, placed at `position`.
    pub(crate) fn tooltip(mut self, label: impl Into<String>, position: Position) -> Self {
        self.tooltip = Some((label.into(), position));
        self
    }

    /// Gives the button a keyboard shortcut, drawn as a keycap and triggered
    /// by the same keys.
    ///
    /// The list is the single source of truth: `&[Key::ALT, Key::char('s')]`
    /// renders the keycap `Alt + S` and fires `handler` when those keys are
    /// pressed. There is no separate registration to keep in step.
    pub(crate) fn on_action(
        mut self,
        keys: &[Key],
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.shortcut = Some(Shortcut {
            combo: KeyCombo::new(keys),
            handler: Rc::new(handler),
        });
        self
    }

    /// Builds the button element.
    pub(crate) fn build(self) -> Stateful<Div> {
        let id = self.id;
        let button = div()
            .id(id.clone())
            .focusable()
            .tab_stop(true)
            .focus_visible(|style| style.shadow(focus_shadow()))
            .cursor(CursorStyle::PointingHand)
            .flex()
            .flex_row()
            .flex_nowrap()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(8.0))
            .rounded_none()
            .bg(theme::PRIMARY)
            .text_color(theme::BASE)
            .text_size(px(12.0))
            .font_weight(FontWeight::BOLD)
            .shadow(vec![BoxShadow::new(
                px(4.0),
                px(4.0),
                hsla(0.0, 0.0, 0.0, 0.8),
            )]);

        let button = match self.icon {
            Some(icon) => button.child(div().flex().items_center().h(px(kbd::HEIGHT)).child(icon)),
            None => button,
        };

        let button = match self.label {
            Some(label) => button.child(label),
            None => button,
        };

        let button = match self.shortcut {
            Some(Shortcut { combo, handler }) => {
                shortcuts::report(combo.clone(), handler);
                button.child(Kbd::combo(
                    ElementId::NamedChild(id.clone().into(), "kbd".into()),
                    &combo,
                ))
            }
            None => button,
        };

        let button = if let Some(handler) = self.on_click {
            button.on_click(handler)
        } else {
            button
        };

        if let Some((label, position)) = self.tooltip {
            let trigger_bounds = Rc::new(Cell::new(None::<gpui::Bounds<gpui::Pixels>>));
            let bounds_writer = trigger_bounds.clone();
            let trigger = button.on_prepaint(move |rect, _, _| {
                bounds_writer.set(Some(rect));
            });

            trigger
                .on_mouse_down(MouseButton::Left, |_, _, cx| dismiss_tooltip(cx))
                .on_hover(move |hovered, _, cx| {
                    report_hover(cx, *hovered, || {
                        (label.clone(), trigger_bounds.get(), position)
                    });
                })
        } else {
            button
        }
    }
}

impl IntoElement for Button {
    type Element = Stateful<Div>;

    fn into_element(self) -> Self::Element {
        self.build()
    }
}
