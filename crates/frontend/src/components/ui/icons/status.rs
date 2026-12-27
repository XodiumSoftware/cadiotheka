//! Status icons for transient states.

use crate::components::ui::icon::Icon;

/// Spinning loader arc, shown while a request is in flight.
///
/// From Lucide Icons (ISC licence), the `loader-circle` glyph.
pub(crate) fn loader(period: std::time::Duration) -> Icon {
    Icon::spinning(
        "loader",
        r#"
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <path d="M21 12a9 9 0 1 1-6.219-8.56" />
        </svg>
        "#,
        period,
    )
}
