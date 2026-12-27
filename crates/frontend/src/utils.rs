//! Small shared helpers: display formatting and hover previews.
//!
//! Formatting deliberately avoids the `thousands` and `human_format` crates used
//! by the Leptos frontend: both wrap arithmetic that fits in a few lines here,
//! and `timeago` already covers relative ages on wasm.

use std::time::Duration;

use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// Suffixes for [`format_number`], largest first.
const SUFFIXES: &[(u64, &str)] = &[(1_000_000_000, "B"), (1_000_000, "M"), (1_000, "k")];

/// Formats a non-negative integer with SI suffixes for compact display.
///
/// The scaled value keeps one decimal place and truncates rather than rounds,
/// so `999_499` renders as `999.4k` instead of overflowing into `999.5k`.
pub(crate) fn format_number(value: u64) -> String {
    if value < 1_000 {
        return value.to_string();
    }

    let (factor, suffix) = SUFFIXES
        .iter()
        .find(|(factor, _)| value >= *factor)
        .copied()
        .unwrap_or((1, ""));

    let tenths = value.saturating_mul(10) / factor;
    format!("{}.{}{}", tenths / 10, tenths % 10, suffix)
}

/// Returns the full integer with thousands separators, such as `1.234.567`.
pub(crate) fn format_number_full(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// Formats a byte count with binary size suffixes, such as `8.4 MB`.
///
/// Whole bytes print without a decimal; larger units keep one decimal place
/// and truncate rather than round, matching [`format_number`]. Negative counts
/// render as `0 B`.
pub(crate) fn format_file_size(bytes: i64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];

    let bytes = u64::try_from(bytes).unwrap_or(0);
    let mut factor = 1_u64;
    let mut unit = 0;
    while bytes / factor >= 1024 && unit < UNITS.len() - 1 {
        factor *= 1024;
        unit += 1;
    }

    if unit == 0 {
        return format!("{bytes} B");
    }
    let tenths = (bytes % factor) * 10 / factor;
    format!("{}.{} {}", bytes / factor, tenths, UNITS[unit])
}

/// Returns a human-readable relative age string such as `2 weeks ago`.
pub(crate) fn format_time_ago(timestamp: OffsetDateTime) -> String {
    format_duration_ago(OffsetDateTime::now_utc() - timestamp)
}

/// Returns a full timestamp formatted as `dd/mm/yyyy at hh:mm`.
pub(crate) fn format_time_full(timestamp: OffsetDateTime) -> String {
    timestamp
        .format(&time::macros::format_description!(
            "[day]/[month]/[year] at [hour]:[minute]"
        ))
        .unwrap_or_default()
}

/// Formats a duration as a relative age string.
///
/// Negative durations are clamped to zero so timestamps in the future do not
/// produce confusing output such as `-5 seconds ago`.
fn format_duration_ago(duration: time::Duration) -> String {
    let seconds = duration.max(time::Duration::ZERO).whole_seconds();
    let std_duration = Duration::from_secs(seconds.unsigned_abs());

    timeago::Formatter::new().too_low("0").convert(std_duration)
}

/// Returns the uppercase first letter of a string, or `?` if empty.
///
/// Used as the avatar stand-in when an account has no avatar image.
pub(crate) fn placeholder_letter(text: &str) -> String {
    text.chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string()
}

/// Parses a project's RFC 3339 timestamp, falling back to the Unix epoch.
///
/// Cards format and sort by this value, so a malformed timestamp degrades to
/// the oldest possible date instead of failing the whole listing.
pub(crate) fn parse_rfc3339(timestamp: &str) -> OffsetDateTime {
    OffsetDateTime::parse(timestamp, &Rfc3339).unwrap_or(OffsetDateTime::UNIX_EPOCH)
}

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

#[cfg(test)]
mod tests {
    use super::*;

    fn offset(seconds: i64) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(seconds).unwrap_or(OffsetDateTime::UNIX_EPOCH)
    }

    #[test]
    fn format_number_is_compact() {
        assert_eq!(format_number(0), "0");
        assert_eq!(format_number(999), "999");
        assert_eq!(format_number(1_000), "1.0k");
        assert_eq!(format_number(1_500), "1.5k");
        assert_eq!(format_number(1_000_000), "1.0M");
        assert_eq!(format_number(1_500_000), "1.5M");
        assert_eq!(format_number(1_000_000_000), "1.0B");
        assert_eq!(format_number(2_500_000_000), "2.5B");
    }

    #[test]
    fn format_number_truncates_instead_of_rounding_up() {
        assert_eq!(format_number(100), "100");
        assert_eq!(format_number(999_499), "999.4k");
        assert_eq!(format_number(999_499_999), "999.4M");
        assert_eq!(format_number(999_499_999_999), "999.4B");
    }

    #[test]
    fn format_number_full_separates_thousands() {
        assert_eq!(format_number_full(0), "0");
        assert_eq!(format_number_full(1), "1");
        assert_eq!(format_number_full(123), "123");
        assert_eq!(format_number_full(1_000), "1.000");
        assert_eq!(format_number_full(1_234_567), "1.234.567");
        assert_eq!(format_number_full(12_345_678_901), "12.345.678.901");
        assert_eq!(format_number_full(1_000_000_000_000), "1.000.000.000.000");
    }

    #[test]
    fn format_file_size_uses_binary_units() {
        assert_eq!(format_file_size(0), "0 B");
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(1_024), "1.0 KB");
        assert_eq!(format_file_size(1_536), "1.5 KB");
        assert_eq!(format_file_size(8_808_039), "8.4 MB");
        assert_eq!(format_file_size(1_073_741_824), "1.0 GB");
        assert_eq!(format_file_size(-1), "0 B");
    }

    #[test]
    fn format_duration_ago_clamps_negative_durations() {
        assert_eq!(
            format_duration_ago(time::Duration::seconds(-5)),
            "0 seconds ago"
        );
        assert_eq!(
            format_duration_ago(time::Duration::hours(-24)),
            "0 seconds ago"
        );
    }

    #[test]
    fn format_duration_ago_handles_every_unit() {
        let cases = [
            (0, "0 seconds ago"),
            (1, "1 second ago"),
            (45, "45 seconds ago"),
            (59, "59 seconds ago"),
            (60, "1 minute ago"),
            (300, "5 minutes ago"),
            (3_600, "1 hour ago"),
            (10_800, "3 hours ago"),
            (86_400, "1 day ago"),
            (172_800, "2 days ago"),
            (604_800, "1 week ago"),
            (1_209_600, "2 weeks ago"),
        ];
        for (seconds, expected) in cases {
            assert_eq!(
                format_duration_ago(time::Duration::seconds(seconds)),
                expected,
                "at {seconds}s"
            );
        }
    }

    #[test]
    fn format_time_full_pads_and_drops_seconds() {
        assert_eq!(format_time_full(offset(0)), "01/01/1970 at 00:00");
        assert_eq!(format_time_full(offset(90)), "01/01/1970 at 00:01");
    }

    #[test]
    fn parse_rfc3339_accepts_the_backend_format() {
        let parsed = parse_rfc3339("2024-01-15T12:00:00Z");
        assert_eq!(format_time_full(parsed), "15/01/2024 at 12:00");
    }

    #[test]
    fn parse_rfc3339_falls_back_to_the_epoch() {
        assert_eq!(parse_rfc3339("not a timestamp"), OffsetDateTime::UNIX_EPOCH);
    }
}
