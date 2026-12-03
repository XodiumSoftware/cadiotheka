//! Square-shouldered buttons that lift off their shadow.

use gpui::{
    AnyElement, App, BoxShadow, ClickEvent, Div, ElementId, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Stateful, StatefulInteractiveElement, Styled, Window, div, hsla,
    px,
};

use crate::components::ui::tooltip::Tooltip;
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
    tooltip: Option<String>,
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

    /// Sets the text shown in a tooltip beside the button.
    pub(crate) fn tooltip(mut self, label: impl Into<String>) -> Self {
        self.tooltip = Some(label.into());
        self
    }

    /// Builds the button element.
    fn build(self) -> Stateful<Div> {
        let id = self.id.clone();
        let button = div()
            .id(self.id)
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(6.0))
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

        let tooltip = self.tooltip.map(|label| {
            let tooltip_id = ElementId::NamedChild(id.clone().into(), "tooltip".into());
            Tooltip::new(tooltip_id).label(label).build()
        });

        div()
            .id(ElementId::NamedChild(id.into(), "wrapper".into()))
            .relative()
            .child(button)
            .children(tooltip)
    }
}

impl IntoElement for Button {
    type Element = Stateful<Div>;

    fn into_element(self) -> Self::Element {
        self.build()
    }
}
