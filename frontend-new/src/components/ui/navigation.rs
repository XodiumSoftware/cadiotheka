//! Clickable regions that open a URL on click.

use gpui::{CursorStyle, Div, Stateful, StatefulInteractiveElement};

/// The cursor a region shows while it links somewhere.
pub(crate) fn link_cursor(links: bool) -> Option<CursorStyle> {
    links.then_some(CursorStyle::PointingHand)
}

/// Opens `href` when `region` is clicked.
///
/// `href` is `'static` because the handler must outlive the frame it is built in.
/// Set the pointer cursor from [`link_cursor`] as well, so the region reads as a link
/// before it is clicked.
pub(crate) fn navigate(region: Stateful<Div>, href: &'static str) -> Stateful<Div> {
    region.on_click(move |_, _, cx| cx.open_url(href))
}
