//! Search, filtering, and ordering for the project list endpoint.
//!
//! Builds a SQL fragment from validated query parameters. Every user-supplied
//! value is bound as a parameter; only fixed identifiers from this module's own
//! enums reach the statement text, so no caller input can be interpolated.

use shared::search::{
    AUTHOR, FAVORITED_BY, MAX_AUTHOR_LENGTH, MAX_QUERY_LENGTH, ORDER, QUERY, SORT, TAG,
};
use shared::tags::MAX_TAG_LENGTH;
use worker::{Url, wasm_bindgen};

use crate::utils::query_param;

/// Field to order the project list by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    /// Newest first, matching the unsorted listing.
    Newest,
    /// Most downloaded first.
    Downloads,
    /// Most favorited first.
    Favorites,
}

impl Field {
    /// Parses an orderable field name.
    fn parse(token: &str) -> Option<Self> {
        match token {
            "newest" => Some(Self::Newest),
            "downloads" => Some(Self::Downloads),
            "favorites" => Some(Self::Favorites),
            _ => None,
        }
    }

    /// The sort expression, safe to embed because it comes from this enum.
    const fn expression(self) -> &'static str {
        match self {
            Self::Newest => "timestamp",
            Self::Downloads => "downloads",
            Self::Favorites => "json_array_length(favorites)",
        }
    }
}

/// Direction of the ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    /// Lowest first.
    Ascending,
    /// Highest first.
    Descending,
}

impl Direction {
    /// Parses a direction token.
    fn parse(token: &str) -> Option<Self> {
        match token {
            "asc" | "ascending" => Some(Self::Ascending),
            "desc" | "descending" => Some(Self::Descending),
            _ => None,
        }
    }

    /// The SQL keyword, safe to embed by construction.
    const fn keyword(self) -> &'static str {
        match self {
            Self::Ascending => "ASC",
            Self::Descending => "DESC",
        }
    }
}

/// A value to bind into the prepared statement.
///
/// Kept free of JS types so the query can be built and asserted on natively;
/// [`Self::into_js`] converts at the call site, where a `JsValue` is legal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BindValue {
    /// A text parameter.
    Text(String),
}

impl BindValue {
    /// Converts the value into the representation D1 accepts.
    pub(crate) fn into_js(self) -> wasm_bindgen::JsValue {
        match self {
            Self::Text(text) => text.into(),
        }
    }
}

/// Filters and ordering parsed from the request URL.
#[derive(Debug, Default)]
pub(crate) struct ProjectQuery {
    /// Free-text term matched against title and author.
    text: Option<String>,
    /// Tag wire ids that must all be present.
    tags: Vec<String>,
    /// Author username prefix to match.
    author: Option<String>,
    /// Account id that must appear in the project's favorites list.
    favorited_by: Option<String>,
    /// Account asking for the listing, whose own drafts stay visible to them.
    viewer: Option<String>,
    /// Field to order by, when the caller asked for one.
    field: Option<Field>,
    /// Direction of the ordering.
    direction: Option<Direction>,
}

impl ProjectQuery {
    /// Parses the supported parameters from a request URL.
    ///
    /// Unknown or malformed values are ignored rather than rejected, so a stale
    /// or hand-edited URL still returns a listing.
    pub(crate) fn from_url(url: &Url) -> Self {
        let text = query_param(url, QUERY)
            .map(|value| truncate(&value, MAX_QUERY_LENGTH))
            .filter(|value| !value.is_empty());

        let author = query_param(url, AUTHOR)
            .map(|value| truncate(&value, MAX_AUTHOR_LENGTH))
            .filter(|value| !value.is_empty());

        let favorited_by = query_param(url, FAVORITED_BY)
            .map(|value| truncate(&value, MAX_AUTHOR_LENGTH))
            .filter(|value| !value.is_empty());

        let tags = url
            .query_pairs()
            .filter(|(key, _)| key == TAG)
            .map(|(_, value)| truncate(&value, MAX_TAG_LENGTH))
            .filter(|value| !value.is_empty())
            .collect();

        Self {
            text,
            tags,
            author,
            favorited_by,
            field: query_param(url, SORT).as_deref().and_then(Field::parse),
            direction: query_param(url, ORDER)
                .as_deref()
                .and_then(Direction::parse),
            viewer: None,
        }
    }

    /// Restricts the listing to what `account_id` may see.
    ///
    /// Drafts are hidden from everyone else but stay visible to their author and
    /// credited collaborators, so a signed-in owner can still find the draft they
    /// just created.
    pub(crate) fn with_viewer(mut self, account_id: Option<&str>) -> Self {
        self.viewer = account_id.map(str::to_owned);
        self
    }

