//! Search, filtering, and ordering for the project list endpoint.
//!
//! Builds a SQL fragment from validated query parameters. Every user-supplied
//! value is bound as a parameter; only fixed identifiers from this module's own
//! enums reach the statement text, so no caller input can be interpolated.

use shared::search::{AUTHOR, MAX_AUTHOR_LENGTH, MAX_QUERY_LENGTH, ORDER, QUERY, SORT, TAG};
use url::Url;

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

        let tags = url
            .query_pairs()
            .filter(|(key, _)| key == TAG)
            .map(|(_, value)| truncate(&value, MAX_AUTHOR_LENGTH))
            .filter(|value| !value.is_empty())
            .collect();

        Self {
            text,
            tags,
            author,
            field: query_param(url, SORT).as_deref().and_then(Field::parse),
            direction: query_param(url, ORDER)
                .as_deref()
                .and_then(Direction::parse),
        }
    }

    /// Appends `WHERE` conditions and the `ORDER BY` to `statement`.
    ///
    /// Returns the statement text and the values to bind, in order.
    pub(crate) fn apply(&self, statement: &mut String, values: &mut Vec<BindValue>) {
        let mut conditions: Vec<String> = Vec::new();

        if let Some(text) = &self.text {
            conditions.push("(title LIKE ? COLLATE NOCASE ESCAPE '\\' OR author LIKE ? COLLATE NOCASE ESCAPE '\\')".to_owned());
            let pattern = like_contains(text);
            values.push(BindValue::Text(pattern.clone()));
            values.push(BindValue::Text(pattern));
        }

        if let Some(author) = &self.author {
            conditions.push("author_username LIKE ? COLLATE NOCASE ESCAPE '\\'".to_owned());
            values.push(BindValue::Text(like_prefix(author)));
        }

        for tag in &self.tags {
            conditions
                .push("EXISTS (SELECT 1 FROM json_each(projects.tags) WHERE value = ?)".to_owned());
            values.push(BindValue::Text(tag.clone()));
        }

        if !conditions.is_empty() {
            statement.push_str(" WHERE ");
            statement.push_str(&conditions.join(" AND "));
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

    fn bind_values(query: &ProjectQuery) -> Vec<String> {
        let mut statement = String::from("SELECT * FROM projects");
        let mut values = Vec::new();
        query.apply(&mut statement, &mut values);
        values
            .into_iter()
            .map(|value| match value {
                BindValue::Text(text) => text,
            })
            .collect()
    }

    fn parse(url: &str) -> Result<ProjectQuery, url::ParseError> {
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
    fn empty_query_orders_newest_first() -> Result<(), url::ParseError> {
        let query = parse("https://a/data/projects")?;

        assert_eq!(
            statement_of(&query),
            "SELECT * FROM projects ORDER BY timestamp DESC, id DESC"
        );
        assert_eq!(bind_values(&query).len(), 0);
        Ok(())
    }

    #[test]
    fn text_filter_binds_a_contains_pattern_twice() -> Result<(), url::ParseError> {
        let query = parse("https://a/data/projects?q=screw")?;
        assert_eq!(bind_values(&query), vec!["%screw%", "%screw%"]);
        assert_eq!(
            statement_of(&query),
            "SELECT * FROM projects WHERE (title LIKE ? COLLATE NOCASE ESCAPE '\\' OR author LIKE ? COLLATE NOCASE ESCAPE '\\') ORDER BY timestamp DESC, id DESC"
        );
        Ok(())
    }

    #[test]
    fn like_wildcards_in_user_input_are_escaped() -> Result<(), url::ParseError> {
        let query = parse("https://a/data/projects?q=100%25_off")?;
        assert_eq!(
            bind_values(&query),
            vec!["%100\\%\\_off%", "%100\\%\\_off%"]
        );
        Ok(())
    }

    #[test]
    fn author_filter_uses_a_prefix_pattern() -> Result<(), url::ParseError> {
        let query = parse("https://a/data/projects?author=zen")?;
        assert_eq!(bind_values(&query), vec!["zen%"]);
        Ok(())
    }

    #[test]
    fn repeated_tag_parameters_all_apply() -> Result<(), url::ParseError> {
        let query = parse("https://a/data/projects?tag=parametric&tag=3d_model")?;
        assert_eq!(bind_values(&query), vec!["parametric", "3d_model"]);
        let statement = statement_of(&query);
        assert_eq!(statement.matches("json_each").count(), 2);
        Ok(())
    }

    #[test]
    fn sort_field_and_direction_are_parsed() -> Result<(), url::ParseError> {
        let query = parse("https://a/data/projects?sort=favorites&order=asc")?;
        assert_eq!(
            statement_of(&query),
            "SELECT * FROM projects ORDER BY json_array_length(favorites) ASC, id ASC"
        );
        Ok(())
    }

    #[test]
    fn unknown_sort_falls_back_to_newest() -> Result<(), url::ParseError> {
        let query = parse("https://a/data/projects?sort=rating&order=sideways")?;
        assert_eq!(
            statement_of(&query),
            "SELECT * FROM projects ORDER BY timestamp DESC, id DESC"
        );
        Ok(())
    }

    #[test]
    fn overlong_query_is_truncated() -> Result<(), url::ParseError> {
        let long = "a".repeat(MAX_QUERY_LENGTH + 50);
        let query = parse(&format!("https://a/data/projects?q={long}"))?;
        let bound = bind_values(&query);
        assert_eq!(bound[0].chars().count(), MAX_QUERY_LENGTH + 2);
        Ok(())
    }

    #[test]
    fn blank_values_are_ignored() -> Result<(), url::ParseError> {
        let query = parse("https://a/data/projects?q=&author=&tag=")?;

        assert_eq!(bind_values(&query).len(), 0);
        Ok(())
    }

    #[test]
    fn filters_combine_with_and() -> Result<(), url::ParseError> {
        let query = parse("https://a/data/projects?q=bench&author=maker&tag=furniture")?;
        let statement = statement_of(&query);
        assert!(statement.contains(" AND author_username LIKE"));
        assert!(statement.contains(" AND EXISTS"));
        assert_eq!(bind_values(&query).len(), 2 + 1 + 1);
        Ok(())
    }
}
