//! Search-box directives and autocomplete.
//!
//! The search box doubles as a small query language: `#tag` narrows by tag and
//! `@`-prefixed words carry structured filters. This module parses those words
//! into [`Directives`] and builds the suggestion rows that complete the `#` or
//! `@` fragment under the caret.

use gpui::{App as GpuiApp, Context, Window};

use crate::components::layout::header::{Avatar, SearchSuggestion};
use crate::data::tag::Tag;

use super::App;

/// Most `#tag` completions offered under the search field at once.
const MAX_TAG_SUGGESTIONS: usize = 6;

/// Tags shown in the default (no-sigil) menu, so a large catalog does not
/// flood the popover before the user types `#`.
const DEFAULT_TAG_SUGGESTIONS: usize = 3;

/// Sort fields offered by the `@sort:` completion, matching the backend.
const SORT_FIELDS: [&str; 3] = ["newest", "downloads", "favorites"];

/// Directives offered when the `@` word is empty or a partial command.
const AT_COMMANDS: [&str; 4] = ["me", "fav:", "sort:", "order:"];

/// Search-text directives lifted into structured filters.
///
/// The account menu writes `@author:<name>` and `@favorited_by:<id>` into the
/// search box. A user may also type `#tag`, `@fav:<username>`, `@sort:<field>`,
/// `@order:<asc|desc>`, or `@me`. Parsing turns them into the backend's
/// `author`, `favorited_by`, `tag`, `sort`, and `order` parameters; the
/// remaining words stay as free text.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Directives {
    /// Free-text term with the directives removed.
    pub(super) text: String,
    /// Author username from `@author:`.
    pub(super) author: Option<String>,
    /// Account id from `@favorited_by:`.
    pub(super) favorited_by: Option<String>,
    /// Username from `@fav:`, resolved to an account id at request time.
    pub(super) favorite_username: Option<String>,
    /// Sort field from `@sort:`.
    pub(super) sort: Option<String>,
    /// Sort direction from `@order:`.
    pub(super) order: Option<String>,
    /// Whether `@me` narrowed the listing to the signed-in account.
    pub(super) me: bool,
    /// Tag ids from `#tag` tokens, deduplicated.
    pub(super) tags: Vec<String>,
}

impl Directives {
    /// Splits `raw` into the directives it carries and the leftover free text.
    pub(super) fn parse(raw: &str) -> Self {
        let mut direct = Self::default();
        let mut words: Vec<&str> = Vec::new();

        for token in raw.split_whitespace() {
            if let Some(value) = token.strip_prefix("@author:") {
                direct.author = Some(value.to_owned()).filter(|value| !value.is_empty());
            } else if let Some(value) = token.strip_prefix("@favorited_by:") {
                direct.favorited_by = Some(value.to_owned()).filter(|value| !value.is_empty());
            } else if let Some(value) = token.strip_prefix("@fav:") {
                direct.favorite_username = Some(value.to_owned()).filter(|value| !value.is_empty());
            } else if let Some(value) = token.strip_prefix("@sort:") {
                direct.sort = Some(value.to_owned()).filter(|value| !value.is_empty());
            } else if let Some(value) = token.strip_prefix("@order:") {
                direct.order = Some(value.to_owned()).filter(|value| !value.is_empty());
            } else if token == "@me" {
                direct.me = true;
            } else if let Some(value) = token.strip_prefix('#') {
                if shared::tags::is_valid_tag_id(value) {
                    if !direct.tags.iter().any(|tag| tag == value) {
                        direct.tags.push(value.to_owned());
                    }
                } else {
                    words.push(token);
                }
            } else {
                words.push(token);
            }
        }

        direct.text = words.join(" ");
        direct
    }
}

/// A `#tag` or `@author` word the search caret sits in while typing.
///
/// `start` is the byte offset of the leading sigil and `end` one past the last
/// byte of the word, so the whole fragment can be replaced on accept. `prefix`
/// is the part typed after the sigil, used to filter candidates.
#[derive(Debug, PartialEq, Eq)]
struct SigilFragment {
    /// The leading `#` or `@`.
    sigil: char,
    /// Byte offset of the leading sigil.
    start: usize,
    /// Byte offset one past the last byte of the word.
    end: usize,
    /// Text between the sigil and the caret.
    prefix: String,
}

/// Finds the `#` word the caret is inside.
///
/// Returns `None` when the caret is not in a whitespace-delimited word that
/// begins with `#`, so ordinary queries do not open the suggestion menu.
fn tag_fragment(value: &str, cursor: usize) -> Option<SigilFragment> {
    sigil_fragment(value, cursor, '#')
}