    /// Builds the `WHERE` clause shared by the page and count statements.
    ///
    /// Returns the clause text (including the leading ` WHERE`, or empty when
    /// nothing is filtered) and the values it binds, in order.
    fn where_clause(&self) -> (String, Vec<BindValue>) {
        let mut conditions: Vec<String> = Vec::new();
        let mut values = Vec::new();

        if let Some(text) = &self.text {
            conditions.push(
                r"(title LIKE ? COLLATE NOCASE ESCAPE '\' OR author LIKE ? COLLATE NOCASE ESCAPE '\')"
                    .to_owned(),
            );
            let pattern = like_contains(text);
            values.push(BindValue::Text(pattern.clone()));
            values.push(BindValue::Text(pattern));
        }

        if let Some(author) = &self.author {
            conditions.push(r"author_username LIKE ? COLLATE NOCASE ESCAPE '\'".to_owned());
            values.push(BindValue::Text(like_prefix(author)));
        }

        for tag in &self.tags {
            conditions
                .push("EXISTS (SELECT 1 FROM json_each(projects.tags) WHERE value = ?)".to_owned());
            values.push(BindValue::Text(tag.clone()));
        }

        if let Some(favorited_by) = &self.favorited_by {
            conditions.push(
                "EXISTS (SELECT 1 FROM json_each(projects.favorites) WHERE value = ?)".to_owned(),
            );
            values.push(BindValue::Text(favorited_by.clone()));
        }

        let mut visibility = "draft = 0".to_owned();
        if let Some(viewer) = &self.viewer {
            visibility.push_str(
                " OR author_id = ? OR EXISTS (SELECT 1 FROM json_each(projects.collaborator_ids) WHERE value = ?)",
            );
            values.push(BindValue::Text(viewer.clone()));
            values.push(BindValue::Text(viewer.clone()));
        }
        conditions.push(format!("({visibility})"));

        if conditions.is_empty() {
            return (String::new(), values);
        }

        (format!(" WHERE {}", conditions.join(" AND ")), values)
    }

    /// Appends the `WHERE` and `ORDER BY` clauses to `statement`.
    ///
    /// Appends the `WHERE` and `ORDER BY` clauses to `statement`.
    ///
    /// Returns the values to bind, in order.
    ///
    /// A text query ranks results by relevance unless the caller asked for an
    /// explicit sort, mirroring the frontend engine: an explicit `sort` always
    /// wins over relevance. Ranking is three tiers — exact title, title prefix,
    /// then everything else — broken by where the term appears and finally by
    /// recency, so a short match cannot outrank a better one on age alone.
    pub(crate) fn apply(&self, statement: &mut String, values: &mut Vec<BindValue>) {
        let (clause, bound) = self.where_clause();
        statement.push_str(&clause);
        values.extend(bound);

        let ranked = self.text.as_ref().filter(|_| self.field.is_none());

        if let Some(text) = ranked {
            statement.push_str(" ORDER BY CASE");
            statement.push_str(" WHEN title = ? COLLATE NOCASE THEN 0");
            statement.push_str(" WHEN title LIKE ? COLLATE NOCASE ESCAPE '\\' THEN 1");
            statement.push_str(" WHEN instr(title, ?) > 0 THEN 2");
            statement.push_str(" ELSE 3 END, instr(lower(title), lower(?)),");
            statement.push_str(" timestamp DESC, id DESC");

            values.push(BindValue::Text(text.clone()));
            values.push(BindValue::Text(like_prefix(text)));
            values.push(BindValue::Text(text.clone()));
            values.push(BindValue::Text(text.clone()));
            return;
        }

        let field = self.field.unwrap_or(Field::Newest);
        let direction = self.direction.unwrap_or(Direction::Descending);
        statement.push_str(" ORDER BY ");
        statement.push_str(field.expression());
        statement.push(' ');
        statement.push_str(direction.keyword());
        statement.push_str(", id ");
        statement.push_str(direction.keyword());
    }

    /// Builds a `SELECT COUNT(*)` statement for the same filters.
    ///
    /// Returns the statement text and the values to bind, in order. Ordering is
    /// deliberately absent: it cannot affect a count.
    pub(crate) fn count_statement(&self) -> (String, Vec<BindValue>) {
        let (clause, values) = self.where_clause();
        (format!("SELECT COUNT(*) FROM projects{clause}"), values)
    }
}

