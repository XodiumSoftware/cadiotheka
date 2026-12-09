//! Small helpers shared across the UI.

/// The favorite count a chip previews while hovered.
///
/// Hovering shows what a click would leave behind: a favorited project would
/// lose one, and an unfavorited one would gain one. The real count is used at
/// rest, and a removal never dips below zero.
pub(crate) fn preview_favorite_count(count: u64, favorited: bool, hovered: bool) -> u64 {
    match (favorited, hovered) {
        (true, true) => count.saturating_sub(1),
        (false, true) => count.saturating_add(1),
        _ => count,
    }
}
