//! Query shape shared by the project list endpoint and the frontend fetcher.
//!
//! The frontend builds these parameter names, so they live here rather than
//! being spelled out twice and drifting.

/// Free-text search across a project's title and author.
pub const QUERY: &str = "q";

/// Tag wire id a project must carry, e.g. `parametric`.
///
/// Repeatable: every listed tag must be present.
pub const TAG: &str = "tag";

/// Author username prefix a project must match.
pub const AUTHOR: &str = "author";

/// Field to order by: `downloads`, `favorites`, or `newest`.
pub const SORT: &str = "sort";

/// Order direction: `asc` or `desc` (the default).
pub const ORDER: &str = "order";

/// Largest accepted length of the free-text query, in characters.
///
/// Bounds the `LIKE` pattern so one request cannot force a wide scan.
pub const MAX_QUERY_LENGTH: usize = 100;

/// Largest accepted length of an author prefix, in characters.
pub const MAX_AUTHOR_LENGTH: usize = 40;