/// Finds the `@` word the caret is inside, ignoring an `author:` prefix so
/// both `@zen` and `@author:zen` filter by the same username prefix.
fn author_fragment(value: &str, cursor: usize) -> Option<SigilFragment> {
    let mut fragment = sigil_fragment(value, cursor, '@')?;
    fragment.prefix = fragment
        .prefix
        .strip_prefix("author:")
        .unwrap_or(&fragment.prefix)
        .to_owned();
    Some(fragment)
}

/// Finds the `sigil` word the caret is inside.
fn sigil_fragment(value: &str, cursor: usize, sigil: char) -> Option<SigilFragment> {
    let cursor = cursor.min(value.len());
    if !value.is_char_boundary(cursor) {
        return None;
    }
    let before = &value[..cursor];

    let start = before
        .char_indices()
        .rev()
        .find(|(_, ch)| ch.is_whitespace())
        .map_or(0, |(index, ch)| index + ch.len_utf8());
    if !before[start..].starts_with(sigil) {
        return None;
    }

    let end = value[cursor..]
        .char_indices()
        .find(|(_, ch)| ch.is_whitespace())
        .map_or(value.len(), |(index, _)| cursor + index);

    Some(SigilFragment {
        sigil,
        start,
        end,
        prefix: before[start + sigil.len_utf8()..].to_owned(),
    })
}

/// Whether a tag completes the lowercased `prefix` typed after `#`.
///
/// An empty prefix matches every tag; otherwise the tag id must start with the
/// prefix or the human label must contain it, so `#param` finds `parametric`.
fn tag_matches_prefix(tag: &Tag, prefix: &str) -> bool {
    prefix.is_empty() || tag.id.starts_with(prefix) || tag.label.to_lowercase().contains(prefix)
}

/// Whether a username completes the lowercased `prefix` typed after `@`.
fn username_matches_prefix(username: &str, prefix: &str) -> bool {
    username.to_lowercase().starts_with(prefix)
}

impl App {
    /// The `#tag` fragment the caret currently sits in, if the search field is
    /// open and the word under the caret begins with `#`.
    fn search_tag_fragment(&self, cx: &GpuiApp) -> Option<SigilFragment> {
        let input = self.search_input.as_ref()?;
        let state = input.read(cx);
        tag_fragment(&state.value(), state.cursor())
    }

    /// Catalog tags that complete the `#` fragment under the caret.
    ///
    /// Returns an empty list when there is no fragment, so the caller can skip
    /// rendering the suggestion menu.
    fn tag_suggestions(&self, cx: &GpuiApp) -> Vec<Tag> {
        let Some(fragment) = self.search_tag_fragment(cx) else {
            return Vec::new();
        };
        let prefix = fragment.prefix.to_lowercase();
        self.store
            .tags
            .read(cx)
            .all()
            .iter()
            .filter(|tag| tag_matches_prefix(tag, &prefix))
            .take(MAX_TAG_SUGGESTIONS)
            .cloned()
            .collect()
    }

    /// Builds the suggestion rows for the fragment under the search caret.
    ///
    /// A `#` fragment offers tags; an `@` fragment offers directives, their
    /// values, and author usernames. With no sigil under the caret (an empty or
    /// ordinary query) it offers both the directives and the top tags, so the
    /// menu is useful the moment the search opens.
    pub(crate) fn build_search_suggestions(&self, cx: &GpuiApp) -> Vec<SearchSuggestion> {
        let Some(input) = self.search_input.as_ref() else {
            return Vec::new();
        };
        let state = input.read(cx);
        let value = state.value().to_string();
        let cursor = state.cursor();

        if tag_fragment(&value, cursor).is_some() {
            return self
                .tag_suggestions(cx)
                .into_iter()
                .map(|tag| SearchSuggestion {
                    label: tag.label,
                    color: Some(tag.color),
                    insert: format!("#{} ", tag.id),
                    avatar: None,
                })
                .collect();
        }
        if let Some(fragment) = sigil_fragment(&value, cursor, '@') {
            return self.at_suggestions(&fragment.prefix, cx);
        }

        let mut suggestions = self.at_suggestions("", cx);
        suggestions.extend(
            self.store
                .tags
                .read(cx)
                .all()
                .iter()
                .take(DEFAULT_TAG_SUGGESTIONS)
                .map(|tag| SearchSuggestion {
                    label: format!("#{}", tag.label),
                    color: Some(tag.color),
                    insert: format!("#{} ", tag.id),
                    avatar: None,
                }),
        );
        suggestions
    }

