//! Search magnifier icon.

use crate::components::ui::icon::Icon;

/// Search magnifier icon.
pub(crate) fn search() -> Icon {
    Icon::new(
        "search",
        r#"
    <svg
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
        xmlns="http://www.w3.org/2000/svg"
    >
        <circle cx="11" cy="11" r="8" />
        <path d="m21 21-4.3-4.3" />
    </svg>
"#,
    )
}
