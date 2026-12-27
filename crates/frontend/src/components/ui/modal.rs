//! Base modal dialog: a dimmed backdrop with a centred, framed box.
//!
//! The Leptos build leaned on the native `<dialog>` element for `Esc`, focus
//! trapping, and scroll locking. None of that is free here, so this shell
//! covers the visual and pointer half — a full-window scrim, a centred box with
//! a [`CornerFrame`] and the same square styling as a card, and a backdrop click
//! that closes. Dismissing with `Esc` and the per-modal content land with the
//! concrete modals.
//!
//! The builder mirrors [`Button`](super::button::Button) and
//! [`CornerFrame`](super::corner_frame::CornerFrame): start with
//! [`Modal::new`], chain the setters, and drop it into an overlay slot.

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement,
    Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::{components::ui::corner_frame::CornerFrame, theme};

/// Handler run when the backdrop is clicked to dismiss the modal.
///
/// Concrete modals accept the same shape so the host decides what closing
/// means — usually clearing `store.modals`.
pub(crate) type CloseHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Width of the modal box's inner padding, in pixels.
const BODY_PADDING: f32 = 24.0;

/// Padding between the box's outer frame and its filled interior, in pixels.
const FRAME_PADDING: f32 = 8.0;

/// Distance the corner glyphs sit inside the box's border, in pixels.
const CORNER_INSET: f32 = 7.0;

/// Opacity of the scrim dimming the page behind the modal.
const BACKDROP_OPACITY: f32 = 0.6;

/// A reusable modal dialog.
pub(crate) struct Modal {
    /// Element id the modal and its parts are keyed to.
    id: ElementId,
    /// Maximum width the box may grow to, in pixels.
    max_width: f32,
    /// Maximum height the box may grow to, in pixels.
    max_height: f32,
    /// Whether the box fills the backdrop instead of hugging its content.
    fill: bool,
    /// Gap kept between a filling box and the window edges, in pixels.
    edge_gap: f32,
    /// Draws the box's frame dashed, marking an unpublished draft.
    dashed: bool,
    /// Handler run when the backdrop is clicked.
    on_close: Option<CloseHandler>,
    /// Content placed inside the framed box.
    content: Option<AnyElement>,
}

impl Modal {
    /// Starts a modal with the given id and a sensible default box size.
    pub(crate) fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            max_width: 512.0,
            max_height: 640.0,
            fill: false,
            edge_gap: 0.0,
            dashed: false,
            on_close: None,
            content: None,
        }
    }

    /// Sets the maximum width the box may grow to, in pixels.
    pub(crate) fn max_width(mut self, width: f32) -> Self {
        self.max_width = width;
        self
    }

    /// Sets the maximum height the box may grow to, in pixels.
    pub(crate) fn max_height(mut self, height: f32) -> Self {
        self.max_height = height;
        self
    }

    /// Makes the box fill the window, leaving `gap` pixels on every edge.
    ///
    /// The filling box always takes the space the window offers and shrinks
    /// with it, ignoring the maximum size set by [`max_width`](Self::max_width).
    pub(crate) fn fill(mut self, gap: f32) -> Self {
        self.fill = true;
        self.edge_gap = gap;
        self
    }

    /// Draws the box's frame dashed, matching a draft card in the grid.
    pub(crate) fn dashed(mut self, dashed: bool) -> Self {
        self.dashed = dashed;
        self
    }

    /// Sets the handler run when the backdrop is clicked to dismiss the modal.
    pub(crate) fn on_close(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close = Some(Box::new(handler));
        self
    }

    /// Sets the content placed inside the framed box.
    pub(crate) fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// Builds the scrim, backdrop, and framed box.
    fn build(self) -> Stateful<gpui::Div> {
        let id = self.id;

        let mut backdrop = div()
            .id(ElementId::NamedChild(id.clone().into(), "backdrop".into()))
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .bg(theme::BLACK.opacity(BACKDROP_OPACITY));

        if self.fill {
            backdrop = backdrop.p(px(self.edge_gap));
        }

        if let Some(handler) = self.on_close {
            backdrop = backdrop.on_click(handler);
        }

        let mut box_inner = div()
            .id(ElementId::NamedChild(id.clone().into(), "box".into()))
            .flex()
            .flex_col()
            .p(px(FRAME_PADDING))
            .bg(theme::BASE)
            .border_2()
            .border_color(theme::PRIMARY)
            .when(self.dashed, Styled::border_dashed)
            .on_click(|_, _, cx| cx.stop_propagation());

        let mut content = div().flex().flex_col().p(px(BODY_PADDING));
        let mut frame = CornerFrame::new(ElementId::NamedChild(id.clone().into(), "frame".into()))
            .inset(CORNER_INSET);

        if self.fill {
            box_inner = box_inner.size_full();
            content = content.size_full();
            frame = frame.fill();
        } else {
            box_inner = box_inner
                .w_full()
                .max_w(px(self.max_width))
                .max_h(px(self.max_height));
        }

        backdrop.child(box_inner.child(frame.content(content.children(self.content))))
    }
}

impl IntoElement for Modal {
    type Element = Stateful<gpui::Div>;

    fn into_element(self) -> Self::Element {
        self.build()
    }
}
