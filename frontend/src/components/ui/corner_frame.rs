//! Decorative box-drawing corner glyphs around content.

use gpui::{
    AnyElement, Div, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Stateful, Styled, div, px,
};

use crate::theme;

/// The four square corner glyphs in top-left, top-right, bottom-left,
/// bottom-right order.
const GLYPHS: [&str; 4] = ["┌", "┐", "└", "┘"];

/// Distance a corner glyph sits above or below the content box, in pixels.
const CORNER_OFFSET: f32 = 8.0;

/// Size of a corner glyph, in pixels.
const CORNER_SIZE: f32 = 14.0;

/// Content wrapped in decorative corner glyphs.
///
/// The glyphs are absolutely positioned against the content box, hanging just
/// outside it by default, so the frame is relative and the content fills the
/// space between them. [`inset`](Self::inset) pulls them inside instead.
pub(crate) struct CornerFrame {
    /// Element id the frame and its glyphs are keyed to.
    id: ElementId,
    /// Draws the glyphs solid black rather than in the translucent highlight.
    black: bool,
    /// Distance from the frame edge to each glyph, in pixels.
    ///
    /// Negative values hang the glyphs outside the box, which is the default.
    /// The same value is used on both axes, so the corners stay square.
    inset: f32,
    /// Whether the frame fills the space its parent offers instead of hugging
    /// its content.
    fill: bool,
    /// Content placed inside the frame.
    content: Option<AnyElement>,
}

impl CornerFrame {
    /// Starts a square-cornered frame with the given id.
    pub(crate) fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            black: false,
            inset: -CORNER_OFFSET,
            fill: false,
            content: None,
        }
    }

    /// Draws the glyphs solid black rather than in the translucent highlight.
    pub(crate) fn black(mut self) -> Self {
        self.black = true;
        self
    }

    /// Pulls the glyphs `inset` pixels inside the frame edges.
    pub(crate) fn inset(mut self, inset: f32) -> Self {
        self.inset = inset;
        self
    }

    /// Makes the frame fill the space its parent offers.
    pub(crate) fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// Sets the content placed inside the frame.
    pub(crate) fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// Builds the framed element.
    fn build(self) -> Stateful<Div> {
        let color = if self.black {
            theme::BLACK
        } else {
            theme::PRIMARY.opacity(0.4)
        };
        let [top_left, top_right, bottom_left, bottom_right] = GLYPHS;
        let id = self.id;
        let inset = px(self.inset);

        let mut frame = div().id(id.clone()).relative();
        if self.fill {
            frame = frame.size_full();
        }

        frame
            .child(glyph(&id, "tl", top_left, color).top(inset).left(inset))
            .child(glyph(&id, "tr", top_right, color).top(inset).right(inset))
            .child(
                glyph(&id, "bl", bottom_left, color)
                    .bottom(inset)
                    .left(inset),
            )
            .child(
                glyph(&id, "br", bottom_right, color)
                    .bottom(inset)
                    .right(inset),
            )
            .children(self.content)
    }
}

/// Builds one corner glyph, positioned absolutely by the caller.
fn glyph(
    id: &ElementId,
    suffix: &'static str,
    text: &'static str,
    color: gpui::Rgba,
) -> Stateful<Div> {
    div()
        .id(ElementId::NamedChild(id.clone().into(), suffix.into()))
        .absolute()
        .font_family("Lilex")
        .font_weight(FontWeight::BOLD)
        .text_size(px(CORNER_SIZE))
        .line_height(px(CORNER_SIZE))
        .text_color(color)
        .child(text)
}

impl IntoElement for CornerFrame {
    type Element = Stateful<Div>;

    fn into_element(self) -> Self::Element {
        self.build()
    }
}
