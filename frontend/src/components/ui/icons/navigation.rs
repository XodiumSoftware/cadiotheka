//! Navigation chevrons.

use crate::components::ui::icon::Icon;

/// Left chevron.
pub(crate) fn chevron_left() -> Icon {
    Icon::new(
        "chevron-left",
        r#"
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <polyline points="15 18 9 12 15 6" />
        </svg>
        "#,
    )
}

/// Right chevron.
pub(crate) fn chevron_right() -> Icon {
    Icon::new(
        "chevron-right",
        r#"
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <polyline points="9 18 15 12 9 6" />
        </svg>
        "#,
    )
}
