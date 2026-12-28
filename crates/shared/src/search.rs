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

/// Account id a project's favorites list must contain.
pub const FAVORITED_BY: &str = "favorited_by";

/// Field to order by: `downloads`, `favorites`, or `newest`.
pub const SORT: &str = "sort";

/// Order direction: `asc`/`ascending` or `desc`/`descending` (the default).
pub const ORDER: &str = "order";

/// Largest accepted length of the free-text query, in characters.
///
/// Bounds the `LIKE` pattern so one request cannot force a wide scan. The value
/// leaves room for the two `%` wildcards inside Cloudflare D1's hard cap on
/// `LIKE` pattern length (50 characters); a longer pattern makes D1 reject the
/// query with `SQLITE_ERROR: LIKE or GLOB pattern too complex`.
pub const MAX_QUERY_LENGTH: usize = 48;

/// Largest accepted length of an author prefix, in characters.
///
/// The prefix pattern adds a single trailing `%`, so this stays within D1's
/// `LIKE` pattern cap too.
pub const MAX_AUTHOR_LENGTH: usize = 48;
