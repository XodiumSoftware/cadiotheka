//! Square-shouldered buttons that lift off their shadow.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, BoxShadow, ClickEvent, CursorStyle, Div, ElementId, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Stateful, StatefulInteractiveElement, Styled,
    Window, div, hsla, px,
};
use gpui_base::ElementExt;

use crate::components::ui::tooltip::{Position, TooltipGlobal};
use crate::theme;

/// Handler run when the button is clicked.
type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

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

    /// Builds the button element.
    fn build(self) -> Stateful<Div> {
        let button = div()
            .id(self.id)
            .cursor(CursorStyle::PointingHand)
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(8.0))
            .flex_col()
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
            Some(icon) => button.child(icon),
            None => button,
        };

        let button = match self.label {
            Some(label) => button.child(label),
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

            trigger.on_hover(move |hovered, _, cx| {
                let Some(slot) = cx
                    .try_global::<TooltipGlobal>()
                    .map(|global| global.0.clone())
                else {
                    return;
                };
                slot.update(cx, |slot, cx| {
                    slot.hovered = *hovered;
                    if *hovered {
                        slot.label = Some(label.clone());
                        slot.bounds = trigger_bounds.get();
                        slot.position = position;
                    }
                    cx.notify();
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
