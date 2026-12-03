//! Site footer: the closing band of the sheet.

use gpui::{App, Div, InteractiveElement, ParentElement, Styled, Window, div, px};

use crate::components::ui::effects::hover_color::{HoverTint, hover_color};
use crate::components::ui::effects::tint_transition::icon_tint;
use crate::components::ui::icon::sized_icon;
use crate::components::ui::icons::{buy_me_a_coffee::buy_me_a_coffee, github::github};
use crate::components::ui::navigation::{link_cursor, navigate};

use crate::theme;

/// A single text link in the footer.
struct FooterLink {
    /// Destination URL.
    href: &'static str,
    /// Uppercase label displayed in the footer.
    label: &'static str,
}

/// A footer entry rendered as an icon instead of a text label.
struct FooterIconLink {
    /// Destination URL.
    href: &'static str,
    /// Renders the link's icon at a given width and colour.
    icon: fn(f32, gpui::Rgba) -> gpui::Stateful<gpui::Svg>,
    /// Width to render at, chosen so every icon has the same height.
    ///
    /// `Svg` renders at a width and keeps the payload's aspect ratio, so icons with
    /// different proportions need different widths to line up.
    width: f32,
}

/// Footer links, in reading order.
const FOOTER_LINKS: &[FooterLink] = &[
    FooterLink {
        href: "https://github.com/XodiumSoftware",
        label: "ABOUT",
    },
    FooterLink {
        href: "https://www.gnu.org/licenses/agpl-3.0.html",
        label: "LICENSING",
    },
    FooterLink {
        href: "mailto:info@xodium.org",
        label: "CONTACT",
    },
    FooterLink {
        href: "https://github.com/orgs/XodiumSoftware/people",
        label: "TEAM",
    },
];

/// Icon-only links closing the footer.
const FOOTER_ICON_LINKS: &[FooterIconLink] = &[
    FooterIconLink {
        href: "https://github.com/XodiumSoftware/cadiotheka",
        icon: github,
        width: 12.9,
    },
    FooterIconLink {
        href: "https://buymeacoffee.com/illyrius",
        icon: buy_me_a_coffee,
        width: 9.2,
    },
];

/// Font size of a footer label.
const LABEL_SIZE: f32 = 10.4;

/// Blueprint footer: the site's closing line of links.
///
/// It grows to fill whatever height the bands above leave, so the sheet's side rules
/// always run to the bottom of the viewport on a short page.
pub(crate) fn footer(window: &mut Window, cx: &mut App) -> Div {
    div()
        .flex()
        .flex_1()
        .flex_wrap()
        .items_center()
        .content_center()
        .justify_center()
        .gap(px(8.0))
        .py(px(24.0))
        .text_size(px(LABEL_SIZE))
        .text_color(theme::TERTIARY)
        .child("CADIOTHEKA™")
        .children(FOOTER_LINKS.iter().map(|link| {
            let row = navigate(
                div().id(link.label).flex().items_center().gap(px(8.0)),
                link.href,
            );

            let hover = hover_color(
                format!("footer-link-{}", link.label),
                row,
                link_cursor(true),
                HoverTint::none(),
                HoverTint::none(),
                window,
                cx,
            );

            let (color, _) = icon_tint(
                format!("footer-link-tint-{}", link.label),
                hover.hovered,
                theme::TERTIARY.into(),
                1.0,
                theme::PRIMARY.into(),
                window,
                cx,
            );

            hover
                .region
                .child(div().opacity(0.5).child("·"))
                .child(div().underline().text_color(color).child(link.label))
        }))
        .children(FOOTER_ICON_LINKS.iter().enumerate().map(|(index, link)| {
            let row = navigate(
                div()
                    .id(("footer-icon", index))
                    .flex()
                    .items_center()
                    .gap(px(8.0)),
                link.href,
            );

            let hover = hover_color(
                format!("footer-icon-{index}"),
                row,
                link_cursor(true),
                HoverTint::none(),
                HoverTint::none(),
                window,
                cx,
            );

            let icon = sized_icon((link.icon)(link.width, theme::TERTIARY), link.width);
            let (color, opacity) = icon_tint(
                format!("footer-icon-tint-{index}"),
                hover.hovered,
                theme::TERTIARY.into(),
                1.0,
                theme::PRIMARY.into(),
                window,
                cx,
            );

            hover
                .region
                .child(div().opacity(0.5).child("·"))
                .child(icon.text_color(color).opacity(opacity))
        }))
}
