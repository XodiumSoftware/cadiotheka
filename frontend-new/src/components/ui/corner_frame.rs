//! Decorative box-drawing corner glyphs around content.

use gpui::{
    AnyElement, Div, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Stateful, Styled, div, px,
};

use crate::theme;

/// Glyph family drawn in the corners.
#[derive(Clone, Copy)]
pub(crate) enum Corners {
    /// Angle brackets, the default.
    Angle,
    /// Square box-drawing corners.
    Square,
    /// Rounded box-drawing corners.
    Curly,
}

impl Corners {
    /// The four glyphs in top-left, top-right, bottom-left, bottom-right order.
    fn glyphs(self) -> [&'static str; 4] {
        match self {
            Self::Angle => ["⟨", "⟩", "⟨", "⟩"],
            Self::Square => ["┌", "┐", "└", "┘"],
            Self::Curly => ["╭", "╮", "╰", "╯"],
        }
    }
}

/// Distance a corner glyph sits above or below the content box, in pixels.
const CORNER_OFFSET: f32 = 8.0;

/// Horizontal nudge that pulls a glyph onto the frame edge, in pixels.
const CORNER_NUDGE: f32 = 4.0;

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
    /// Glyph family drawn in the corners.
    corners: Corners,
    /// Draws the glyphs solid black rather than in the translucent highlight.
    black: bool,
    /// Distance from the frame edge to each glyph, measured inwards.
    ///
    /// Negative values hang the glyphs outside the box, which is the default.
    inset: f32,
    /// Content placed inside the frame.
    content: Option<AnyElement>,
}

impl CornerFrame {
    /// Starts an angle-bracket frame with the given id.
    pub(crate) fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            corners: Corners::Angle,
            black: false,
            inset: -CORNER_OFFSET,
            content: None,
        }
    }

    /// Sets the glyph family drawn in the corners.
    pub(crate) fn corners(mut self, corners: Corners) -> Self {
        self.corners = corners;
        self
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
        let [top_left, top_right, bottom_left, bottom_right] = self.corners.glyphs();
        let id = self.id;
        let inset = px(self.inset);
        let nudge = px(CORNER_NUDGE);

        div()
            .id(id.clone())
            .relative()
            .child(
                glyph(&id, "tl", top_left, color)
                    .top(inset)
                    .left(inset - nudge),
            )
            .child(
                glyph(&id, "tr", top_right, color)
                    .top(inset)
                    .right(inset - nudge),
            )
            .child(
                glyph(&id, "bl", bottom_left, color)
                    .bottom(inset)
                    .left(inset - nudge),
            )
            .child(
                glyph(&id, "br", bottom_right, color)
                    .bottom(inset)
                    .right(inset - nudge),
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
