//! Square-shouldered buttons that lift off their shadow.

use gpui::{
    App, BoxShadow, ClickEvent, Div, ElementId, FontWeight, InteractiveElement, ParentElement,
    Stateful, StatefulInteractiveElement, Styled, Window, div, hsla, px,
};

use crate::theme;

/// Handler run when the button is clicked.
type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A square-shouldered button.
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
            .shadow(vec![BoxShadow::new(
                px(4.0),
                px(4.0),
                hsla(0.0, 0.0, 0.0, 0.8),
            )])
            .child(self.label);

        if let Some(handler) = self.on_click {
            element.on_click(handler)
        } else {
            element
        }
    }
}