    /// Builds suggestions for the text typed after an `@`.
    ///
    /// `word` is the fragment without the `@`: empty or a partial command shows
    /// the command list, `sort:`/`order:`/`fav:` offer their values, and any
    /// other word suggests author usernames.
    fn at_suggestions(&self, word: &str, cx: &GpuiApp) -> Vec<SearchSuggestion> {
        let lowercase = word.to_lowercase();

        if let Some(value) = lowercase.strip_prefix("sort:") {
            return SORT_FIELDS
                .iter()
                .filter(|field| field.starts_with(value))
                .map(|field| SearchSuggestion {
                    label: format!("@sort:{field}"),
                    color: None,
                    insert: format!("@sort:{field} "),
                    avatar: None,
                })
                .collect();
        }
        if let Some(value) = lowercase.strip_prefix("order:") {
            return ["asc", "desc"]
                .iter()
                .filter(|dir| dir.starts_with(value))
                .map(|dir| SearchSuggestion {
                    label: format!("@order:{dir}"),
                    color: None,
                    insert: format!("@order:{dir} "),
                    avatar: None,
                })
                .collect();
        }
        if let Some(value) = word.strip_prefix("fav:") {
            return self
                .username_matches(value, cx)
                .into_iter()
                .map(|(username, avatar_url)| SearchSuggestion {
                    label: format!("@fav:{username}"),
                    color: None,
                    insert: format!("@fav:{username} "),
                    avatar: Some(Avatar {
                        url: avatar_url,
                        seed: username,
                    }),
                })
                .collect();
        }

        let mut suggestions: Vec<SearchSuggestion> = AT_COMMANDS
            .iter()
            .filter(|command| command.starts_with(&lowercase))
            .map(|command| SearchSuggestion {
                label: format!("@{command}"),
                color: None,
                insert: format!("@{command}"),
                avatar: None,
            })
            .collect();

        // Only offer usernames once the user has typed something after `@`, so
        // the bare default shows commands (and tags) without a wall of accounts.
        if !word.is_empty() {
            suggestions.extend(self.username_matches(word, cx).into_iter().map(
                |(username, avatar_url)| SearchSuggestion {
                    label: format!("@{username}"),
                    color: None,
                    insert: format!("@author:{username} "),
                    avatar: Some(Avatar {
                        url: avatar_url,
                        seed: username,
                    }),
                },
            ));
        }
        suggestions.truncate(MAX_TAG_SUGGESTIONS);
        suggestions
    }

    /// Username and avatar of accounts whose username starts with `prefix`.
    fn username_matches(&self, prefix: &str, cx: &GpuiApp) -> Vec<(String, Option<String>)> {
        let prefix = prefix.to_lowercase();
        let mut matches: Vec<_> = self
            .store
            .accounts
            .read(cx)
            .all()
            .filter(|account| username_matches_prefix(&account.username, &prefix))
            .map(|account| (account.username.clone(), account.avatar_url.clone()))
            .collect();
        matches.sort_by(|a, b| a.0.cmp(&b.0));
        matches
    }

