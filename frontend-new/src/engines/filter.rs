//! Fuzzy matching and card filtering for the Cadiotheka search engine.

use std::collections::HashMap;

use fuzzy_matcher::FuzzyMatcher;
use fuzzy_matcher::skim::SkimMatcherV2;

use crate::data::project::Project;
use crate::engines::query::{ParsedQuery, parse_query};
use crate::engines::suggestions::{Suggestion, from_cards};

/// Search engine that owns the loaded cards and answers search queries.
///
/// Search is plain free text over a project's title and author. Tags are still
/// carried for suggestions, but they no longer act as filters.
pub(crate) struct SearchEngine {
    cards: Vec<Project>,
    matcher: SkimMatcherV2,
    tag_labels: HashMap<String, String>,
}

impl SearchEngine {
    /// Creates a new search engine from a list of projects and an id-to-label map
    /// for tags.
    pub(crate) fn new(cards: Vec<Project>, tag_labels: HashMap<String, String>) -> Self {
        Self {
            cards,
            matcher: SkimMatcherV2::default(),
            tag_labels,
        }
    }

    /// Returns owned copies of projects matching the parsed query.
    pub(crate) fn search_owned(&self, parsed: &ParsedQuery) -> Vec<Project> {
        self.search(parsed).into_iter().cloned().collect()
    }

    /// Returns references to projects matching the parsed query, best match first.
    pub(crate) fn search<'a>(&'a self, parsed: &ParsedQuery) -> Vec<&'a Project> {
        let needle = parsed.needle();

        if needle.is_empty() {
            return self.cards.iter().collect();
        }

        let mut scored: Vec<(i64, &Project)> = self
            .cards
            .iter()
            .filter_map(|card| {
                let haystack = Self::searchable_text(card);
                self.matcher
                    .fuzzy_match(&haystack, &needle)
                    .map(|score| (score, card))
            })
            .collect();

        scored.sort_by_key(|entry| std::cmp::Reverse(entry.0));
        scored.into_iter().map(|(_, card)| card).collect()
    }

    /// Generates clickable suggestions for the search bar popup.
    pub(crate) fn suggestions(&self, query: &str) -> Vec<Suggestion> {
        let needle = query.split_whitespace().last().unwrap_or_default();
        from_cards(&self.cards, needle, &self.tag_labels)
    }

    /// Parses a raw query string into a [`ParsedQuery`].
    pub(crate) fn parse_query(query: &str) -> ParsedQuery<'_> {
        parse_query(query)
    }

    /// Combines a project's searchable fields into a single lowercase string.
    fn searchable_text(card: &Project) -> String {
        format!("{} {}", card.title, card.author).to_lowercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::project::Project;
    use crate::engines::query::parse_query;
    use crate::engines::suggestions::SuggestionKind;

    fn tag_labels() -> HashMap<String, String> {
        HashMap::from([
            ("3d_model".to_owned(), "3D Model".to_owned()),
            ("parametric".to_owned(), "Parametric".to_owned()),
            ("furniture".to_owned(), "Furniture".to_owned()),
            ("fabrication".to_owned(), "Fabrication".to_owned()),
            ("diy".to_owned(), "DIY".to_owned()),
            ("electronics".to_owned(), "Electronics".to_owned()),
            ("tooling".to_owned(), "Tooling".to_owned()),
        ])
    }

    fn card(
        title: &str,
        author: &str,
        author_username: &str,
        tags: &[&str],
        downloads: u64,
        favorites: u64,
    ) -> Project {
        let downloads_trunc = usize::try_from(downloads).unwrap_or(0);
        let favorites_trunc = usize::try_from(favorites).unwrap_or(0);

        Project {
            id: format!(
                "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
                title.len() + 0x1000,
                author.len() + 0x2000,
                downloads_trunc % 0x1000,
                favorites_trunc % 0x10000,
                (downloads + favorites) % 0x1_0000_0000_0000
            ),
            title: title.to_owned(),
            author: author.to_owned(),
            author_id: format!(
                "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
                author.len() + 0x6000,
                0,
                0,
                0,
                0
            ),
            author_username: author_username.to_owned(),
            collaborator_ids: vec![],
            description: format!("Markdown summary for {title}."),
            tags: tags.iter().map(|s| (*s).to_owned()).collect(),
            downloads,
            favorites: vec!["favorite-user".to_owned(); favorites_trunc],
            timestamp: "2024-01-15T12:00:00Z".to_owned(),
            versions: vec![],
        }
    }

    fn engine() -> SearchEngine {
        SearchEngine::new(
            vec![
                card(
                    "Parametric Screw",
                    "ZenFlow",
                    "zenflow",
                    &["parametric", "3d_model"],
                    1_200,
                    80,
                ),
                card(
                    "Workshop Bench",
                    "MakerJoe",
                    "makerjoe",
                    &["furniture", "fabrication", "diy"],
                    3_400,
                    250,
                ),
                card(
                    "PCB Holder",
                    "ZenFlow",
                    "zenflow",
                    &["electronics", "tooling"],
                    900,
                    45,
                ),
            ],
            tag_labels(),
        )
    }

    #[test]
    fn fuzzy_search_matches_title() {
        let engine = engine();
        let parsed = parse_query("screw");
        let results = engine.search(&parsed);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "Parametric Screw");
    }

    #[test]
    fn fuzzy_search_matches_author() {
        let engine = engine();
        let parsed = parse_query("makerjoe");
        let results = engine.search(&parsed);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "Workshop Bench");
    }

    #[test]
    fn empty_query_returns_every_card() {
        let engine = engine();
        let results = engine.search(&parse_query(""));
        assert_eq!(results.len(), 3);
    }

    #[test]
    fn multi_word_query_matches_phrase() {
        let engine = engine();
        let results = engine.search(&parse_query("workshop bench"));
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "Workshop Bench");
    }

    #[test]
    fn suggestions_derived_from_cards() {
        let engine = engine();
        let suggestions = engine.suggestions("");

        assert!(
            suggestions
                .iter()
                .any(|s| { s.kind == SuggestionKind::Plain && s.text == "Parametric Screw" })
        );
        assert!(
            suggestions
                .iter()
                .any(|s| { s.kind == SuggestionKind::Author && s.text == "zenflow" })
        );
        assert!(
            suggestions
                .iter()
                .any(|s| { s.kind == SuggestionKind::Tag && s.text == "Parametric" })
        );
        assert!(
            suggestions
                .iter()
                .any(|s| { s.kind == SuggestionKind::Tag && s.text == "3D Model" })
        );
    }

    #[test]
    fn search_returns_card_references_without_cloning() {
        let engine = engine();
        let results = engine.search(&parse_query(""));
        assert_eq!(results.len(), 3);
        assert!(std::ptr::eq(results[0], &raw const engine.cards[0]));
    }
}
