//! Square-shouldered buttons that lift off their shadow.

use gpui::{
    App, BoxShadow, ClickEvent, Div, ElementId, FontWeight, InteractiveElement, ParentElement,
    Stateful, StatefulInteractiveElement, Styled, Window, div, hsla, px,
};

use crate::theme;

/// Handler run when the button is clicked.
type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Offset of a button's resting shadow, in pixels.
const LIFT_REST: f32 = 4.0;

/// Offset of a button's hovered shadow, in pixels.
const LIFT_HOVER: f32 = 6.0;

/// A square-shouldered button that lifts off its shadow while hovered.
pub(crate) struct Button {
    /// Element id the button and its hover state are keyed to.
    id: ElementId,
    /// Text printed inside the button.
    label: String,
    /// Handler run when the button is clicked.
    on_click: Option<ClickHandler>,
}

impl Button {
    /// Starts a button with the given id.
    pub(crate) fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: String::new(),
            on_click: None,
        }
    }

    /// Sets the text printed inside the button.
    pub(crate) fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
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

    /// Builds the button element.
    pub(crate) fn build(self) -> Stateful<Div> {
        let element = div()
            .id(self.id)
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(6.0))
            .rounded_none()
            .bg(theme::PRIMARY)
            .text_color(theme::BASE)
            .text_size(px(12.0))
            .font_weight(FontWeight::BOLD)
            .shadow(lift_shadow(LIFT_REST))
            .hover(|style| style.shadow(lift_shadow(LIFT_HOVER)))
            .child(self.label);

        if let Some(handler) = self.on_click {
            element.on_click(handler)
        } else {
            element
        }
    }
}

/// The offset shadow the lift effect casts.
fn lift_shadow(offset: f32) -> Vec<BoxShadow> {
    vec![BoxShadow::new(
        px(offset),
        px(offset),
        hsla(0.0, 0.0, 0.0, 0.8),
    )]
}
