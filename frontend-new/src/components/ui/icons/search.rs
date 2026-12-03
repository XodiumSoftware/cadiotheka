//! Search magnifier icon.

use gpui::{InteractiveElement, Stateful, Svg, svg};

/// Search magnifier icon.
pub(crate) fn search() -> Stateful<Svg> {
    svg().data(RAW.as_bytes()).id(ID)
}

/// Element id the icon is registered under.
pub(crate) const ID: &str = "search";

#[allow(clippy::needless_raw_string_hashes)]
const RAW: &str = r###"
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
"###;