/// Truncates to at most `max` characters.
fn truncate(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

/// Escapes `%`, `_`, and the escape character so `LIKE` treats them literally.
fn escape_like(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Builds a `LIKE` pattern matching any occurrence of `value`.
fn like_contains(value: &str) -> String {
    format!("%{}%", escape_like(value))
}

/// Builds a `LIKE` pattern matching `value` as a prefix.
fn like_prefix(value: &str) -> String {
    format!("{}%", escape_like(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bindings for the page statement, including any ranking parameters.
    fn bind_values(query: &ProjectQuery) -> Vec<String> {
        let mut statement = String::from("SELECT * FROM projects");
        let mut values = Vec::new();
        query.apply(&mut statement, &mut values);
        text_of(values)
    }

    /// The bindings for the `WHERE` clause alone, without ranking parameters.
    fn filter_values(query: &ProjectQuery) -> Vec<String> {
        let mut statement = String::from("SELECT * FROM projects");
        let mut values = Vec::new();
        let (clause, bound) = query.where_clause();
        statement.push_str(&clause);
        values.extend(bound);
        text_of(values)
    }

    fn text_of(values: Vec<BindValue>) -> Vec<String> {
        values
            .into_iter()
            .map(|value| match value {
                BindValue::Text(text) => text,
            })
            .collect()
    }

    fn parse(url: &str) -> Result<ProjectQuery, worker::url::ParseError> {
        Ok(ProjectQuery::from_url(&Url::parse(url)?))
    }

    /// The statement text, with nothing bound.
    fn statement_of(query: &ProjectQuery) -> String {
        let mut statement = String::from("SELECT * FROM projects");
        let mut values = Vec::new();
        query.apply(&mut statement, &mut values);
        statement
    }

    #[test]
    fn empty_query_orders_newest_first() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects")?;

        assert_eq!(
            statement_of(&query),
            "SELECT * FROM projects WHERE (draft = 0) ORDER BY timestamp DESC, id DESC"
        );
        assert_eq!(bind_values(&query).len(), 0);
        Ok(())
    }

    #[test]
    fn text_filter_binds_a_contains_pattern_twice() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects?q=screw")?;
        assert_eq!(filter_values(&query), vec!["%screw%", "%screw%"]);
        assert!(statement_of(&query).starts_with(
            r"SELECT * FROM projects WHERE (title LIKE ? COLLATE NOCASE ESCAPE '\' OR author LIKE ? COLLATE NOCASE ESCAPE '\')"
        ));
        Ok(())
    }

    #[test]
    fn text_query_ranks_by_relevance() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects?q=screw")?;
        let statement = statement_of(&query);
        assert!(
            statement.ends_with(
                r"ORDER BY CASE WHEN title = ? COLLATE NOCASE THEN 0 WHEN title LIKE ? COLLATE NOCASE ESCAPE '\' THEN 1 WHEN instr(title, ?) > 0 THEN 2 ELSE 3 END, instr(lower(title), lower(?)), timestamp DESC, id DESC"
            ),
            "unexpected ordering: {statement}"
        );

        let ranking: Vec<String> = bind_values(&query)[2..].to_vec();
        assert_eq!(ranking, vec!["screw", "screw%", "screw", "screw"]);
        Ok(())
    }

    #[test]
    fn explicit_sort_overrides_relevance() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects?q=screw&sort=downloads")?;
        let statement = statement_of(&query);
        assert!(
            !statement.contains("CASE WHEN"),
            "ranking must yield to an explicit sort"
        );
        assert!(statement.ends_with("ORDER BY downloads DESC, id DESC"));
        assert_eq!(filter_values(&query), bind_values(&query));
        Ok(())
    }

    #[test]
    fn ranking_ignores_tag_and_author_filters() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects?q=screw&tag=parametric")?;
        assert!(statement_of(&query).contains("ORDER BY CASE WHEN"));

        let bare = parse("https://a/data/projects?tag=parametric")?;
        assert!(!statement_of(&bare).contains("CASE WHEN"));
        Ok(())
    }

    #[test]
    fn like_wildcards_in_user_input_are_escaped() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects?q=100%25_off")?;
        assert_eq!(
            filter_values(&query),
            vec!["%100\\%\\_off%", "%100\\%\\_off%"]
        );
        Ok(())
    }

    #[test]
    fn author_filter_uses_a_prefix_pattern() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects?author=zen")?;
        assert_eq!(bind_values(&query), vec!["zen%"]);
        Ok(())
    }

    #[test]
    fn favorited_by_filter_matches_the_favorites_array() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects?favorited_by=acct-1")?;
        assert_eq!(filter_values(&query), vec!["acct-1"]);
        assert!(
            statement_of(&query)
                .contains("EXISTS (SELECT 1 FROM json_each(projects.favorites) WHERE value = ?)")
        );
        Ok(())
    }

    #[test]
    fn favorited_by_combines_with_text_and_author() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects?q=bench&author=maker&favorited_by=acct-1")?;
        assert_eq!(
            filter_values(&query),
            vec!["%bench%", "%bench%", "maker%", "acct-1"]
        );
        Ok(())
    }

    #[test]
    fn repeated_tag_parameters_all_apply() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects?tag=parametric&tag=3d_model")?;
        assert_eq!(bind_values(&query), vec!["parametric", "3d_model"]);
        let statement = statement_of(&query);
        assert_eq!(statement.matches("json_each").count(), 2);
        Ok(())
    }

    #[test]
    fn sort_field_and_direction_are_parsed() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects?sort=favorites&order=asc")?;
        assert_eq!(
            statement_of(&query),
            "SELECT * FROM projects WHERE (draft = 0) ORDER BY json_array_length(favorites) ASC, id ASC"
        );
        Ok(())
    }

    #[test]
    fn unknown_sort_falls_back_to_newest() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects?sort=rating&order=sideways")?;
        assert_eq!(
            statement_of(&query),
            "SELECT * FROM projects WHERE (draft = 0) ORDER BY timestamp DESC, id DESC"
        );
        Ok(())
    }

    #[test]
    fn overlong_query_is_truncated() -> Result<(), worker::url::ParseError> {
        let long = "a".repeat(MAX_QUERY_LENGTH + 50);
        let query = parse(&format!("https://a/data/projects?q={long}"))?;
        let bound = bind_values(&query);
        assert_eq!(bound[0].chars().count(), MAX_QUERY_LENGTH + 2);
        Ok(())
    }

    #[test]
    fn drafts_are_hidden_from_visitors() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects")?;
        let statement = statement_of(&query);
        assert!(statement.contains("draft = 0"));
        assert!(
            !statement.contains("author_id"),
            "an anonymous visitor cannot match a draft"
        );
        Ok(())
    }

    #[test]
    fn a_viewer_sees_their_own_drafts() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects")?.with_viewer(Some("acc-1"));
        let statement = statement_of(&query);
        assert!(statement.contains("author_id = ?"));
        assert!(statement.contains("json_each(projects.collaborator_ids)"));
        assert_eq!(filter_values(&query), vec!["acc-1", "acc-1"]);
        Ok(())
    }

    #[test]
    fn blank_values_are_ignored() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects?q=&author=&tag=")?;

        assert_eq!(bind_values(&query).len(), 0);
        Ok(())
    }

    #[test]
    fn count_statement_has_no_ordering() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects?q=screw&sort=downloads")?;
        let (statement, values) = query.count_statement();
        assert_eq!(
            statement,
            r"SELECT COUNT(*) FROM projects WHERE (title LIKE ? COLLATE NOCASE ESCAPE '\' OR author LIKE ? COLLATE NOCASE ESCAPE '\') AND (draft = 0)"
        );
        assert!(
            !statement.contains("ORDER BY"),
            "ordering cannot affect a count"
        );
        assert_eq!(values.len(), 2);
        Ok(())
    }

    #[test]
    fn count_statement_matches_the_page_filters() -> Result<(), worker::url::ParseError> {
        for url in [
            "https://a/data/projects",
            "https://a/data/projects?q=a",
            "https://a/data/projects?author=z",
            "https://a/data/projects?tag=parametric",
            "https://a/data/projects?q=a&author=z&tag=parametric",
        ] {
            let query = parse(url)?;
            let (count, count_values) = query.count_statement();

            let (clause, filter_values) = query.where_clause();
            assert_eq!(
                count,
                format!("SELECT COUNT(*) FROM projects{clause}"),
                "count reuses the page filters for {url}"
            );
            assert_eq!(filter_values, count_values, "same bindings for {url}");
        }
        Ok(())
    }

    #[test]
    fn filters_combine_with_and() -> Result<(), worker::url::ParseError> {
        let query = parse("https://a/data/projects?q=bench&author=maker&tag=furniture")?;
        let statement = statement_of(&query);
        assert!(statement.contains(" AND author_username LIKE"));
        assert!(statement.contains(" AND EXISTS"));
        assert_eq!(filter_values(&query).len(), 2 + 1 + 1);
        Ok(())
    }
}
