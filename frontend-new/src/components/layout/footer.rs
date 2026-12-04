//! Site footer: the closing band of the sheet.

use gpui::{App, Div, ParentElement, Styled, Window, div, px};

use crate::components::ui::icon::Icon;
use crate::components::ui::icons::{buy_me_a_coffee::buy_me_a_coffee, github::github};
use crate::components::ui::link::Link;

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
    /// Renders the link's icon.
    icon: fn() -> Icon,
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
/// It takes its natural height and never shrinks, so it stays pinned to the
/// bottom of the viewport while the hero above it scrolls.
pub(crate) fn footer(window: &mut Window, cx: &mut App) -> Div {
    div()
        .flex()
        .w_full()
        .flex_shrink_0()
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
            Link::new(format!("footer-link-{}", link.label), link.href, link.label)
                .build(window, cx)
        }))
        .children(FOOTER_ICON_LINKS.iter().enumerate().map(|(index, link)| {
            Link::icon(("footer-icon", index), link.href, link.icon, link.width).build(window, cx)
        }))
}
