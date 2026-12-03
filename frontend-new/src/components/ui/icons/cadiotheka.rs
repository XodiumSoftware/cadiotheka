//! Cadiotheka mark.

use gpui::{Hsla, InteractiveElement, Stateful, Styled, Svg, px, svg};

/// Cadiotheka mark.
pub(crate) fn cadiotheka(size: f32, color: impl Into<Hsla>) -> Stateful<Svg> {
    svg()
        .data(RAW.as_bytes())
        .size(px(size))
        .text_color(color)
        .id(ID)
}

/// Element id the mark is registered under.
pub(crate) const ID: &str = "cadiotheka";

#[allow(clippy::needless_raw_string_hashes)]
const RAW: &str = r###"
    <svg
                viewBox="0 0 128 128"
                fill="none"
                xmlns="http://www.w3.org/2000/svg"
            >
                <path
                    d="M66.1145 56.1621L73.6145 63.6621L66.1145 71.1621V124L126.114 64L66.1145 4V56.1621ZM96.6086 58.3584C99.5375 58.3585 101.911 60.7332 101.911 63.6621C101.911 66.591 99.5374 68.9657 96.6086 68.9658C93.6797 68.9658 91.3049 66.591 91.3049 63.6621C91.3049 60.7332 93.6797 58.3584 96.6086 58.3584Z"
                    fill="transparent"
                    stroke="currentColor"
                    stroke-width="3"
                />
                <rect width="1.32582" height="7.95494" transform="matrix(-0.707107 0.707107 0.707107 0.707107 104.375 71.3553)" fill="currentColor" />
                <rect width="1.32582" height="7.95494" transform="matrix(-0.707107 0.707107 0.707107 0.707107 89.3749 86.3553)" fill="currentColor" />
                <rect width="1.32582" height="5.3033" transform="matrix(-0.707107 0.707107 0.707107 0.707107 113.75 65.7303)" fill="currentColor" />
                <rect width="1.32582" height="7.95494" transform="matrix(-0.707107 0.707107 0.707107 0.707107 74.3749 101.355)" fill="currentColor" />
                <rect width="1.32582" height="5.3033" transform="matrix(-0.707107 0.707107 0.707107 0.707107 83.7499 95.7303)" fill="currentColor" />
                <rect width="1.32582" height="5.3033" transform="matrix(-0.707107 0.707107 0.707107 0.707107 68.7499 110.73)" fill="currentColor" />
                <rect width="1.32582" height="5.3033" transform="matrix(-0.707107 0.707107 0.707107 0.707107 98.7499 80.7303)" fill="currentColor" />
                <rect width="7.95494" height="1.32582" transform="matrix(-0.707107 0.707107 0.707107 0.707107 109.062 49.7928)" fill="currentColor" />
                <rect width="5.3033" height="1.32582" transform="matrix(-0.707107 0.707107 0.707107 0.707107 116.562 57.2928)" fill="currentColor" />
                <rect width="7.95494" height="1.32582" transform="matrix(-0.707107 0.707107 0.707107 0.707107 94.0624 34.7929)" fill="currentColor" />
                <rect width="5.3033" height="1.32582" transform="matrix(-0.707107 0.707107 0.707107 0.707107 101.562 42.2928)" fill="currentColor" />
                <rect width="7.95494" height="1.32582" transform="matrix(-0.707107 0.707107 0.707107 0.707107 79.0624 19.7929)" fill="currentColor" />
                <rect width="5.3033" height="1.32582" transform="matrix(-0.707107 0.707107 0.707107 0.707107 86.5624 27.2929)" fill="currentColor" />
                <rect width="5.3033" height="1.32582" transform="matrix(-0.707107 0.707107 0.707107 0.707107 71.5624 12.2929)" fill="currentColor" />
                <path
                    d="M62 56.1621L54.5 63.6621L62 71.1621V124L2 64L62 4V56.1621ZM31.5059 58.3584C28.577 58.3585 26.2031 60.7332 26.2031 63.6621C26.2031 66.591 28.577 68.9657 31.5059 68.9658C34.4348 68.9658 36.8095 66.591 36.8096 63.6621C36.8096 60.7332 34.4348 58.3584 31.5059 58.3584Z"
                    fill="transparent"
                    stroke="currentColor"
                    stroke-width="3"
                />
                <rect x="23.7396" y="71.3553" width="1.32582" height="7.95494" transform="rotate(45 23.7396 71.3553)" fill="currentColor" />
                <rect x="38.7395" y="86.3553" width="1.32582" height="7.95494" transform="rotate(45 38.7395 86.3553)" fill="currentColor" />
                <rect x="14.3646" y="65.7303" width="1.32582" height="5.3033" transform="rotate(45 14.3646 65.7303)" fill="currentColor" />
                <rect x="53.7395" y="101.355" width="1.32582" height="7.95494" transform="rotate(45 53.7395 101.355)" fill="currentColor" />
                <rect x="44.3645" y="95.7303" width="1.32582" height="5.3033" transform="rotate(45 44.3645 95.7303)" fill="currentColor" />
                <rect x="59.3645" y="110.73" width="1.32582" height="5.3033" transform="rotate(45 59.3645 110.73)" fill="currentColor" />
                <rect x="29.3646" y="80.7303" width="1.32582" height="5.3033" transform="rotate(45 29.3646 80.7303)" fill="currentColor" />
                <rect x="19.0521" y="49.7928" width="7.95494" height="1.32582" transform="rotate(45 19.0521 49.7928)" fill="currentColor" />
                <rect x="11.5521" y="57.2928" width="5.3033" height="1.32582" transform="rotate(45 11.5521 57.2928)" fill="currentColor" />
                <rect x="34.052" y="34.7929" width="7.95494" height="1.32582" transform="rotate(45 34.052 34.7929)" fill="currentColor" />
                <rect x="26.552" y="42.2928" width="5.3033" height="1.32582" transform="rotate(45 26.552 42.2928)" fill="currentColor" />
                <rect x="49.052" y="19.7929" width="7.95494" height="1.32582" transform="rotate(45 49.052 19.7929)" fill="currentColor" />
                <rect x="41.552" y="27.2929" width="5.3033" height="1.32582" transform="rotate(45 41.552 27.2929)" fill="currentColor" />
                <rect x="56.552" y="12.2929" width="5.3033" height="1.32582" transform="rotate(45 56.552 12.2929)" fill="currentColor" />
            </svg>
"###;
