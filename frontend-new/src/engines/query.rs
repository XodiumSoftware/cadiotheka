//! Query parsing for the Cadiotheka search engine.

/// Parsed search query, borrowing the whitespace-separated words.
///
/// Search is plain free text: every word is matched against a project's title
/// and author. There is no tag or author operator syntax.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ParsedQuery<'a> {
    /// Search words, in the order typed.
    pub words: Vec<&'a str>,
}

/// Splits a raw query into its whitespace-separated words.
pub(crate) fn parse_query(query: &str) -> ParsedQuery<'_> {
    ParsedQuery {
        words: query.split_whitespace().collect(),
    }
}

impl ParsedQuery<'_> {
    /// The words joined back into a single lowercase phrase.
    pub(crate) fn needle(&self) -> String {
        self.words.join(" ").to_lowercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_has_no_words() {
        assert_eq!(parse_query("").words, Vec::<&str>::new());
    }

    #[test]
    fn words_are_split_on_whitespace() {
        let parsed = parse_query("parametric screw");
        assert_eq!(parsed.words, vec!["parametric", "screw"]);
    }

    #[test]
    fn repeated_whitespace_is_collapsed() {
        let parsed = parse_query("  gear   box  ");
        assert_eq!(parsed.words, vec!["gear", "box"]);
    }

    #[test]
    fn needle_joins_and_lowercases() {
        assert_eq!(parse_query("Gear Box").needle(), "gear box");
    }
}