    /// Replaces whichever `#` or `@` fragment the caret sits in with `insert`.
    pub(crate) fn accept_search_suggestion(
        &mut self,
        insert: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(input) = self.search_input.clone() else {
            return;
        };
        let (value, cursor) = {
            let state = input.read(cx);
            (state.value().to_string(), state.cursor())
        };
        let Some(fragment) =
            tag_fragment(&value, cursor).or_else(|| author_fragment(&value, cursor))
        else {
            return;
        };

        let bytes = value.as_bytes();
        let start = fragment.start.min(bytes.len());
        let end = fragment.end.min(bytes.len());
        if start > end || !value.is_char_boundary(start) || !value.is_char_boundary(end) {
            return;
        }
        let mut replaced = String::with_capacity(value.len() + insert.len());
        replaced.push_str(&value[..start]);
        replaced.push_str(insert);
        replaced.push_str(&value[end..]);
        let caret = start + insert.len();

        input.update(cx, |state, cx| {
            state.set_value(replaced.clone(), window, cx);
            state.set_selected_range(caret..caret, cx);
        });
        if replaced != self.store.search.read(cx).query() {
            self.set_search(replaced, cx);
        }
        input.update(cx, |state, cx| state.focus(window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Directives, author_fragment, tag_fragment, tag_matches_prefix, username_matches_prefix,
    };
    use crate::data::tag::Tag;

    fn tag(id: &str, label: &str) -> Tag {
        Tag {
            id: id.to_owned(),
            label: label.to_owned(),
            color: 0x00_00_00,
        }
    }

    #[test]
    fn empty_tag_prefix_matches_everything() {
        assert!(tag_matches_prefix(&tag("anything", "Anything"), ""));
    }

    #[test]
    fn tag_prefix_matches_id_or_label() {
        let parametric = tag("parametric", "Parametric");
        assert!(tag_matches_prefix(&parametric, "para"), "id prefix");
        assert!(tag_matches_prefix(&parametric, "metr"), "label substring");
        assert!(!tag_matches_prefix(&parametric, "xyz"));
    }

    #[test]
    fn username_prefix_is_case_insensitive() {
        assert!(username_matches_prefix("ZenFlow", "zen"));
        assert!(!username_matches_prefix("ZenFlow", "flow"));
    }

    #[test]
    fn plain_text_is_kept_as_the_needle() {
        let parsed = Directives::parse("gear box");
        assert_eq!(parsed.text, "gear box");
        assert_eq!(parsed.author, None);
        assert_eq!(parsed.favorited_by, None);
    }

    #[test]
    fn author_directive_is_lifted_out() {
        let parsed = Directives::parse("@author:zenflow");
        assert_eq!(parsed.author.as_deref(), Some("zenflow"));
        assert_eq!(parsed.text, "");
    }

    #[test]
    fn favorited_by_directive_is_lifted_out() {
        let parsed = Directives::parse("@favorited_by:acct-1");
        assert_eq!(parsed.favorited_by.as_deref(), Some("acct-1"));
        assert_eq!(parsed.text, "");
    }

    #[test]
    fn fav_username_is_lifted_out() {
        let parsed = Directives::parse("@fav:zenflow");
        assert_eq!(parsed.favorite_username.as_deref(), Some("zenflow"));
        assert_eq!(parsed.favorited_by, None);
        assert_eq!(parsed.text, "");
    }

    #[test]
    fn sort_and_order_directives_are_lifted_out() {
        let parsed = Directives::parse("@sort:downloads @order:asc");
        assert_eq!(parsed.sort.as_deref(), Some("downloads"));
        assert_eq!(parsed.order.as_deref(), Some("asc"));
        assert_eq!(parsed.text, "");
    }

    #[test]
    fn me_directive_is_recognized() {
        let parsed = Directives::parse("box @me");
        assert!(parsed.me);
        assert_eq!(parsed.text, "box");
    }

    #[test]
    fn a_bare_at_sign_stays_as_text() {
        let parsed = Directives::parse("@");
        assert!(!parsed.me);
        assert_eq!(parsed.text, "@");
    }

    #[test]
    fn directives_combine_with_free_text() {
        let parsed = Directives::parse("bench @author:maker @favorited_by:acct-1");
        assert_eq!(parsed.text, "bench");
        assert_eq!(parsed.author.as_deref(), Some("maker"));
        assert_eq!(parsed.favorited_by.as_deref(), Some("acct-1"));
    }

    #[test]
    fn tag_tokens_are_lifted_into_the_filter() {
        let parsed = Directives::parse("gearbox #parametric #3d_model");
        assert_eq!(parsed.text, "gearbox");
        assert_eq!(parsed.tags, ["parametric", "3d_model"]);
    }

    #[test]
    fn repeated_tags_are_deduplicated() {
        let parsed = Directives::parse("#vehicle #vehicle #art");
        assert_eq!(parsed.tags, ["vehicle", "art"]);
    }

    #[test]
    fn non_slug_hash_tokens_stay_as_text() {
        let parsed = Directives::parse("C# #Not-A-Slug");
        assert_eq!(parsed.text, "C# #Not-A-Slug");
        assert_eq!(parsed.tags, Vec::<String>::new());
    }

    #[test]
    fn tag_fragment_spans_the_hash_word_under_the_caret() {
        let value = "gearbox #para";
        let Some(fragment) = tag_fragment(value, value.len()) else {
            panic!("expected a fragment");
        };
        assert_eq!(fragment.start, 8);
        assert_eq!(fragment.end, value.len());
        assert_eq!(fragment.prefix, "para");
    }

    #[test]
    fn tag_fragment_is_none_outside_a_hash_word() {
        assert_eq!(tag_fragment("gearbox", 7), None);
        assert_eq!(tag_fragment("C#", 2), None);
    }

    #[test]
    fn tag_fragment_reports_the_empty_prefix_right_after_hash() {
        let value = "#";
        let Some(fragment) = tag_fragment(value, 1) else {
            panic!("expected a fragment");
        };
        assert_eq!(fragment.start, 0);
        assert_eq!(fragment.end, 1);
        assert_eq!(fragment.prefix, "");
    }

    #[test]
    fn author_fragment_strips_the_author_prefix() {
        let value = "@author:zen";
        let Some(fragment) = author_fragment(value, value.len()) else {
            panic!("expected a fragment");
        };
        assert_eq!(fragment.prefix, "zen");
        assert_eq!(fragment.start, 0);
    }

    #[test]
    fn author_fragment_matches_a_bare_at_prefix() {
        let value = "box @ze";
        let Some(fragment) = author_fragment(value, value.len()) else {
            panic!("expected a fragment");
        };
        assert_eq!(fragment.start, 4);
        assert_eq!(fragment.prefix, "ze");
    }
}
