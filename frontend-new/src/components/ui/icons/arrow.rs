//! Arrow icons.

use crate::components::ui::icon::Icon;

/// Down arrow.
pub(crate) fn arrow_down() -> Icon {
    Icon::new(
        "arrow-down",
        r#"
        <svg viewBox="0 0 256 256" fill="currentColor">
            <path d="M213.66,101.66l-80,80a8,8,0,0,1-11.32,0l-80-80A8,8,0,0,1,53.66,90.34L128,164.69l74.34-74.35a8,8,0,0,1,11.32,11.32Z"/>
        </svg>
        "#,
    )
}

/// Down arrow that turns once every `period`, for the loading state.
pub(crate) fn arrow_down_spinning(period: std::time::Duration) -> Icon {
    Icon::spinning(
        "arrow-down-spin",
        r#"
        <svg viewBox="0 0 256 256" fill="currentColor">
            <path d="M213.66,101.66l-80,80a8,8,0,0,1-11.32,0l-80-80A8,8,0,0,1,53.66,90.34L128,164.69l74.34-74.35a8,8,0,0,1,11.32,11.32Z"/>
        </svg>
        "#,
        period,
    )
}

/// Down-left arrow.
pub(crate) fn arrow_down_left() -> Icon {
    Icon::new(
        "arrow-down-left",
        r#"
        <svg viewBox="0 0 256 256" fill="currentColor">
            <path d="M197.66,69.66,83.31,184H168a8,8,0,0,1,0,16H64a8,8,0,0,1-8-8V88a8,8,0,0,1,16,0v84.69L186.34,58.34a8,8,0,0,1,11.32,11.32Z"/>
        </svg>
        "#,
    )
}

/// Down-right arrow.
pub(crate) fn arrow_down_right() -> Icon {
    Icon::new(
        "arrow-down-right",
        r#"
        <svg viewBox="0 0 256 256" fill="currentColor">
            <path d="M200,88V192a8,8,0,0,1-8,8H88a8,8,0,0,1,0-16h84.69L58.34,69.66A8,8,0,0,1,69.66,58.34L184,172.69V88a8,8,0,0,1,16,0Z"/>
        </svg>
        "#,
    )
}

/// Left arrow.
pub(crate) fn arrow_left() -> Icon {
    Icon::new(
        "arrow-left",
        r#"
        <svg viewBox="0 0 256 256" fill="currentColor">
            <path d="M165.66,202.34a8,8,0,0,1-11.32,11.32l-80-80a8,8,0,0,1,0-11.32l80-80a8,8,0,0,1,11.32,11.32L91.31,128Z"/>
        </svg>
        "#,
    )
}

/// Right arrow.
pub(crate) fn arrow_right() -> Icon {
    Icon::new(
        "arrow-right",
        r#"
        <svg viewBox="0 0 256 256" fill="currentColor">
            <path d="M181.66,133.66l-80,80a8,8,0,0,1-11.32-11.32L164.69,128,90.34,53.66a8,8,0,0,1,11.32-11.32l80,80A8,8,0,0,1,181.66,133.66Z"/>
        </svg>
        "#,
    )
}

/// Up arrow.
pub(crate) fn arrow_up() -> Icon {
    Icon::new(
        "arrow-up",
        r#"
        <svg viewBox="0 0 256 256" fill="currentColor">
            <path d="M213.66,165.66a8,8,0,0,1-11.32,0L128,91.31,53.66,165.66a8,8,0,0,1-11.32-11.32l80-80a8,8,0,0,1,11.32,0l80,80A8,8,0,0,1,213.66,165.66Z"/>
        </svg>
        "#,
    )
}

/// Up-left arrow.
pub(crate) fn arrow_up_left() -> Icon {
    Icon::new(
        "arrow-up-left",
        r#"
        <svg viewBox="0 0 256 256" fill="currentColor">
            <path d="M197.66,197.66a8,8,0,0,1-11.32,0L72,83.31V168a8,8,0,0,1-16,0V64a8,8,0,0,1,8-8H168a8,8,0,0,1,0,16H83.31L197.66,186.34A8,8,0,0,1,197.66,197.66Z"/>
        </svg>
        "#,
    )
}

/// Up-right arrow.
pub(crate) fn arrow_up_right() -> Icon {
    Icon::new(
        "arrow-up-right",
        r#"
        <svg viewBox="0 0 256 256" fill="currentColor">
            <path d="M200,64V168a8,8,0,0,1-16,0V83.31L69.66,197.66a8,8,0,0,1-11.32-11.32L172.69,72H88a8,8,0,0,1,0-16H192A8,8,0,0,1,200,64Z"/>
        </svg>
        "#,
    )
}
