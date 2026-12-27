//! Inline links that ease toward a highlight while hovered.

use gpui::{
    App, CursorStyle, Div, ElementId, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::components::ui::icon::Icon;
use crate::hover::eased_hover_color;
use crate::theme;

/// What a link shows in place of a text label.
enum LinkBody {
    /// An uppercase text label.
    Text(&'static str),
    /// An icon rendered at a fixed width.
    Icon(fn() -> Icon, f32),
}

/// A footer link that eases toward the highlight colour while hovered.
pub(crate) struct Link {
    /// Element id the link and its hover state are keyed to.
    id: ElementId,
    /// Destination URL opened on click.
    href: &'static str,
    /// Whether the link shows a text label or an icon.
    body: LinkBody,
}

impl Link {
    /// Starts a text link with the given id and destination.
    pub(crate) fn new(id: impl Into<ElementId>, href: &'static str, label: &'static str) -> Self {
        Self {
            id: id.into(),
            href,
            body: LinkBody::Text(label),
        }
    }

    /// Starts an icon link with the given id and destination.
    pub(crate) fn icon(
        id: impl Into<ElementId>,
        href: &'static str,
        icon: fn() -> Icon,
        width: f32,
    ) -> Self {
        Self {
            id: id.into(),
            href,
            body: LinkBody::Icon(icon, width),
        }
    }

    /// Builds the link, wiring its click, cursor and eased hover tint.
    pub(crate) fn build(self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let id = self.id;
        let hovered = window.use_keyed_state(
            ElementId::NamedChild(id.clone().into(), "hovered".into()),
            cx,
            |_, _| false,
        );
        let is_hovered = *hovered.read(cx);

        let row = div()
            .id(id.clone())
            .flex()
            .items_center()
            .gap(px(8.0))
            .cursor(CursorStyle::PointingHand)
            .on_click(move |_, _, cx| cx.open_url(self.href))
            .on_hover({
                let hovered = hovered.clone();
                move |state, _, cx| {
                    hovered.update(cx, |flag, cx| {
                        *flag = *state;
                        cx.notify();
                    });
                }
            });

        let body = match self.body {
            LinkBody::Text(label) => {
                let color = eased_hover_color(
                    ElementId::NamedChild(id.clone().into(), "tint".into()),
                    is_hovered,
                    theme::TERTIARY.into(),
                    theme::PRIMARY.into(),
                    window,
                    cx,
                );
                div()
                    .underline()
                    .text_color(color)
                    .child(label)
                    .into_any_element()
            }
            LinkBody::Icon(icon, width) => icon()
                .size(px(width))
                .on_hover_color(
                    ElementId::NamedChild(id.clone().into(), "tint".into()),
                    is_hovered,
                    theme::TERTIARY.into(),
                    theme::PRIMARY.into(),
                    window,
                    cx,
                )
                .flex_shrink_0()
                .into_any_element(),
        };

        row.child(div().opacity(0.5).child("·")).child(body)
    }
}
